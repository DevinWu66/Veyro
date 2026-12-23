param(
    [switch]$DebugBuild,
    [switch]$SkipTests
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$cargo = $null
$cmd = Get-Command cargo -ErrorAction SilentlyContinue
if ($cmd) { $cargo = $cmd.Source }
if (-not $cargo) { throw 'Rust toolchain not found. Install Rust from https://rustup.rs and reopen the terminal.' }

function Invoke-Cargo {
    param([string[]]$CargoArgs)
    $proc = Start-Process -FilePath $cargo -ArgumentList $CargoArgs -NoNewWindow -Wait -PassThru
    return $proc.ExitCode
}

Push-Location $root
try {
    if (-not $SkipTests) {
        Write-Host '[Veyro] Running core tests...' -ForegroundColor Cyan
        $code = Invoke-Cargo @('test', '-p', 'veyro-core')
        if ($code -ne 0) { throw 'Core tests failed.' }
    }
    if ($DebugBuild) {
        Write-Host '[Veyro] Building debug desktop binary...' -ForegroundColor Cyan
        $code = Invoke-Cargo @('build', '-p', 'veyro', '--bin', 'Veyro')
        $exe = Join-Path $root 'target\debug\Veyro.exe'
        $dest = Join-Path $root 'dist\Veyro-Debug'
    } else {
        Write-Host '[Veyro] Building release desktop binary...' -ForegroundColor Cyan
        $code = Invoke-Cargo @('build', '--release', '-p', 'veyro', '--bin', 'Veyro')
        $exe = Join-Path $root 'target\release\Veyro.exe'
        $dest = Join-Path $root 'dist\Veyro'
    }
    if ($code -ne 0) { throw 'Desktop build failed.' }
    if (Test-Path $dest) { Remove-Item -LiteralPath $dest -Recurse -Force }
    New-Item -ItemType Directory -Path $dest -Force | Out-Null
    Copy-Item -LiteralPath $exe -Destination (Join-Path $dest 'Veyro.exe') -Force
    Copy-Item -LiteralPath (Join-Path $root 'runtime') -Destination (Join-Path $dest 'runtime') -Recurse -Force
    Copy-Item -LiteralPath (Join-Path $root 'README.md') -Destination $dest -Force
    Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination $dest -Force
    Copy-Item -LiteralPath (Join-Path $root 'src-tauri\icons\icon.ico') -Destination (Join-Path $dest 'Veyro.ico') -Force
    Copy-Item -LiteralPath (Join-Path $root 'docs') -Destination (Join-Path $dest 'docs') -Recurse -Force
    Write-Host ('[Veyro] Ready: ' + (Join-Path $dest 'Veyro.exe')) -ForegroundColor Green
    $hash = (Get-FileHash (Join-Path $dest 'Veyro.exe') -Algorithm SHA256).Hash
    Write-Host ('[Veyro] SHA-256: ' + $hash)
} finally {
    Pop-Location
}
