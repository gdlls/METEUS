param(
    [switch]$ModulesOnly,
    [switch]$BuildVendor
)

$ErrorActionPreference = "Stop"
$env:PYTHONIOENCODING = "utf-8"
$repo = Split-Path -Parent $PSScriptRoot

Write-Host "==> [1/3] Preparing vendor JARs..."
if ($BuildVendor) {
    python "$PSScriptRoot\vendor.py"
} else {
    python "$PSScriptRoot\vendor.py" --skip-build
}
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "==> [1b/3] Building the METEUS proxy (vendor/proxy/velocity-meteus.jar)..."
python "$PSScriptRoot\proxy_patch.py"
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "==> [2/3] Building platform modules & proxy plugin (strict roles)..."
Push-Location "$repo\platform"
try {
    .\gradlew.bat :proxy:shadowJar assembleModules "-Pmeteus.strictRoles=true"
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    Pop-Location
}

if (-not $ModulesOnly) {
    Write-Host "==> [3/3] Bundling modules into single server Paperclip JAR..."
    Push-Location "$repo\server"
    try {
        .\gradlew.bat createMojmapPaperclipJar "-Pmeteus.modules=../platform/build/modules"
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    } finally {
        Pop-Location
    }
}

Write-Host "==> Build complete."
