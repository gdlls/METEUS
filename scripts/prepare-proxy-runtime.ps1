param(
    [string]$ProxyDir = "proxy-runtime",
    [string]$BackendJar = "target/minestom-pvp-1.0-SNAPSHOT.jar",
    [string]$BackendHost = "127.0.0.1",
    [int]$BackendPort = 25566,
    [int]$ProxyPort = 25565,
    [ValidateSet("release", "beta", "alpha")]
    [string]$ViaVersionChannel = "beta",
    [ValidateSet("release", "beta", "alpha")]
    [string]$ViaBackwardsChannel = "beta",
    [string]$ViaVersionVersion = "",
    [string]$ViaBackwardsVersion = "",
    [switch]$Force
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$codePagesEncodingProvider = 'System.Text.CodePagesEncodingProvider' -as [type]
if ($codePagesEncodingProvider) {
    [System.Text.Encoding]::RegisterProvider($codePagesEncodingProvider::Instance)
}

function Read-TextAuto {
    param(
        [string]$Path
    )

    $bytes = [IO.File]::ReadAllBytes($Path)
    try {
        return ([System.Text.UTF8Encoding]::new($false, $true)).GetString($bytes)
    } catch [System.Text.DecoderFallbackException] {
        return [System.Text.Encoding]::GetEncoding(949).GetString($bytes)
    }
}

function Write-TextUtf8 {
    param(
        [string]$Path,
        [string]$Content
    )

    [IO.File]::WriteAllText($Path, $Content, [System.Text.UTF8Encoding]::new($false))
}

function Get-ConfigValue {
    param(
        [string]$Path,
        [string]$Pattern
    )

    if (!(Test-Path $Path)) {
        return $null
    }

    $content = Read-TextAuto -Path $Path
    $match = [Regex]::Match($content, $Pattern, [System.Text.RegularExpressions.RegexOptions]::Multiline)
    if (!$match.Success) {
        return $null
    }
    return $match.Groups[1].Value
}

function Normalize-ConfigScalar {
    param(
        [string]$Value
    )

    if ($null -eq $Value) {
        return $null
    }

    return $Value.Trim().Trim([char[]]@([char]39, [char]34))
}

function Get-ConfigBoolean {
    param(
        [string]$Path,
        [string]$InlinePattern,
        [string]$BlockPattern,
        [bool]$DefaultValue
    )

    $rawValue = Get-ConfigValue -Path $Path -Pattern $InlinePattern
    if (-not $rawValue) {
        $rawValue = Get-ConfigValue -Path $Path -Pattern $BlockPattern
    }

    $normalized = Normalize-ConfigScalar -Value $rawValue
    if ([string]::IsNullOrWhiteSpace($normalized)) {
        return $DefaultValue
    }

    try {
        return [bool]::Parse($normalized)
    } catch {
        return $DefaultValue
    }
}

function Get-ConfigString {
    param(
        [string]$Path,
        [string]$InlinePattern,
        [string]$BlockPattern,
        [string]$DefaultValue
    )

    $rawValue = Get-ConfigValue -Path $Path -Pattern $InlinePattern
    if (-not $rawValue) {
        $rawValue = Get-ConfigValue -Path $Path -Pattern $BlockPattern
    }

    $normalized = Normalize-ConfigScalar -Value $rawValue
    if ([string]::IsNullOrWhiteSpace($normalized)) {
        return $DefaultValue
    }

    return $normalized
}

function Download-FileIfNeeded {
    param(
        [string]$Url,
        [string]$Destination
    )

    if ((Test-Path $Destination) -and -not $Force) {
        return
    }

    Invoke-WebRequest -Uri $Url -OutFile $Destination
}

function Remove-StalePluginJars {
    param(
        [string]$Directory,
        [string]$Pattern,
        [string]$KeepFileName
    )

    Get-ChildItem -Path $Directory -Filter $Pattern -File -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -ne $KeepFileName } |
        ForEach-Object { Remove-Item -LiteralPath $_.FullName -Force }
}

