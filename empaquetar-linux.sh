#!/usr/bin/env bash
# Empaqueta ONX para Linux (x86_64): carpeta con todo incluido, .tar.gz con instalador y .deb.
# Uso (desde la raiz del repo, despues de `cargo build --release --bin onx` en src-tauri):
#   ./empaquetar-linux.sh 3.1.87
# Necesita: curl, tar, unzip, xz, dpkg-deb y gh (gh solo sirve para encontrar el Python incluido).
set -euo pipefail
VER="${1:?uso: ./empaquetar-linux.sh <version>}"
ROOT="$(cd "$(dirname "$0")" && pwd)"
TARGET="${CARGO_TARGET_DIR:-$ROOT/src-tauri/target}"
OUT="$ROOT/dist/linux"
STAGE="$OUT/ONX"
rm -rf "$OUT"
mkdir -p "$STAGE/bin/python" "$STAGE/bin/music" "$STAGE/bin/ffmpeg" "$STAGE/bin/deno" "$STAGE/bin/yt-dlp" "$STAGE/licencias"
cp "$TARGET/release/onx" "$STAGE/onx"
chmod +x "$STAGE/onx"
cp "$ROOT/src-tauri/icons/icon.png" "$STAGE/onx.png"
cp "$ROOT/LICENSE" "$STAGE/licencias/ONX-LICENSE.txt"

echo "== Python incluido"
PYURL=$(gh release view --repo astral-sh/python-build-standalone --json assets --jq '[.assets[].url | select(test("cpython-3\\.12\\.[0-9]+(\\+|%2B)[0-9]+-x86_64-unknown-linux-gnu-install_only\\.tar\\.gz$"))][0]')
curl -fsSL "$PYURL" -o "$OUT/py.tgz"
tar -xzf "$OUT/py.tgz" -C "$STAGE/bin/python" --strip-components=1
"$STAGE/bin/python/bin/python3" -m pip install --no-cache-dir --upgrade --target "$STAGE/bin/music" ytmusicapi "yt-dlp[default]" mutagen requests
find "$STAGE/bin/music" -name "__pycache__" -type d -prune -exec rm -rf {} + || true

echo "== yt-dlp, ffmpeg y deno"
curl -fsSL https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux -o "$STAGE/bin/yt-dlp/yt-dlp"
chmod +x "$STAGE/bin/yt-dlp/yt-dlp"
mkdir "$OUT/ff"
if curl -fsSL --connect-timeout 20 --retry 2 https://johnvansickle.com/ffmpeg/releases/ffmpeg-release-amd64-static.tar.xz -o "$OUT/ff.txz"; then
  tar -xJf "$OUT/ff.txz" -C "$OUT/ff" --strip-components=1
else
  echo "johnvansickle.com no responde; uso BtbN"
  curl -fsSL --retry 3 https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-linux64-gpl.tar.xz -o "$OUT/ff.txz"
  tar -xJf "$OUT/ff.txz" -C "$OUT/ff" --strip-components=1
  cp "$OUT/ff/bin/ffmpeg" "$OUT/ff/bin/ffprobe" "$OUT/ff/"
  cp "$OUT/ff/LICENSE.txt" "$OUT/ff/GPLv3.txt" 2>/dev/null || true
fi
cp "$OUT/ff/ffmpeg" "$OUT/ff/ffprobe" "$STAGE/bin/ffmpeg/"
cp "$OUT/ff/GPLv3.txt" "$STAGE/licencias/FFmpeg-GPLv3.txt" 2>/dev/null || true
curl -fsSL https://github.com/denoland/deno/releases/latest/download/deno-x86_64-unknown-linux-gnu.zip -o "$OUT/deno.zip"
unzip -q -o "$OUT/deno.zip" -d "$STAGE/bin/deno"
chmod +x "$STAGE/bin/deno/deno"
rm -rf "$OUT/ff" "$OUT"/py.tgz "$OUT"/ff.txz "$OUT"/deno.zip

