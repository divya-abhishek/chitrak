# Installs chitrak @VERSION@ for you alone. Needs no administrator, and sends nothing.
# Remove it again under Settings > Apps, or with uninstall.ps1 in its folder.
param(
    # Where the download is: a web address or a folder.
    [string]$From = '@URL@',
    [string]$To = "$env:LOCALAPPDATA\Programs\chitrak",
    # Leave out the command "chitrak" in terminals, or the entry in the Start menu.
    [switch]$NoPath,
    [switch]$NoMenu,
    # For tests.
    [string]$Menu = [Environment]::GetFolderPath('Programs'),
    [string]$Settings = 'HKCU:'
)
& {
    $ErrorActionPreference = 'Stop'
    # The progress bar of Windows PowerShell makes downloads many times slower.
    $ProgressPreference = 'SilentlyContinue'
    $version = '@VERSION@'
    $name = '@ZIP@'
    $sha256 = '@SHA256@'

    if (-not [Environment]::Is64BitOperatingSystem -or [Environment]::OSVersion.Version.Major -lt 10) {
        throw 'chitrak needs 64-bit Windows 10 or 11.'
    }
    $exe = Join-Path $To 'chitrak.exe'
    if ((Test-Path -LiteralPath $To) -and -not (Test-Path -LiteralPath $exe) -and (Get-ChildItem -LiteralPath $To -Force)) {
        throw "The folder $To holds other files. Choose another one with -To."
    }

    $temp = Join-Path ([IO.Path]::GetTempPath()) ('chitrak-' + [Guid]::NewGuid())
    New-Item -ItemType Directory -Path $temp | Out-Null
    try {
        $zip = Join-Path $temp $name
        if ($From -match '^https?://') {
            Write-Host "Downloading chitrak $version ..."
            [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
            Invoke-WebRequest -UseBasicParsing -Uri "$($From.TrimEnd('/'))/$name" -OutFile $zip
        } else {
            Copy-Item -LiteralPath (Join-Path $From $name) -Destination $zip
        }
        # Checked before anything in it is opened or run.
        if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $sha256) {
            throw 'The download is damaged or changed, so nothing was installed. Try again later.'
        }
        $new = Join-Path $temp 'new'
        Expand-Archive -LiteralPath $zip -DestinationPath $new
        & (Join-Path $new 'chitrak.exe') --version | Out-Null
        if ($LASTEXITCODE -ne 0) { throw 'chitrak does not start on this PC, so nothing was installed.' }

        New-Item -ItemType Directory -Force -Path $To | Out-Null
        # Windows lets a running program be renamed, but not replaced.
        Get-ChildItem -LiteralPath $To -Filter 'chitrak.old-*.exe' | Remove-Item -Force -ErrorAction SilentlyContinue
        $old = Join-Path $To "chitrak.old-$([Guid]::NewGuid()).exe"
        if (Test-Path -LiteralPath $exe) { Move-Item -LiteralPath $exe -Destination $old }
        try {
            Get-ChildItem -LiteralPath $new | Copy-Item -Destination $To -Force
        } catch {
            if (Test-Path -LiteralPath $old) { Move-Item -LiteralPath $old -Destination $exe -Force }
            throw
        }
        Remove-Item -LiteralPath $old -Force -ErrorAction SilentlyContinue
    } finally {
        Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue
    }

    if (-not $NoPath) {
        $key = "$Settings\Environment"
        # Read without filling in %NAMES%, so that they stay as they are.
        $path = [string](Get-Item -LiteralPath $key).GetValue('Path', '', 'DoNotExpandEnvironmentNames')
        if (@($path -split ';' | ForEach-Object { $_.TrimEnd('\') }) -notcontains $To.TrimEnd('\')) {
            $path = (@($path.TrimEnd(';'), $To) | Where-Object { $_ }) -join ';'
            New-ItemProperty -LiteralPath $key -Name Path -Value $path -PropertyType ExpandString -Force | Out-Null
            # Tells open programs. Removing a variable that does not exist changes nothing else.
            if ($Settings -eq 'HKCU:') { [Environment]::SetEnvironmentVariable('CHITRAK_INSTALL', $null, 'User') }
        }
        if (@($env:Path -split ';') -notcontains $To) { $env:Path = "$env:Path;$To" }
    }
    if (-not $NoMenu) {
        $link = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $Menu 'chitrak.lnk'))
        $link.TargetPath = $exe
        $link.WorkingDirectory = $To
        $link.Description = 'Make videos from templates'
        $link.Save()
    }
    $app = "$Settings\Software\Microsoft\Windows\CurrentVersion\Uninstall\chitrak"
    New-Item -Path $app -Force | Out-Null
    $remove = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$(Join-Path $To 'uninstall.ps1')`""
    $facts = @{
        DisplayName = 'chitrak'; DisplayVersion = $version; Publisher = 'The chitrak authors'
        DisplayIcon = $exe; InstallLocation = $To; UninstallString = $remove
    }
    foreach ($f in $facts.Keys) { New-ItemProperty -LiteralPath $app -Name $f -Value $facts[$f] -Force | Out-Null }
    $size = [int]((Get-ChildItem -LiteralPath $To | Measure-Object Length -Sum).Sum / 1KB)
    foreach ($f in @{ EstimatedSize = $size; NoModify = 1; NoRepair = 1 }.GetEnumerator()) {
        New-ItemProperty -LiteralPath $app -Name $f.Key -Value $f.Value -PropertyType DWord -Force | Out-Null
    }

    Write-Host "chitrak $version is installed in $To"
    if (-not $NoMenu) { Write-Host 'Open it from the Start menu, or type: chitrak' }
}
