; Instalador de ONX (NSIS). Compilar con:  makensis installer/onx.nsi
; Espera los archivos listos en ..\..\dist\onx_stage (o define STAGE al compilar).
Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"

!ifndef STAGE
  !define STAGE "..\..\dist\onx_stage"
!endif
!ifndef OUTFILE
  !define OUTFILE "..\..\dist\ONX-Setup.exe"
!endif
!define APP "ONX"
!define VERSION "3.1.101"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\ONX"
!define WEBVIEW2_GUID "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

Name "${APP}"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\ONX"
InstallDirRegKey HKCU "Software\ONX" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
SetCompressorDictSize 64
BrandingText "ONX ${VERSION}"
ShowInstDetails nevershow
ShowUninstDetails nevershow

VIProductVersion "3.1.28.0"
VIAddVersionKey /LANG=1034 "ProductName" "ONX"
VIAddVersionKey /LANG=1034 "FileDescription" "Instalador de ONX"
VIAddVersionKey /LANG=1034 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1034 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1034 "LegalCopyright" "Uso personal"

!define MUI_ICON "..\src-tauri\assets\icon.ico"
!define MUI_UNICON "..\src-tauri\assets\icon.ico"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "Bienvenido a ONX"
!define MUI_WELCOMEPAGE_TEXT "ONX descarga videos y audio en la mejor calidad (hasta 4K/8K) es un reproductor de música estilo Spotify con YouTube Music (con letras sincronizadas) y un reproductor de videos sin anuncios con recomendaciones.$\r$\n$\r$\nTodo lo necesario (yt-dlp, FFmpeg, Deno y el motor de música) viene incluido: no tienes que instalar nada más.$\r$\n$\r$\nPresiona Siguiente para continuar."
!define MUI_FINISHPAGE_RUN "$INSTDIR\ONX.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Abrir ONX ahora"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Spanish"

Section "ONX" SecMain
  SectionIn RO
  ; Si ONX está abierto (actualización), cerrarlo antes de copiar.
  nsExec::Exec 'taskkill /IM ONX.exe /F'
  Sleep 400

  ; Migración desde YVD (nombre anterior): quita la instalación vieja y sus accesos.
  nsExec::Exec 'taskkill /IM YVD.exe /F'
  Delete "$SMPROGRAMS\YVD.lnk"
  Delete "$DESKTOP\YVD.lnk"
  ReadRegStr $1 HKCU "Software\YVD" "InstallDir"
  StrCmp $1 "" old_done
    Delete "$1\YVD.exe"
    Delete "$1\WebView2Loader.dll"
    Delete "$1\Desinstalar YVD.exe"
    RMDir /r "$1\bin"
    RMDir /r "$1\licencias"
    RMDir "$1"
    DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\YVD"
    DeleteRegKey HKCU "Software\YVD"
  old_done:

  SetOutPath "$INSTDIR"
  ; Limpia herramientas de una versión anterior (evita mezclar archivos viejos).
  RMDir /r "$INSTDIR\bin"
  File "${STAGE}\ONX.exe"
  File /nonfatal "${STAGE}\WebView2Loader.dll"
  File /r "${STAGE}\bin"
  File /r "${STAGE}\licencias"
  WriteUninstaller "$INSTDIR\Desinstalar ONX.exe"

  ; Accesos directos
  CreateShortcut "$SMPROGRAMS\ONX.lnk" "$INSTDIR\ONX.exe" "" "$INSTDIR\ONX.exe" 0
  CreateShortcut "$DESKTOP\ONX.lnk" "$INSTDIR\ONX.exe" "" "$INSTDIR\ONX.exe" 0

  ; Registro para "Aplicaciones instaladas"
  WriteRegStr HKCU "Software\ONX" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "ONX"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "ONX"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\ONX.exe"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Desinstalar ONX.exe"'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" "$0"

  ; WebView2 (viene con Windows 10/11; se revisa por si acaso)
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\${WEBVIEW2_GUID}" "pv"
  StrCmp $0 "" 0 wv_ok
  ReadRegStr $0 HKLM "SOFTWARE\Microsoft\EdgeUpdate\Clients\${WEBVIEW2_GUID}" "pv"
  StrCmp $0 "" 0 wv_ok
  ReadRegStr $0 HKCU "Software\Microsoft\EdgeUpdate\Clients\${WEBVIEW2_GUID}" "pv"
  StrCmp $0 "" 0 wv_ok
    MessageBox MB_YESNO|MB_ICONINFORMATION "ONX necesita «Microsoft Edge WebView2 Runtime», que no parece estar instalado.$\r$\n$\r$\n¿Abrir la página de descarga de Microsoft?" IDNO wv_ok
    ExecShell "open" "https://go.microsoft.com/fwlink/p/?LinkId=2124703"
  wv_ok:
SectionEnd

Section "Uninstall"
  nsExec::Exec 'taskkill /IM ONX.exe /F'
  Sleep 400
  Delete "$SMPROGRAMS\ONX.lnk"
  Delete "$DESKTOP\ONX.lnk"
  ; Solo se borra lo que instaló ONX (nunca la carpeta completa a ciegas).
  Delete "$INSTDIR\ONX.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  RMDir /r "$INSTDIR\bin"
  RMDir /r "$INSTDIR\licencias"
  Delete "$INSTDIR\Desinstalar ONX.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINST_KEY}"
  DeleteRegKey HKCU "Software\ONX"
  MessageBox MB_YESNO|MB_ICONQUESTION "¿Borrar también tus ajustes, la sesión de YouTube y la biblioteca de ONX?$\r$\n$\r$\n(Tus videos descargados NO se borran.)" IDNO keep_data
    RMDir /r "$PROFILE\.onx"
  keep_data:
SectionEnd