# ---- instalador del .tar.gz (para tu usuario, sin permisos de administrador)
cat > "$STAGE/install.sh" <<'INST'
#!/usr/bin/env bash
# Instala ONX para tu usuario: ~/.local/opt/ONX + acceso directo en el menu de aplicaciones.
set -e
DIR="$(cd "$(dirname "$0")" && pwd)"
DEST="$HOME/.local/opt/ONX"
mkdir -p "$HOME/.local/opt" "$HOME/.local/bin" "$HOME/.local/share/applications" "$HOME/.local/share/icons/hicolor/512x512/apps"
rm -rf "$DEST"
cp -a "$DIR" "$DEST"
rm -f "$DEST/install.sh"
ln -sf "$DEST/onx" "$HOME/.local/bin/onx"
cp "$DEST/onx.png" "$HOME/.local/share/icons/hicolor/512x512/apps/onx.png"
cat > "$HOME/.local/share/applications/onx.desktop" <<DESK
[Desktop Entry]
Type=Application
Name=ONX
Comment=Videos, musica y descargas de YouTube
Exec=$DEST/onx
Icon=onx
Terminal=false
Categories=AudioVideo;Audio;Video;Network;
StartupWMClass=onx
DESK
update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
echo "ONX instalado. Abrelo desde el menu de aplicaciones o con:  onx"
echo "Necesita GTK3 y WebKitGTK 4.1 (Ubuntu/Debian: libwebkit2gtk-4.1-0 | Arch/Omarchy: webkit2gtk-4.1 | Fedora: webkit2gtk4.1)."
echo "Para que suene el audio y el video hacen falta los codecs de GStreamer (Ubuntu/Debian: gstreamer1.0-plugins-good gstreamer1.0-plugins-bad gstreamer1.0-libav | Arch/Omarchy: gst-plugins-good gst-plugins-bad gst-libav | Fedora: gstreamer1-plugins-good gstreamer1-plugins-bad-free gstreamer1-libav)."
INST
chmod +x "$STAGE/install.sh"
cat > "$STAGE/desinstalar.sh" <<'UNINST'
#!/usr/bin/env bash
rm -rf "$HOME/.local/opt/ONX" "$HOME/.local/bin/onx" "$HOME/.local/share/applications/onx.desktop" "$HOME/.local/share/icons/hicolor/512x512/apps/onx.png"
echo "ONX desinstalado (tus datos quedan en ~/.onx)."
UNINST
chmod +x "$STAGE/desinstalar.sh"

echo "== tar.gz"
tar -czf "$ROOT/dist/ONX-$VER-linux-x86_64.tar.gz" -C "$OUT" ONX

echo "== .deb"
D="$OUT/deb"
mkdir -p "$D/DEBIAN" "$D/opt" "$D/usr/bin" "$D/usr/share/applications" "$D/usr/share/icons/hicolor/512x512/apps"
cp -a "$STAGE" "$D/opt/onx"
rm -f "$D/opt/onx/install.sh" "$D/opt/onx/desinstalar.sh"
ln -s /opt/onx/onx "$D/usr/bin/onx"
cp "$STAGE/onx.png" "$D/usr/share/icons/hicolor/512x512/apps/onx.png"
cat > "$D/usr/share/applications/onx.desktop" <<DESK
[Desktop Entry]
Type=Application
Name=ONX
Comment=Videos, musica y descargas de YouTube
Exec=/opt/onx/onx
Icon=onx
Terminal=false
Categories=AudioVideo;Audio;Video;Network;
StartupWMClass=onx
DESK
SIZE=$(du -sk "$D" | cut -f1)
cat > "$D/DEBIAN/control" <<CTRL
Package: onx
Version: $VER
Section: sound
Priority: optional
Architecture: amd64
Installed-Size: $SIZE
Depends: libgtk-3-0, libwebkit2gtk-4.1-0 | libwebkit2gtk-4.0-37, xdg-utils, gstreamer1.0-plugins-good, gstreamer1.0-libav, polkitd | policykit-1
Recommends: gstreamer1.0-plugins-bad, gstreamer1.0-gl, gstreamer1.0-pulseaudio | gstreamer1.0-pipewire
Maintainer: ONX <onx@users.noreply.github.com>
Description: ONX - videos, musica y descargas de YouTube
 Reproduce y descarga videos y musica de YouTube. Incluye yt-dlp, ffmpeg y deno.
CTRL
dpkg-deb --build --root-owner-group "$D" "$ROOT/dist/ONX-$VER-linux-amd64.deb" >/dev/null
rm -rf "$D"
cd "$ROOT/dist"
sha256sum "ONX-$VER-linux-x86_64.tar.gz" "ONX-$VER-linux-amd64.deb" > "ONX-$VER-linux.sha256"
ls -la | grep "ONX-$VER-linux"
