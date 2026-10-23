$ErrorActionPreference = "Stop"
$env:PYTHONIOENCODING = "utf-8"
python "$PSScriptRoot\run.py" @args
exit $LASTEXITCODE
