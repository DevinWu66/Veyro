# Creates a Veyro shortcut on the current user's Desktop.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root 'dist\Veyro\Veyro.exe'
$ico = Join-Path $root 'dist\Veyro\Veyro.ico'
if (-not (Test-Path $exe)) { throw 'Veyro.exe not found. Run scripts/build.ps1 first.' }
if (-not (Test-Path $ico)) { $ico = Join-Path $root 'src-tauri\icons\icon.ico' }
$desktop = [Environment]::GetFolderPath('Desktop')
$linkPath = Join-Path $desktop 'Veyro.lnk'
$shell = New-Object -ComObject WScript.Shell
$shortcut = $shell.CreateShortcut($linkPath)
$shortcut.TargetPath = $exe
$shortcut.WorkingDirectory = Split-Path -Parent $exe
$shortcut.IconLocation = ($ico + ',0')
$shortcut.Description = 'Veyro - Rust Proxy Desktop'
$shortcut.Save()
Write-Host ('[Veyro] Shortcut created: ' + $linkPath) -ForegroundColor Green