function Get-LatestModrinthArtifact {
    param(
        [string]$ProjectId,
        [string]$Loader,
        [string]$VersionType,
        [string]$FilenamePattern,
        [string]$ExactVersion = ""
    )

    $versions = Invoke-RestMethod -Headers $ua -Uri "https://api.modrinth.com/v2/project/$ProjectId/version"
    $selected = $versions |
        Where-Object {
            $_.status -eq 'listed' -and
            $_.loaders -contains $Loader -and
            ($_.files | Where-Object { $_.primary -and $_.filename -like $FilenamePattern }) -and
            (
                ([string]::IsNullOrWhiteSpace($ExactVersion) -and $_.version_type -eq $VersionType) -or
                (-not [string]::IsNullOrWhiteSpace($ExactVersion) -and $_.version_number -eq $ExactVersion)
            )
        } |
        Sort-Object { [DateTimeOffset]$_.date_published } -Descending |
        Select-Object -First 1

    if ($null -eq $selected) {
        if ([string]::IsNullOrWhiteSpace($ExactVersion)) {
            throw "Could not find a listed Modrinth $VersionType build for project $ProjectId on loader $Loader"
        }
        throw "Could not find Modrinth version $ExactVersion for project $ProjectId on loader $Loader"
    }

    $file = $selected.files | Where-Object { $_.primary -and $_.filename -like $FilenamePattern } | Select-Object -First 1
    if ($null -eq $file) {
        throw "Modrinth version $($selected.version_number) for project $ProjectId did not expose a primary file"
    }

    return [PSCustomObject]@{
        VersionNumber = $selected.version_number
        VersionType = $selected.version_type
        Published = $selected.date_published
        GameVersions = @($selected.game_versions)
        FileName = $file.filename
        Url = $file.url
    }
}

$configPath = Join-Path $PSScriptRoot "..\\config.yml"
$configPath = [IO.Path]::GetFullPath($configPath)
$backendJarPath = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot "..\\$BackendJar"))
$proxyDirPath = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot "..\\$ProxyDir"))
$pluginsDir = Join-Path $proxyDirPath "plugins"

$configBackendPort = Get-ConfigValue -Path $configPath -Pattern 'server:\s*\{[^}]*\bport:\s*(\d+)'
if (-not $configBackendPort) {
    $configBackendPort = Get-ConfigValue -Path $configPath -Pattern '(?s)^server:\s*$.*?^\s+port:\s*(\d+)\s*$'
}
if ($configBackendPort) {
    $BackendPort = [int]$configBackendPort
}

$configProxyPort = Get-ConfigValue -Path $configPath -Pattern 'proxy:\s*\{[^}]*\bbind-port:\s*(\d+)'
if (-not $configProxyPort) {
    $configProxyPort = Get-ConfigValue -Path $configPath -Pattern '(?s)^proxy:\s*$.*?^\s+bind-port:\s*(\d+)\s*$'
}
if ($configProxyPort) {
    $ProxyPort = [int]$configProxyPort
}

$configViaVersionChannel = Get-ConfigString -Path $configPath `
    -InlinePattern "proxy:\s*\{[^}]*\bviaversion:\s*\{[^}]*\bchannel:\s*'?([^,'`}\r\n]+)'?" `
    -BlockPattern "(?s)^proxy:\s*$.*?^\s+viaversion:\s*$.*?^\s+\s+channel:\s*'?([^'\r\n]+)'?\s*$" `
    -DefaultValue ""
$configViaBackwardsChannel = Get-ConfigString -Path $configPath `
    -InlinePattern "proxy:\s*\{[^}]*\bviabackwards:\s*\{[^}]*\bchannel:\s*'?([^,'`}\r\n]+)'?" `
    -BlockPattern "(?s)^proxy:\s*$.*?^\s+viabackwards:\s*$.*?^\s+\s+channel:\s*'?([^'\r\n]+)'?\s*$" `
    -DefaultValue ""
