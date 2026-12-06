# ONX

Aplicación de escritorio (Rust) para **descargar, escuchar y ver YouTube**: descargador en máxima calidad,
reproductor de música estilo Spotify con YouTube Music (letras sincronizadas, cola, radio, segundo plano)
y reproductor de videos con recomendaciones, SponsorBlock y sin anuncios. Interfaz glassmorph con modo
simple y modo avanzado, temas animados y paleta personalizada.

> Proyecto personal. Usa [yt-dlp](https://github.com/yt-dlp/yt-dlp); descargar contenido de YouTube puede
> ir contra sus términos de servicio: cada usuario es responsable de lo que descarga.

## Descargar

Ve a **Releases** y baja `ONX-Setup.exe` (Windows 10/11, 64 bits). Trae todo incluido:
yt-dlp, FFmpeg, Deno y Python con ytmusicapi. No hay que instalar nada más.

## Funciones

- Descargas de video (hasta 4K/8K) y audio MP3 con carátula y metadatos; playlists completas.
- Música: búsqueda en YouTube Music, artistas, álbumes, playlists, «Me gusta», radio, recomendaciones.
- Letras sincronizadas (YouTube Music / LRCLIB) con seguimiento palabra por palabra.
- Videos: inicio con recomendaciones, búsqueda, modo cine, modo ambiente, calidades instantáneas,
  mini reproductor flotante, pantalla completa real, SponsorBlock.
- Playlists propias y categorías de «Me gusta».
- Biblioteca agrupada por fecha, artista, playlist o A–Z.
- Bandeja del sistema, teclas multimedia, botones en la vista previa de la barra de tareas, mini reproductor.
- Inicio de sesión en YouTube con captura de cookies (solo se guardan en tu PC).

## Estructura

| Archivo | Qué hace |
|---|---|
| `src/main.rs` | Ventana sin marco (tao + wry/WebView2), IPC, modos, mini reproductor |
| `src/server.rs` | Servidor local `127.0.0.1` con token: API, biblioteca, streaming con Range |
| `src/ytdlp.rs` | Análisis, cola de descargas y progreso (yt-dlp) |
| `src/music.rs` | Lanza y habla con el motor de música (Python) |
| `src/music.py` | Motor: ytmusicapi, yt-dlp, letras, proxy de video, SponsorBlock |
| `src/login.rs` | Inicio de sesión en un navegador aparte y captura de cookies |
| `src/tray.rs`, `src/taskbar.rs` | Bandeja y botones de la barra de tareas (Win32) |
| `src/util.rs` | Configuración, herramientas incluidas, actualizador de yt-dlp |
| `ui/index.html`, `ui/mini.html` | Interfaz completa (se incrusta en el .exe) |
| `ui/hls.min.js` | hls.js (Apache-2.0) para videos HLS |
| `installer/onx.nsi` | Instalador NSIS |

Datos de la app: `%USERPROFILE%\.onx\` (configuración, cookies, caché, `engine.log`).

## Compilar

### Solo el ejecutable

Windows: ejecuta `build.bat` (instala Rust si falta) → `ONX.exe`.
También lo compila GitHub Actions en cada push (pestaña **Actions** → artefacto `ONX-windows`).

### Instalador completo

1. Copia a `dist\onx_stage\`:
   - `ONX.exe` (y `WebView2Loader.dll` si tu compilación lo pide)
   - `bin\yt-dlp\` — build *onedir* de yt-dlp para Windows (`yt-dlp_win.zip`)
   - `bin\ffmpeg\` — FFmpeg *gpl-shared* (ffmpeg.exe, ffprobe.exe y sus DLL)
   - `bin\deno\deno.exe`
   - `bin\python\` — Python 3.12 embebido (python-build-standalone)
   - `bin\music\` — `pip install --target bin\music ytmusicapi "yt-dlp[default]"`
   - `licencias\` — licencias de los componentes anteriores
2. `makensis installer\onx.nsi` → `dist\ONX-Setup.exe`

## Licencias de terceros

yt-dlp (Unlicense), FFmpeg (GPL), Deno (MIT), Python (PSF), ytmusicapi (MIT), hls.js (Apache-2.0),
tao/wry (MIT/Apache-2.0).
