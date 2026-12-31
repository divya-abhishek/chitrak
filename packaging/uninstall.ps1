# Removes chitrak from this account. Your videos and projects stay.
param(
    # For tests.
    [string]$Menu = [Environment]::GetFolderPath('Programs'),
    [string]$Settings = 'HKCU:'
)
$ErrorActionPreference = 'Stop'
$folder = $PSScriptRoot
$exe = Join-Path $folder 'chitrak.exe'
Get-ChildItem -LiteralPath $folder -Filter 'chitrak.old-*.exe' | Remove-Item -Force -ErrorAction SilentlyContinue
try {
    # A copy from before an update that is still open.
    if (Get-ChildItem -LiteralPath $folder -Filter 'chitrak.old-*.exe') { throw 'in use' }
    if (Test-Path -LiteralPath $exe) { Remove-Item -LiteralPath $exe -Force }
} catch {
    Write-Host 'chitrak is still open. Close its windows, then try again.'
    if ($Settings -eq 'HKCU:') { Start-Sleep 5 }
    exit 1
}

$key = "$Settings\Environment"
$path = [string](Get-Item -LiteralPath $key).GetValue('Path', '', 'DoNotExpandEnvironmentNames')
$left = @($path -split ';' | Where-Object { $_.TrimEnd('\') -ne $folder }) -join ';'
if ($left -ne $path) {
    New-ItemProperty -LiteralPath $key -Name Path -Value $left -PropertyType ExpandString -Force | Out-Null
    if ($Settings -eq 'HKCU:') { [Environment]::SetEnvironmentVariable('CHITRAK_INSTALL', $null, 'User') }
}
$link = Join-Path $Menu 'chitrak.lnk'
if ((Test-Path -LiteralPath $link) -and (New-Object -ComObject WScript.Shell).CreateShortcut($link).TargetPath -eq $exe) {
    Remove-Item -LiteralPath $link
}
Remove-Item -Path "$Settings\Software\Microsoft\Windows\CurrentVersion\Uninstall\chitrak" -Recurse -ErrorAction SilentlyContinue
# Only the files that the installer put there.
foreach ($f in 'READ ME.txt', 'LICENSE', 'NOTICE', 'THIRD_PARTY.md', 'LIBRARIES.txt', 'uninstall.ps1') {
    Remove-Item -LiteralPath (Join-Path $folder $f) -Force -ErrorAction SilentlyContinue
}
Set-Location $env:SystemRoot
if (-not (Get-ChildItem -LiteralPath $folder -Force)) {
    Remove-Item -LiteralPath $folder -ErrorAction SilentlyContinue
}
Write-Host 'chitrak is removed. Your videos and projects are still in Videos\chitrak.'
