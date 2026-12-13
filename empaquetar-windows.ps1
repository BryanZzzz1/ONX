# Empaqueta ONX para Windows: instalador, zip y la actualizacion pequena (solo ONX.exe + su huella SHA-256).
# Uso (desde la raiz del repo):  .\empaquetar-windows.ps1 3.1.67
# Requiere Rust, NSIS y la carpeta dist\onx_stage con las herramientas incluidas (bin\, licencias\).
param([Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'src-tauri\target' }
Push-Location (Join-Path $root 'src-tauri'); try { cargo build --release; if ($LASTEXITCODE) { throw 'cargo fallo' } } finally { Pop-Location }
$exe = Join-Path $target 'release\onx.exe'
$stage = Join-Path $root 'dist\onx_stage'
Copy-Item $exe (Join-Path $stage 'ONX.exe') -Force
$nsis = 'C:\Program Files (x86)\NSIS\makensis.exe'
& $nsis /V1 "/DOUTFILE=$root\dist\ONX-$Version-Setup.exe" "/DSTAGE=$stage" (Join-Path $root 'installer\onx.nsi')
Compress-Archive -Path "$stage\*" -DestinationPath (Join-Path $root "dist\ONX-$Version-windows.zip") -Force
# Actualizacion pequena: la app la descarga, comprueba la huella y se reinicia sola
$app = Join-Path $root "dist\ONX-$Version-windows-app.exe"
Copy-Item $exe $app -Force
$h = (Get-FileHash $app -Algorithm SHA256).Hash.ToLower()
Set-Content -Path "$app.sha256" -Value "$h  ONX-$Version-windows-app.exe" -Encoding ascii
Get-ChildItem "$root\dist\ONX-$Version*" | Select-Object Name, Length
