# Compila Plume y lo deja junto a sus carpetas `listas` y `extensiones`.
$cargo = "$env:USERPROFILE\.cargo\bin\cargo.exe"; if (-not (Test-Path $cargo)) { $cargo = 'cargo' }
Push-Location $PSScriptRoot
& $cargo build --release; $r = $LASTEXITCODE
if (-not $r) { Copy-Item 'target\release\plume.exe' '..\Plume.exe' -Force }
Pop-Location; exit $r
