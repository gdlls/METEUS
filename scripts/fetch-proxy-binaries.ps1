<#
.SYNOPSIS
    Build-time step that embeds the Velocity proxy + ViaVersion/ViaBackwards binaries
    into the jar so a single built jar is fully turnkey (no separate proxy download).

.DESCRIPTION
    Populates <OutDir> (normally target/classes/proxy-bundle) with three canonically
    named jars:
        velocity.jar
        plugins/ViaVersion.jar
        plugins/ViaBackwards.jar

    For each one it prefers an already-downloaded copy in the local proxy runtime dir
    (so a developer who has run prepare-proxy-runtime.ps1 never re-downloads, and
    offline builds keep working); otherwise it fetches the latest build from the
    upstream API. It is idempotent: an artifact already present in <OutDir> is left
    alone unless -Force is given.

    Maven invokes this from the prepare-package phase. Whatever lands in target/classes
    is packed into the shaded jar, and ProxyLauncher extracts it on first run.

    Network failures are non-fatal: the build still succeeds, but the resulting jar
    will lack the embedded proxy (the runtime logs a loud warning in that case).
#>
param(
    [Parameter(Mandatory = $true)]
    [string]$OutDir,
    [string]$ProxyRuntimeDir = "proxy-runtime",
    [ValidateSet("release", "beta", "alpha")]
    [string]$ViaVersionChannel = "beta",
    [ValidateSet("release", "beta", "alpha")]
    [string]$ViaBackwardsChannel = "beta",
    [switch]$Force
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$ua = @{ 'User-Agent' = 'minestom-pvp-proxy-embed/1.0' }

function Resolve-Newest {
    param([string]$Directory, [string]$Filter)

    if (-not (Test-Path $Directory)) {
        return $null
    }
    return Get-ChildItem -Path $Directory -Filter $Filter -File -ErrorAction SilentlyContinue |
        Sort-Object Name -Descending |
        Select-Object -First 1
}

function Get-LatestModrinthFile {
    param(
        [string]$ProjectId,
        [string]$VersionType,
        [string]$FilenamePattern
    )

    $versions = Invoke-RestMethod -Headers $ua -Uri "https://api.modrinth.com/v2/project/$ProjectId/version"
    $selected = $versions |
        Where-Object {
            $_.status -eq 'listed' -and
            $_.loaders -contains 'velocity' -and
            $_.version_type -eq $VersionType -and
            ($_.files | Where-Object { $_.primary -and $_.filename -like $FilenamePattern })
        } |
        Sort-Object { [DateTimeOffset]$_.date_published } -Descending |
        Select-Object -First 1

    if ($null -eq $selected) {
        throw "No listed Modrinth $VersionType build for project $ProjectId"
    }

    $file = $selected.files | Where-Object { $_.primary -and $_.filename -like $FilenamePattern } | Select-Object -First 1
    return $file.url
}

function Get-LatestVelocityUrl {
    $project = Invoke-RestMethod -Headers $ua -Uri 'https://fill.papermc.io/v3/projects/velocity'
    $candidates = foreach ($group in $project.versions.PSObject.Properties) {
        foreach ($candidate in @($group.Value)) { $candidate }
    }
    $version = $candidates |
        Where-Object { $_ -is [string] -and $_ -notmatch 'SNAPSHOT' } |
        Sort-Object { [version]$_ } -Descending |
        Select-Object -First 1
    if ([string]::IsNullOrWhiteSpace($version)) {
        throw 'Could not determine the latest stable Velocity version'
    }

    $build = Invoke-RestMethod -Headers $ua -Uri "https://fill.papermc.io/v3/projects/velocity/versions/$version/builds" |
        Where-Object { $_.channel -eq 'STABLE' } | Select-Object -First 1
    $buildJson = $build | ConvertTo-Json -Depth 8
    $url = [Regex]::Match($buildJson, '"server:default"\s*:\s*\{[\s\S]*?"url"\s*:\s*"([^"]+)"').Groups[1].Value
    if ([string]::IsNullOrWhiteSpace($url)) {
        throw 'Velocity build metadata was missing the download URL'
    }
    return $url
}

# Resolves one bundled artifact: copy a local runtime jar if present, else download.
# Returns $true when the destination ends up populated.
function Ensure-Bundled {
    param(
        [string]$Destination,
        [string]$LocalDir,
        [string]$LocalFilter,
        [scriptblock]$DownloadUrl,
        [string]$Label
    )

    if ((Test-Path $Destination) -and -not $Force) {
        Write-Host "[embed] $Label already bundled -> $([IO.Path]::GetFileName($Destination))"
        return $true
    }

    $local = Resolve-Newest -Directory $LocalDir -Filter $LocalFilter
    if ($null -ne $local) {
        Copy-Item -LiteralPath $local.FullName -Destination $Destination -Force
        Write-Host "[embed] $Label copied from runtime: $($local.Name)"
        return $true
    }

    try {
        $url = & $DownloadUrl
        Invoke-WebRequest -Headers $ua -Uri $url -OutFile $Destination
        Write-Host "[embed] $Label downloaded: $url"
        return $true
    } catch {
        Write-Warning "[embed] Could not obtain $Label (no local copy, download failed: $($_.Exception.Message))."
        Write-Warning "[embed] The jar will build WITHOUT an embedded $Label. Run scripts/prepare-proxy-runtime.ps1 once, then rebuild."
        return $false
    }
}

$pluginsOut = Join-Path $OutDir 'plugins'
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
New-Item -ItemType Directory -Force -Path $pluginsOut | Out-Null

$runtimePlugins = Join-Path $ProxyRuntimeDir 'plugins'

$okVelocity = Ensure-Bundled `
    -Destination (Join-Path $OutDir 'velocity.jar') `
    -LocalDir $ProxyRuntimeDir -LocalFilter 'velocity*.jar' `
    -DownloadUrl { Get-LatestVelocityUrl } `
    -Label 'Velocity'

$okViaVersion = Ensure-Bundled `
    -Destination (Join-Path $pluginsOut 'ViaVersion.jar') `
    -LocalDir $runtimePlugins -LocalFilter 'ViaVersion-*.jar' `
    -DownloadUrl { Get-LatestModrinthFile -ProjectId 'P1OZGk5p' -VersionType $ViaVersionChannel -FilenamePattern 'ViaVersion-*.jar' } `
    -Label 'ViaVersion'

$okViaBackwards = Ensure-Bundled `
    -Destination (Join-Path $pluginsOut 'ViaBackwards.jar') `
    -LocalDir $runtimePlugins -LocalFilter 'ViaBackwards-*.jar' `
    -DownloadUrl { Get-LatestModrinthFile -ProjectId 'NpvuJQoq' -VersionType $ViaBackwardsChannel -FilenamePattern 'ViaBackwards-*.jar' } `
    -Label 'ViaBackwards'

if ($okVelocity -and $okViaVersion -and $okViaBackwards) {
    Write-Host "[embed] Proxy stack embedded into $OutDir (velocity + ViaVersion + ViaBackwards)."
} else {
    Write-Warning "[embed] One or more proxy binaries are missing from the bundle; the built jar is NOT fully turnkey."
}

# Never fail the build on a download hiccup — a developer iterating offline still gets a jar.
exit 0
