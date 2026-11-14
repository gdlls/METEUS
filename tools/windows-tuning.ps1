<#
.SYNOPSIS
  METEUS 운영 호스트(윈도우) 조정. 관리자 PowerShell에서 사람이 직접 실행한다.

.DESCRIPTION
  기본은 "보기만" 한다(-Apply 없이 실행하면 바꿀 내용과 현재 값만 출력). -Apply를 붙이면 적용한다.
    1. 전원 계획: 고성능(없으면 만든다), 프로세서 최소 상태 100%
    2. Microsoft Defender 실시간 검사 예외: 런타임 폴더(월드·로그·DB 파일), java.exe, postgres.exe
    3. 방화벽: 25565/TCP(프록시)만 외부 허용. 백엔드(25611~25691)·제어 링크(25600)·DB(5432)는 이미
       127.0.0.1에만 묶여 있어 외부에서 닿지 않는다(이 스크립트는 그 포트를 열지 않는다)
    4. 큰 페이지(Lock pages in memory) 권한: 현재 사용자에게 부여(적용 후 로그아웃·로그인 필요).
       network.json 의 jvmFlags 에 -XX:+UseLargePages 를 더해야 JVM이 사용한다(선택).
  되돌리기는 docs/WINDOWS-TUNING.md 참고.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File tools\windows-tuning.ps1            # 보기만
  powershell -ExecutionPolicy Bypass -File tools\windows-tuning.ps1 -Apply     # 적용
#>
param(
    [switch]$Apply,
    [string]$RuntimeRoot = "$env:USERPROFILE\meteus-runtime",
    [int]$ProxyPort = 25565
)

$ErrorActionPreference = 'Stop'
$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if ($Apply -and -not $isAdmin) { throw "관리자 PowerShell에서 실행하세요 (-Apply)." }
$mode = if ($Apply) { "적용" } else { "보기만(-Apply 없음)" }
Write-Host "== METEUS 윈도우 조정 ($mode)" -ForegroundColor Cyan

# 1. 전원 계획 --------------------------------------------------------------------------------------
$high = '8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c'
Write-Host "`n[1] 전원 계획" -ForegroundColor Yellow
Write-Host ("  현재: " + ((powercfg /getactivescheme) -join ' '))
if ($Apply) {
    $list = powercfg /list
    if (-not ($list -match $high)) { powercfg -duplicatescheme $high | Out-Null }
    powercfg /setactive $high
    powercfg /setacvalueindex scheme_current sub_processor PROCTHROTTLEMIN 100
    powercfg /setactive scheme_current
    Write-Host "  -> 고성능, 프로세서 최소 100%"
} else {
    Write-Host "  바꿀 값: 고성능 계획 + 프로세서 최소 상태 100%"
}

# 2. Defender 예외 ------------------------------------------------------------------------------------
Write-Host "`n[2] Defender 실시간 검사 예외" -ForegroundColor Yellow
$paths = @($RuntimeRoot)
$procs = @('java.exe', 'javaw.exe', 'postgres.exe')
try {
    $pref = Get-MpPreference
    Write-Host ("  현재 경로 예외: " + (($pref.ExclusionPath | Where-Object { $_ }) -join ', '))
    Write-Host ("  현재 프로세스 예외: " + (($pref.ExclusionProcess | Where-Object { $_ }) -join ', '))
    if ($Apply) {
        foreach ($p in $paths) { Add-MpPreference -ExclusionPath $p }
        foreach ($p in $procs) { Add-MpPreference -ExclusionProcess $p }
        Write-Host "  -> 추가: $($paths -join ', '); $($procs -join ', ')"
    } else {
        Write-Host "  추가할 것: $($paths -join ', '); $($procs -join ', ')"
    }
} catch {
    Write-Host "  Defender 설정을 읽을 수 없습니다(다른 백신 사용 중?): $($_.Exception.Message)"
    Write-Host "  다른 백신이면 같은 경로·프로세스를 그 백신의 예외에 넣으세요."
}

# 3. 방화벽 ------------------------------------------------------------------------------------------
Write-Host "`n[3] 방화벽" -ForegroundColor Yellow
$rule = 'METEUS proxy'
$existing = Get-NetFirewallRule -DisplayName $rule -ErrorAction SilentlyContinue
Write-Host ("  현재: " + ($(if ($existing) { "규칙 있음" } else { "규칙 없음" })))
if ($Apply) {
    if ($existing) { Remove-NetFirewallRule -DisplayName $rule }
    New-NetFirewallRule -DisplayName $rule -Direction Inbound -Protocol TCP -LocalPort $ProxyPort -Action Allow -Profile Any | Out-Null
    Write-Host "  -> $ProxyPort/TCP 인바운드 허용 (그 밖의 METEUS 포트는 127.0.0.1 전용이라 규칙 불필요)"
} else {
    Write-Host "  만들 규칙: '$rule' $ProxyPort/TCP 인바운드 허용"
}

# 4. 큰 페이지 권한 ----------------------------------------------------------------------------------
Write-Host "`n[4] 큰 페이지(Lock pages in memory)" -ForegroundColor Yellow
$sid = ([Security.Principal.WindowsIdentity]::GetCurrent()).User.Value
$tmp = Join-Path $env:TEMP 'meteus-secpol.inf'
secedit /export /cfg $tmp /areas USER_RIGHTS | Out-Null
$line = (Get-Content $tmp | Where-Object { $_ -like 'SeLockMemoryPrivilege*' })
Write-Host ("  현재: " + ($(if ($line) { $line } else { "부여된 계정 없음" })))
if ($Apply) {
    if (-not ($line -and $line -match [regex]::Escape("*$sid"))) {
        $content = Get-Content $tmp
        if ($line) { $content = $content -replace '^SeLockMemoryPrivilege.*$', "$line,*$sid" }
        else { $content = $content -replace '^\[Privilege Rights\]$', "[Privilege Rights]`r`nSeLockMemoryPrivilege = *$sid" }
        Set-Content -Path $tmp -Value $content -Encoding Unicode
        secedit /configure /db (Join-Path $env:TEMP 'meteus-secpol.sdb') /cfg $tmp /areas USER_RIGHTS | Out-Null
        Write-Host "  -> 현재 사용자에게 부여. 로그아웃 후 다시 로그인하면 적용됩니다."
    } else {
        Write-Host "  이미 부여됨"
    }
} else {
    Write-Host "  부여할 것: 현재 사용자($env:USERNAME). JVM 사용은 jvmFlags 에 -XX:+UseLargePages 추가(선택)"
}
Remove-Item $tmp -ErrorAction SilentlyContinue
Write-Host "`n완료. 자세한 설명과 되돌리기: docs/WINDOWS-TUNING.md" -ForegroundColor Cyan