$configViaVersionVersion = Get-ConfigString -Path $configPath `
    -InlinePattern "proxy:\s*\{[^}]*\bviaversion:\s*\{[^}]*\bversion:\s*'?([^,'`}\r\n]*)'?" `
    -BlockPattern "(?s)^proxy:\s*$.*?^\s+viaversion:\s*$.*?^\s+\s+version:\s*'?([^'\r\n]*)'?\s*$" `
    -DefaultValue ""
$configViaBackwardsVersion = Get-ConfigString -Path $configPath `
    -InlinePattern "proxy:\s*\{[^}]*\bviabackwards:\s*\{[^}]*\bversion:\s*'?([^,'`}\r\n]*)'?" `
    -BlockPattern "(?s)^proxy:\s*$.*?^\s+viabackwards:\s*$.*?^\s+\s+version:\s*'?([^'\r\n]*)'?\s*$" `
    -DefaultValue ""

if ($ViaVersionChannel -eq 'beta' -and $configViaVersionChannel) {
    $ViaVersionChannel = $configViaVersionChannel
}
if ($ViaBackwardsChannel -eq 'beta' -and $configViaBackwardsChannel) {
    $ViaBackwardsChannel = $configViaBackwardsChannel
}
if ([string]::IsNullOrWhiteSpace($ViaVersionVersion) -and $configViaVersionVersion) {
    $ViaVersionVersion = $configViaVersionVersion
}
if ([string]::IsNullOrWhiteSpace($ViaBackwardsVersion) -and $configViaBackwardsVersion) {
    $ViaBackwardsVersion = $configViaBackwardsVersion
}

$velocityOnlineMode = Get-ConfigBoolean -Path $configPath `
    -InlinePattern 'proxy:\s*\{[^}]*\bvelocity:\s*\{[^}]*\bonline-mode:\s*(true|false)' `
    -BlockPattern '(?s)^proxy:\s*$.*?^\s+velocity:\s*$.*?^\s+\s+online-mode:\s*(true|false)\s*$' `
    -DefaultValue $true
$velocityForceKeyAuthentication = Get-ConfigBoolean -Path $configPath `
    -InlinePattern 'proxy:\s*\{[^}]*\bvelocity:\s*\{[^}]*\bforce-key-authentication:\s*(true|false)' `
    -BlockPattern '(?s)^proxy:\s*$.*?^\s+velocity:\s*$.*?^\s+\s+force-key-authentication:\s*(true|false)\s*$' `
    -DefaultValue $true
$velocityPreventClientProxyConnections = Get-ConfigBoolean -Path $configPath `
    -InlinePattern 'proxy:\s*\{[^}]*\bvelocity:\s*\{[^}]*\bprevent-client-proxy-connections:\s*(true|false)' `
    -BlockPattern '(?s)^proxy:\s*$.*?^\s+velocity:\s*$.*?^\s+\s+prevent-client-proxy-connections:\s*(true|false)\s*$' `
    -DefaultValue $false
$velocityPingPassthrough = Get-ConfigString -Path $configPath `
    -InlinePattern "proxy:\s*\{[^}]*\bvelocity:\s*\{[^}]*\bping-passthrough:\s*'?([^,'`}\r\n]+)'?" `
    -BlockPattern "(?s)^proxy:\s*$.*?^\s+velocity:\s*$.*?^\s+\s+ping-passthrough:\s*'?([^'\r\n]+)'?\s*$" `
    -DefaultValue 'DESCRIPTION'
