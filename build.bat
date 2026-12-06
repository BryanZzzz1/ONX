@echo off
chcp 65001 >nul
title Compilando ONX
cd /d "%~dp0src-tauri"

rem windres (iconos del .exe) falla si la ruta tiene espacios: en ese caso se compila en otra carpeta.
if not "%~dp0"=="%~dp0: =%" set CARGO_TARGET_DIR=%LOCALAPPDATA%\onx-target

echo.
echo  ==============================================
echo     ONX - compilando el ejecutable
echo  ==============================================
echo.

where cargo >nul 2>nul
if errorlevel 1 (
  echo [1/2] Rust no esta instalado. Instalando con winget...
  winget install -e --id Rustlang.Rustup --accept-source-agreements --accept-package-agreements
  echo.
  echo [2/2] Instalando las herramientas de compilacion de Microsoft ^(C++ Build Tools^)...
  echo       Esto puede tardar varios minutos y pesa unos GB.
  winget install -e --id Microsoft.VisualStudio.2022.BuildTools --accept-source-agreements --accept-package-agreements --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
  echo.
  echo  Listo. CIERRA esta ventana y vuelve a abrir build.bat para compilar.
  pause
  exit /b
)

echo Compilando en modo release ^(la primera vez tarda unos minutos^)...
echo.
cargo build --release
if errorlevel 1 (
  echo.
  echo  ERROR al compilar.
  echo  Si dice "link.exe not found", instala las C++ Build Tools con:
  echo    winget install -e --id Microsoft.VisualStudio.2022.BuildTools --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
  echo  y vuelve a ejecutar build.bat
  pause
  exit /b 1
)

if defined CARGO_TARGET_DIR (copy /y "%CARGO_TARGET_DIR%\release\onx.exe" "%~dp0ONX.exe" >nul) else (copy /y "target\release\onx.exe" "%~dp0ONX.exe" >nul)
echo.
echo  ==============================================
echo   LISTO:  "ONX.exe"  en esta carpeta
echo  ==============================================
echo.
echo  Recuerda tener instalados:  yt-dlp ^(pip install -U yt-dlp^), ffmpeg y Deno.
echo.
start "" explorer /select,"%~dp0ONX.exe"
pause
