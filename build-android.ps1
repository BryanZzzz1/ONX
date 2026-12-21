cd "d:\Nueva carpeta (5)\onx\src-tauri"
$env:JAVA_HOME="D:\Android\jdk17"; $env:ANDROID_HOME="D:\Android\Sdk"; $env:ANDROID_SDK_ROOT="D:\Android\Sdk"; $env:NDK_HOME="D:\Android\Sdk\ndk\27.2.12479018"; $env:PATH="$env:JAVA_HOME\bin;$env:PATH"; $env:CARGO_TARGET_DIR="D:\onx-build\target"; $env:TEMP="D:\onx-build\tmp"; $env:TMP="D:\onx-build\tmp"
$o = cargo tauri android build --apk --target aarch64 --ci 2>&1 | ForEach-Object { $_ -replace '\x1b\[[0-9;]*m','' }
$o | Select -Last 15
if ($o -match "Finished 1 APK") { cd ..; .\firmar-apk.ps1 3.1.102
$a="src-tauri\gen\android\app\build\outputs\apk\universal\release\ONX-3.1.102-android-arm64.apk"
& "D:\Android\Sdk\build-tools\36.0.0\apksigner.bat" verify --print-certs $a | Select -First 1
& "D:\Android\Sdk\build-tools\36.0.0\aapt2.exe" dump badging $a | Select -First 1 } else { "NO COMPILO" }
