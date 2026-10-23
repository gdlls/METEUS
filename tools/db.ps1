param(
    [Parameter(Position = 0)]
    [ValidateSet("start", "stop", "status", "psql", "backup")]
    [string]$Action = "status",
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$Rest
)

$ErrorActionPreference = "Stop"
$env:PYTHONIOENCODING = "utf-8"
$repo = Split-Path -Parent $PSScriptRoot
$cfg = Get-Content "$repo\deploy\network.json" -Raw -Encoding UTF8 | ConvertFrom-Json
$local = $cfg.database.local
$pgCtl = [Environment]::ExpandEnvironmentVariables($local.pgCtl)
$pgBin = Split-Path -Parent $pgCtl
$pgData = [Environment]::ExpandEnvironmentVariables($local.data)
$pgLog = [Environment]::ExpandEnvironmentVariables($local.log)

switch ($Action) {
    "start" {
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $pgLog) | Out-Null
        & $pgCtl -D $pgData -l $pgLog start
        exit $LASTEXITCODE
    }
    "stop" {
        & $pgCtl -D $pgData -m fast stop
        exit $LASTEXITCODE
    }
    "status" {
        & $pgCtl -D $pgData status
        exit $LASTEXITCODE
    }
    "psql" {
        & "$pgBin\psql.exe" -h 127.0.0.1 -U $cfg.database.user -d meteus @Rest
        exit $LASTEXITCODE
    }
    "backup" {
        $stamp = Get-Date -Format "yyyyMMdd-HHmmss"
        $outFile = if ($Rest.Count -gt 0) { $Rest[0] } else { "$env:USERPROFILE\meteus-runtime\meteus-$stamp.dump" }
        & "$pgBin\pg_dump.exe" -h 127.0.0.1 -U $cfg.database.user -Fc meteus -f $outFile
        if ($LASTEXITCODE -eq 0) {
            Write-Host "Backup written to $outFile"
        }
        exit $LASTEXITCODE
    }
}
