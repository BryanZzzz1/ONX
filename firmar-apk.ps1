# Uso: .\firmar-apk.ps1 3.1.8   (despues de `cargo tauri android build --apk --target aarch64`)
param([Parameter(Mandatory)][string]$Version)
$d = "$PSScriptRoot\src-tauri\gen\android\app\build\outputs\apk\universal\release"
$bt = (Get-ChildItem "D:\Android\Sdk\build-tools" | Sort Name | Select -Last 1).FullName
$c = @{}; Get-Content "$env:USERPROFILE\onx-signing\LEEME-claves.txt" | % { $k,$v = $_ -split '=',2; $c[$k] = $v }
& "$bt\zipalign.exe" -f -p 4 "$d\app-universal-release-unsigned.apk" "$d\a.apk"
& "$bt\apksigner.bat" sign --ks $c.storeFile --ks-pass "pass:$($c.storePassword)" --key-pass "pass:$($c.keyPassword)" --ks-key-alias onx --out "$d\ONX-$Version-android-arm64.apk" "$d\a.apk"
Remove-Item "$d\a.apk"; "Listo: $d\ONX-$Version-android-arm64.apk"