$proxyHaProxyProtocol = Get-ConfigBoolean -Path $configPath `
    -InlinePattern 'proxy:\s*\{[^}]*\bhaproxy-protocol:\s*(true|false)' `
    -BlockPattern '(?s)^proxy:\s*$.*?^\s+haproxy-protocol:\s*(true|false)\s*$' `
    -DefaultValue $false

if (!(Test-Path $backendJarPath)) {
    throw "Backend jar not found at $backendJarPath. Run 'mvn -DskipTests package' first."
}

New-Item -ItemType Directory -Force -Path $proxyDirPath | Out-Null
New-Item -ItemType Directory -Force -Path $pluginsDir | Out-Null

$secretPath = Join-Path $proxyDirPath "forwarding.secret"
if (!(Test-Path $secretPath) -or $Force) {
    $secret = [Convert]::ToBase64String((1..32 | ForEach-Object { Get-Random -Maximum 256 }))
    Write-TextUtf8 -Path $secretPath -Content $secret
} else {
    $secret = (Read-TextAuto -Path $secretPath).Trim()
}

if (Test-Path $configPath) {
    $configText = Read-TextAuto -Path $configPath
    $replaceQuotedSecret = [System.Text.RegularExpressions.MatchEvaluator]{
        param($match)
        $match.Groups[1].Value + "'" + $secret + "'"
    }
    $replaceVelocityType = [System.Text.RegularExpressions.MatchEvaluator]{
        param($match)
        $match.Groups[1].Value + 'velocity'
    }
    $configText = [Regex]::Replace($configText, '(?m)^(\s*forwarding-secret:\s*).*$', $replaceQuotedSecret)
    $configText = [Regex]::Replace($configText, '(?m)^(\s*velocity-secret:\s*).*$', $replaceQuotedSecret)
    $configText = [Regex]::Replace($configText, '(?m)^(\s*type:\s*).*$', $replaceVelocityType)
    Write-TextUtf8 -Path $configPath -Content $configText
}

$ua = @{ 'User-Agent' = 'minestom-pvp-proxy-bootstrap/1.0' }

$velocityProject = Invoke-RestMethod -Headers $ua -Uri 'https://fill.papermc.io/v3/projects/velocity'
$velocityVersions = foreach ($group in $velocityProject.versions.PSObject.Properties) {
    foreach ($candidate in @($group.Value)) {
        $candidate
    }
}
$velocityVersion = $velocityVersions |
    Where-Object { $_ -is [string] -and $_ -notmatch 'SNAPSHOT' } |
    Sort-Object { [version]$_ } -Descending |
    Select-Object -First 1
if ([string]::IsNullOrWhiteSpace($velocityVersion)) {
    throw 'Could not determine the latest stable Velocity version from Fill metadata'
}
$velocityBuild = Invoke-RestMethod -Headers $ua -Uri "https://fill.papermc.io/v3/projects/velocity/versions/$velocityVersion/builds" |
    Where-Object { $_.channel -eq 'STABLE' } | Select-Object -First 1
if ($null -eq $velocityBuild) {
    throw "Could not determine the latest stable Velocity build for version $velocityVersion"
}
$velocityBuildJson = $velocityBuild | ConvertTo-Json -Depth 8
$velocityJarName = [Regex]::Match(
    $velocityBuildJson,
    '"server:default"\s*:\s*\{[\s\S]*?"name"\s*:\s*"([^"]+)"'
).Groups[1].Value
$velocityJarUrl = [Regex]::Match(
    $velocityBuildJson,
    '"server:default"\s*:\s*\{[\s\S]*?"url"\s*:\s*"([^"]+)"'
).Groups[1].Value
if ([string]::IsNullOrWhiteSpace($velocityJarName) -or [string]::IsNullOrWhiteSpace($velocityJarUrl)) {
    throw 'Velocity build metadata was missing the jar name or download URL'
}
$velocityJarPath = Join-Path $proxyDirPath $velocityJarName
Download-FileIfNeeded -Url $velocityJarUrl -Destination $velocityJarPath
if (!(Test-Path $velocityJarPath) -or (Get-Item $velocityJarPath).PSIsContainer) {
    throw "Velocity jar download did not produce $velocityJarPath"
}

$viaVersionArtifact = Get-LatestModrinthArtifact `
    -ProjectId 'P1OZGk5p' `
    -Loader 'velocity' `
    -VersionType $ViaVersionChannel `
    -FilenamePattern 'ViaVersion-*.jar' `
    -ExactVersion $ViaVersionVersion
$viaVersionPath = Join-Path $pluginsDir $viaVersionArtifact.FileName
Remove-StalePluginJars -Directory $pluginsDir -Pattern 'ViaVersion-*.jar' -KeepFileName $viaVersionArtifact.FileName
Download-FileIfNeeded -Url $viaVersionArtifact.Url -Destination $viaVersionPath

