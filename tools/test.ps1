param(
    [int]$Runs = 1,
    [switch]$SkipUnit
)

$ErrorActionPreference = "Stop"
$env:PYTHONIOENCODING = "utf-8"
$env:MSYS_NO_PATHCONV = "1"
$repo = Split-Path -Parent $PSScriptRoot

$pyArgs = @("$repo\tests\run_all.py", "--runs", "$Runs")
if ($SkipUnit) {
    $pyArgs += "--skip-unit"
}

python @pyArgs
exit $LASTEXITCODE
