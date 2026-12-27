$ErrorActionPreference = 'Stop'
$root = Join-Path $env:LOCALAPPDATA 'Programs\WhyLag'
$exe = Join-Path $root 'WhyLag.exe'
$desktop = Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) 'WhyLag.lnk'
$menu = Join-Path ([Environment]::GetFolderPath('Programs')) 'WhyLag.lnk'
if ((Test-Path $root) -or (Test-Path $desktop) -or (Test-Path $menu)) {
    throw 'Test requires a clean runner'
}
$p = Start-Process .\WhyLag-Setup.exe -ArgumentList '/S' -Wait -PassThru
if ($p.ExitCode -ne 0) { throw "Setup failed ($($p.ExitCode))" }
if ((Get-FileHash $exe).Hash -ne (Get-FileHash .\WhyLag.exe).Hash) {
    throw 'Installed binary differs from tested build'
}
$shell = New-Object -ComObject WScript.Shell
foreach ($link in @($desktop, $menu)) {
    if (!(Test-Path $link) -or $shell.CreateShortcut($link).TargetPath -ne $exe) {
        throw "Invalid shortcut $link"
    }
}
$p = Start-Process (Join-Path $root 'Uninstall.exe') -ArgumentList '/S' -Wait -PassThru
if ($p.ExitCode -ne 0) { throw "Uninstall failed ($($p.ExitCode))" }
foreach ($path in @($exe, $desktop, $menu)) {
    if (Test-Path $path) { throw "Uninstaller left $path" }
}