$viaBackwardsArtifact = Get-LatestModrinthArtifact `
    -ProjectId 'NpvuJQoq' `
    -Loader 'velocity' `
    -VersionType $ViaBackwardsChannel `
    -FilenamePattern 'ViaBackwards-*.jar' `
    -ExactVersion $ViaBackwardsVersion
$viaBackwardsPath = Join-Path $pluginsDir $viaBackwardsArtifact.FileName
Remove-StalePluginJars -Directory $pluginsDir -Pattern 'ViaBackwards-*.jar' -KeepFileName $viaBackwardsArtifact.FileName
Download-FileIfNeeded -Url $viaBackwardsArtifact.Url -Destination $viaBackwardsPath

Copy-Item -LiteralPath $backendJarPath -Destination (Join-Path $pluginsDir 'meteus-version-bridge.jar') -Force

$velocityConfig = @"
config-version = "2.7"
bind = "0.0.0.0:$ProxyPort"
motd = "<gold>METEUS</gold> <gray>[1.20.4+ via Velocity]</gray>"
show-max-players = 1000
online-mode = $($velocityOnlineMode.ToString().ToLowerInvariant())
force-key-authentication = $($velocityForceKeyAuthentication.ToString().ToLowerInvariant())
prevent-client-proxy-connections = $($velocityPreventClientProxyConnections.ToString().ToLowerInvariant())
player-info-forwarding-mode = "modern"
forwarding-secret-file = "forwarding.secret"
announce-forge = false
kick-existing-players = false
ping-passthrough = "$velocityPingPassthrough"
sample-players-in-ping = false
enable-player-address-logging = true

[servers]
lobby = "$BackendHost`:$BackendPort"
try = [
    "lobby"
]

[forced-hosts]

[advanced]
compression-threshold = 256
compression-level = -1
login-ratelimit = 3000
connection-timeout = 5000
read-timeout = 30000
haproxy-protocol = $($proxyHaProxyProtocol.ToString().ToLowerInvariant())
tcp-fast-open = false
bungee-plugin-message-channel = true
show-ping-requests = false
failover-on-unexpected-server-disconnect = true
announce-proxy-commands = true
log-command-executions = false
log-player-connections = true
accepts-transfers = false
enable-reuse-port = false
command-rate-limit = 50
forward-commands-if-rate-limited = true
kick-after-rate-limited-commands = 0
tab-complete-rate-limit = 10
kick-after-rate-limited-tab-completes = 0

[query]
enabled = false
port = $ProxyPort
map = "Velocity"
show-plugins = false
"@

Write-TextUtf8 -Path (Join-Path $proxyDirPath 'velocity.toml') -Content $velocityConfig

$startProxy = @"
Set-Location `$PSScriptRoot
& java '-jar' (Join-Path `$PSScriptRoot '$velocityJarName')
"@
Write-TextUtf8 -Path (Join-Path $proxyDirPath 'start-proxy.ps1') -Content $startProxy

$startBackend = @"
Set-Location (Join-Path `$PSScriptRoot '..')
& java '--enable-native-access=ALL-UNNAMED' '-jar' (Join-Path `$PSScriptRoot '..\\target\\$([IO.Path]::GetFileName($backendJarPath))')
"@
Write-TextUtf8 -Path (Join-Path $proxyDirPath 'start-backend.ps1') -Content $startBackend

Write-Host "Velocity runtime prepared in $proxyDirPath"
Write-Host "ViaVersion selected: $($viaVersionArtifact.VersionNumber) [$($viaVersionArtifact.VersionType)]"
Write-Host "ViaVersion game versions: $([string]::Join(', ', $viaVersionArtifact.GameVersions))"
Write-Host "ViaBackwards selected: $($viaBackwardsArtifact.VersionNumber) [$($viaBackwardsArtifact.VersionType)]"
Write-Host "ViaBackwards game versions: $([string]::Join(', ', $viaBackwardsArtifact.GameVersions))"
Write-Host "Backend jar copied to $pluginsDir\\meteus-version-bridge.jar"
Write-Host "Forwarding secret synchronized into config.yml"
