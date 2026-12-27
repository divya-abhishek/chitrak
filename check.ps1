# Runs every check on this PC. Usage: powershell -ExecutionPolicy Bypass -File check.ps1
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
Set-Location $PSScriptRoot
$steps = [ordered]@{
    'formatting' = 'fmt --all --check'
    'lint'       = 'clippy --workspace --all-targets --locked -- -D warnings'
    'tests'      = 'test --workspace --locked --no-fail-fast'
    'licences'   = 'deny --log-level error check'
}
$failed = @()
foreach ($name in $steps.Keys) {
    Write-Host "== $name"
    & cargo $steps[$name].Split(' ')
    if ($LASTEXITCODE -ne 0) { $failed += $name }
}
Write-Host '== approved test scenes'
& python suites/lock.py
if ($LASTEXITCODE -ne 0) { $failed += 'approved test scenes' }
if ($failed) { Write-Host "FAILED: $($failed -join ', ')"; exit 1 }
Write-Host 'All checks passed on this PC.'
