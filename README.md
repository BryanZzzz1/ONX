<div align="center">

<img src="src-tauri/assets/icon.png" alt="ONX" width="120">

# ONX

**Descarga, escucha y mira YouTube desde una sola app: Windows, Linux y Android.**

<br>

[![Descargar](https://img.shields.io/badge/%E2%AC%87%20Descargar-v3.1.105-8b5cf6?style=for-the-badge)](https://github.com/BryanZzzz1/ONX/releases/latest)
[![Licencia](https://img.shields.io/badge/Licencia-MIT-f472b6?style=for-the-badge)](LICENSE)

![Rust](https://img.shields.io/badge/Rust-edici%C3%B3n%202024-dea584?style=flat-square&logo=rust&logoColor=black)
![Android](https://img.shields.io/badge/Android-11%2B-3ddc84?style=flat-square&logo=android&logoColor=white)
![Tauri](https://img.shields.io/badge/Tauri-2-24c8db?style=flat-square&logo=tauri&logoColor=white)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4?style=flat-square&logo=windows11&logoColor=white)
![Linux](https://img.shields.io/badge/Linux-Ubuntu%20%7C%20Debian%20%7C%20Arch-fcc624?style=flat-square&logo=linux&logoColor=black)
![WebView2](https://img.shields.io/badge/WebView2-ventana-0078d4?style=flat-square&logo=microsoftedge&logoColor=white)
![yt-dlp](https://img.shields.io/badge/yt--dlp-descargas-ff0000?style=flat-square&logo=youtube&logoColor=white)
![FFmpeg](https://img.shields.io/badge/FFmpeg-conversi%C3%B3n-007808?style=flat-square&logo=ffmpeg&logoColor=white)
![Python](https://img.shields.io/badge/Python-3.12-3776ab?style=flat-square&logo=python&logoColor=white)

**[Descargar](#-descargar) · [Qué hace](#-qué-hace) · [La aplicación](#-la-aplicación) · [Windows](#-windows) · [Linux](#-linux) · [Android](#-android) · [Privacidad](#-privacidad) · [Tecnología](#-tecnología) · [Compilar](#-compilar-desde-el-código-fuente) · [Roadmap](#-roadmap) · [Licencia](#️-licencia-y-créditos)**

<br>

</div>

---

ONX es una aplicación para **Windows**, **Linux** y **Android** escrita en **Rust** con **Tauri 2**. Reúne en una interfaz tipo *glassmorph*
un **descargador** en máxima calidad, un **reproductor de música** al estilo Spotify apoyado en YouTube Music
(con letras sincronizadas) y un **reproductor de videos** con recomendaciones, SponsorBlock y sin anuncios.
Las cookies y la configuración se guardan solo en tu dispositivo.

> ⚠️ Proyecto personal. Usa [yt-dlp](https://github.com/yt-dlp/yt-dlp); descargar contenido de YouTube puede ir
> contra sus términos de servicio. Cada usuario es responsable de lo que descarga.

## ⬇️ Descargar

Todo se publica en las [*Releases*](https://github.com/BryanZzzz1/ONX/releases/latest) de GitHub (ONX no está en Google Play ni en la Microsoft Store).

| Plataforma | Versión | Archivo | Requisitos | Guía |
|---|---|---|---|---|
| 🖥️ **Windows** | **3.1.105** | `ONX-<versión>-Setup.exe` | Windows 10 u 11 de 64 bits | [Instalar en Windows](#-windows) |
| 🐧 **Linux** (Ubuntu, Debian, Mint…) | **3.1.105** | `ONX-<versión>-linux-amd64.deb` | x86_64 · WebKitGTK 4.1 y GStreamer (el `.deb` los instala) | [Instalar en Linux](#-linux) |
| 🐧 **Linux** (Arch, Omarchy, Fedora…) | **3.1.105** | `ONX-<versión>-linux-x86_64.tar.gz` | x86_64 · `webkit2gtk-4.1` y códecs de GStreamer | [Instalar en Linux](#-linux) |
| 📱 **Android** | **3.1.93** | `ONX-<versión>-android-arm64.apk` | Android 11 o superior, 64 bits (`arm64-v8a`) | [Instalar en Android](#-android) |

> Versiones actuales: **Windows, Linux y Android 3.1.105**. En cada *release* solo aparecen los archivos de las plataformas que cambiaron; la app de cada sistema busca sola la versión más nueva que trae su archivo.

## ✨ Qué hace

| | |
|---|---|
| ⬇️ **Descargas** | Video hasta 4K/8K y audio MP3 con carátula y metadatos. Playlists completas y avisos de descarga agrupados. Un botón abajo del menú aparece mientras se baja algo y abre la cola con el progreso de cada descarga. |
| 🎵 **Música** | Búsqueda en YouTube Music, artistas, álbumes, playlists, «Me gusta», radio y recomendaciones. Cola, segundo plano y teclas multimedia. |
| 🎤 **Letras** | Sincronizadas (YouTube Music / LRCLIB) con seguimiento palabra por palabra y a pantalla completa, también en canciones descargadas. |
| 🎬 **Videos** | Inicio con recomendaciones, búsqueda, modo ambiente, calidad instantánea (Auto / 1080p / 720p / …) con respaldo automático de sonido, mini reproductor flotante, pantalla completa real y **SponsorBlock**. |
| 📚 **Biblioteca** | Agrupada por fecha, artista, playlist o A–Z. Playlists propias y categorías de «Me gusta». Una sola barra de búsqueda por pestaña. |
| 🔗 **Compartir** | Una canción, una playlist, un álbum o una búsqueda se convierten en una **imagen con un marcador** (y un **código** de 11 caracteres) que lee la app OID en el móvil y abre en ONX. En Windows y Linux, **Recibir** (menú lateral) acepta ese código o enlace. [Cómo funciona](#-compartir-entre-dispositivos). |
| 📱 **Android** | Interfaz móvil, música y video en segundo plano con notificación, modo sin conexión automático, importar playlists de YouTube Music, Spotify (datos públicos) o CSV, y actualizaciones dentro de la app. [Ver detalle](#-android). |
| 🐧 **Linux** | Paquete `.deb` y `.tar.gz` con todo incluido, inicio de sesión con Chrome, Chromium, Edge, Brave o Firefox y actualización desde Ajustes. |
| 🖥️ **Integración con Windows** | Bandeja del sistema, teclas multimedia, botones en la vista previa de la barra de tareas y mini reproductor. |
| 🎨 **Tu estilo** | Temas animados, paleta personalizada y modo ambiente en toda la app. |
| 🔒 **Privado** | Sin nube ni telemetría por defecto (los informes de errores son opcionales y anónimos). El servidor interno solo escucha en `127.0.0.1` con un token. El inicio de sesión de YouTube captura cookies que **solo se guardan en tu dispositivo**. La versión 3.1.92 pasó una auditoría de seguridad por partes (servidor local, inicio de sesión, motor, interfaz y Android) y se corrigieron los hallazgos. |

## 💻 La aplicación

<div align="center">

<img src="docs/img/app-letras.png" alt="Letras sincronizadas a pantalla completa" width="100%">

*Letras sincronizadas a pantalla completa, con la carátula y el fondo que cambia de color.*

</div>

<table>
<tr>
<td width="50%"><img src="docs/img/app-musica.png" alt="Inicio de Música con recomendaciones"><br><sub><b>Música.</b> Accesos a «Me gusta», descargadas y playlists, y recomendaciones según lo que escuchas.</sub></td>
<td width="50%"><img src="docs/img/app-megusta.png" alt="Lista Me gusta con categorías"><br><sub><b>Me gusta.</b> Tus favoritos con categorías propias (entrenar, chill, estudiar…).</sub></td>
</tr>
<tr>
<td width="50%"><img src="docs/img/app-cola.png" alt="Cola de reproducción con radio automática"><br><sub><b>Cola y radio automática.</b> Lo que suena ahora y lo que viene después.</sub></td>
<td width="50%"><img src="docs/img/ui-compartir.png" alt="Compartir un álbum con marcador"><br><sub><b>Compartir.</b> Canciones, álbumes, playlists y búsquedas con un marcador, un código o un enlace. En Windows y Linux se reciben desde «Recibir» (<code>Ctrl+V</code> también sirve). Las descargas (video hasta 4K/8K, MP3, playlists) se lanzan desde sus botones o pegando un link.</sub></td>
</tr>
<tr>
<td colspan="2"><img src="docs/img/ui-bienvenida.png" alt="Bienvenida: conecta tu cuenta de YouTube"><br><sub><b>Primer inicio.</b> Conectar la cuenta es opcional; solo se guardan las cookies, en tu PC.</sub></td>
</tr>
</table>

<div align="center">

<img src="docs/img/ui-temas.png" alt="Ajustes: paletas y animación del fondo" width="100%">

*Ajustes → Apariencia: Medianoche, Neón, Océano, Atardecer, Galaxia, Aurora boreal, Bosque, Sakura, Lava, Vice City, Monocromo, las variantes PitchBlack y una paleta personalizada.*

</div>

## 🖥️ Windows

### Instalar

1. Descarga **`ONX-Setup.exe`** desde la [última *release*](https://github.com/BryanZzzz1/ONX/releases/latest).
2. Ejecútalo y sigue los pasos. Trae todo incluido: **yt-dlp, FFmpeg, Deno y Python con ytmusicapi**. No hay
   que instalar nada más.

> ⚠️ El instalador **aún no está firmado**: Windows SmartScreen puede avisar con «Windows protegió su PC».
> Pulsa **Más información → Ejecutar de todas formas**.

### Requisitos

| | Mínimo |
|---|---|
| Sistema | Windows 10 o 11, 64 bits |
| Componente | Microsoft Edge WebView2 Runtime (ya viene con Windows 11 y con Edge) |
| Internet | Necesario para buscar, reproducir y descargar |

Los datos de la app están en `%USERPROFILE%\.onx\` (configuración, cookies, caché y `engine.log`).

## 🐧 Linux

Versión de escritorio para **x86_64**, con la misma base de código y el mismo motor de música que Windows. Trae incluidos **yt-dlp, FFmpeg, Deno y Python con ytmusicapi**.

### Instalar

**Ubuntu, Debian, Linux Mint y derivadas** — descarga `ONX-<versión>-linux-amd64.deb` desde la [última *release*](https://github.com/BryanZzzz1/ONX/releases/latest) e instálalo (esto también trae WebKitGTK y los códecs de GStreamer):

```
sudo apt install ./ONX-<versión>-linux-amd64.deb
```

**Arch, Omarchy, Fedora y otras** — descarga `ONX-<versión>-linux-x86_64.tar.gz`, descomprímelo y ejecuta el instalador (instala para tu usuario, sin permisos de administrador):

```
tar xzf ONX-<versión>-linux-x86_64.tar.gz
cd ONX && ./install.sh
```

Necesitas `webkit2gtk-4.1` y los códecs de GStreamer (en Arch/Omarchy: `webkit2gtk-4.1 gst-plugins-good gst-plugins-bad gst-libav`; en Fedora: `webkit2gtk4.1 gstreamer1-plugins-good gstreamer1-plugins-bad-free gstreamer1-libav`). Sin los códecs la ventana abre pero el audio y el video no suenan («La operación no es soportada»).

Para quitarlo: `sudo apt remove onx` (`.deb`) o `~/.local/opt/ONX/desinstalar.sh` (`.tar.gz`). Los datos están en `~/.onx/`.

### Si algo no funciona (librerías del sistema)

ONX trae su propio Python, yt-dlp, FFmpeg y Deno; **lo único que pone el sistema** es la ventana (WebKitGTK) y los códecs (GStreamer). Si la ventana no abre, o abre pero el audio o el video no suenan, instala o reinstala esas librerías según tu distribución:

| Distribución | Comando |
|---|---|
| Ubuntu 22.04 o más nuevo, Debian 12, Linux Mint | `sudo apt install libwebkit2gtk-4.1-0 gstreamer1.0-plugins-good gstreamer1.0-plugins-bad gstreamer1.0-libav gstreamer1.0-gl xdg-utils` |
| Arch, Omarchy, Manjaro, EndeavourOS | `sudo pacman -S webkit2gtk-4.1 gst-plugins-good gst-plugins-bad gst-libav` |
| Fedora | `sudo dnf install webkit2gtk4.1 gstreamer1-plugins-good gstreamer1-plugins-bad-free gstreamer1-libav` (si `gstreamer1-libav` no aparece, activa antes el repositorio RPM Fusion) |
| openSUSE | `sudo zypper install libwebkit2gtk-4_1-0 gstreamer-plugins-good gstreamer-plugins-bad gstreamer-plugins-libav` |

Otros problemas conocidos:

- **No suena nada, pero la ventana abre** (error «La operación no es soportada»): faltan los códecs de AAC. Comprueba con `gst-inspect-1.0 avdec_aac`; si dice que no existe, instala `gstreamer1.0-libav` (`gst-libav` en Arch).
- **Sin salida de audio:** hace falta PulseAudio o PipeWire. En Ubuntu/Debian: `sudo apt install pipewire-pulse` (o `gstreamer1.0-pulseaudio`).
- **Una canción concreta no suena y las demás sí:** puede haber quedado un archivo vacío en la caché. Bórralo con `find ~/.onx/music_cache -type f -size -4k -delete` y vuelve a intentarlo.
- **Pantalla en blanco o ventana que se congela** (algunas tarjetas gráficas o máquinas virtuales): abre ONX con `WEBKIT_DISABLE_COMPOSITING_MODE=1 onx`.
- **La actualización desde Ajustes no pide contraseña o falla** (instalación con `.deb`): instala PolicyKit con `sudo apt install polkitd pkexec` (o `policykit-1` en versiones antiguas).
- **No inicia sesión:** instala Chrome, Chromium, Edge, Brave o Firefox; ONX lo usa solo para capturar la sesión. Se puede forzar uno con `ONX_BROWSER=firefox`.
- **Ver qué falló:** el registro del motor está en `~/.onx/engine.log`; si abres un *issue*, adjunta las últimas líneas (sin cookies ni enlaces privados).

### Qué hay que saber

- **Inicio de sesión:** usa Chrome, Chromium, Edge o Brave si están instalados y, si no, **Firefox** (con un perfil propio de ONX; en Ubuntu, donde Firefox es un *snap*, el perfil queda en `~/snap/firefox/common`). Se puede forzar uno con `ONX_BROWSER=firefox`.
- **Actualizar:** *Ajustes → Herramientas y actualizaciones* baja solo el programa (unos 9 MB), comprueba su huella SHA-256 y se reinicia. Con el `.deb` pide la contraseña de administrador porque `/opt/onx` es del sistema.
- **Limitaciones actuales:** solo x86_64; no hay icono en la bandeja del sistema (al cerrar la ventana la app se cierra); no hay AppImage ni Flatpak. Se ha probado en una máquina virtual con Ubuntu: el resto de distribuciones solo se comprueba que compile y empaquete.

## 📱 Android

ONX funciona en **Android** con la misma base de código (**Tauri 2**) y el mismo motor de música, que corre dentro de la app con [Chaquopy](https://chaquo.com/chaquopy/) (Python 3.12).

### Instalar

1. Descarga `ONX-<versión>-android-arm64.apk` desde [*Releases*](https://github.com/BryanZzzz1/ONX/releases/latest).
2. Ábrelo en el celular y permite instalar desde esa fuente cuando Android lo pida.
3. Las versiones siguientes se instalan desde la propia app: *Ajustes → Buscar actualización de ONX* revisa las *Releases* (con respaldo por la página pública si la API de GitHub está limitada), descarga el APK nuevo y abre el instalador.

Requiere Android 11 o superior en un teléfono de 64 bits (`arm64-v8a`). El APK está firmado con una clave propia de ONX, así que las actualizaciones se instalan encima sin perder datos.

### Qué incluye

**Escuchar y mirar**
- **Interfaz móvil:** diseño *glassmorph* hecho para el celular, con barra inferior, mini reproductor, cámara/notch respetados y gesto «atrás» que no cierra la app.
- **Segundo plano:** la música y los videos siguen sonando con la pantalla apagada, con notificación y controles (anterior / pausa / siguiente).
- **Canciones y videos rápidos:** el audio y el video se resuelven con el **motor propio** de ONX (consulta directa a la API interna de YouTube, ~0,1–0,7 s en lugar de 10–30 s) y se guardan en caché. Si una canción devuelve la versión de video (duración distinta), se busca la versión de audio. El mini reproductor muestra la calidad real que suena. yt-dlp con **QuickJS** queda como respaldo, para descargas y para el inicio de Videos con cuenta.
- **Actualizaciones dentro de la app**: Android baja el APK nuevo; Windows baja solo `ONX.exe` (unos 8 MB), comprueba su huella SHA-256 y se reinicia solo, sin volver a instalar todo. La primera vez que llegues a esta versión en Windows hay que usar el instalador; desde ahí se actualiza desde *Ajustes → Actualizaciones*.
- **Diseños a elegir** (*Ajustes → Diseño de la app*): menú **Clásico**, **Unificado** (menú y mini reproductor en una sola pieza de cristal), **Plano** o **Cápsulas** (botones en píldoras bajo la cabecera); reproductor a pantalla completa **Clásico**, **Cristal**, **Carrusel**, **Estudio** o **Aura** o **Escena** (portada enorme con el color de la canción y controles de cristal); y fondo del reproductor *Colores de la portada* u *Oscuro original*, combinables entre sí.
- **Modo sin conexión automático:** la app detecta que no hay internet, se activa sola, muestra un icono de desconexión en el logo y reproduce solo lo descargado. No vuelve a pedir iniciar sesión por estar sin red.

**Tu música**
- **YouTube Music:** importa tus playlists, «Me gusta», artistas y álbumes; también playlists por link y cambio de cuenta o canal.
- **Spotify (solo datos públicos):** pega el enlace de una playlist o álbum para ver la lista original (portada, orden, artistas, duración) y escuchar cualquier tema. «Importar a ONX» busca cada uno en YouTube Music, comprueba que suene y guarda la playlist con la marca «De Spotify» (se puede sincronizar). No usa cuenta ni audio de Spotify, y este método entrega hasta ~100 canciones por lista.
- **Importar CSV:** para listas de cualquier tamaño (sin el límite de 100). Exporta tu playlist con [Exportify](https://exportify.app/) o Soundiiz, abre **Playlists → Importar CSV** y elige el archivo; ONX busca cada tema en YouTube Music. No usa ninguna API de Spotify. El botón **? Ayuda** dentro de la app explica los pasos.
- **Comprobar playlists:** prueba cada canción en el teléfono, cambia por otra versión las que no suenan y aparta las que no se encuentran en una lista para rebuscarlas.

**Descargas y espacio**
- **Descargas verificadas:** van de una en una; cada archivo se comprueba (tamaño, MP4 completo, duración) antes de marcarlo como descargado. La música descargada aparece en **Música** (no en Biblioteca) y las playlists completas llevan la insignia verde «Descargada».
- **Administrar música:** muestra el espacio usado, elimina canciones una a una, por selección o todas, y vacía la caché.

### Limitaciones conocidas

- Solo `arm64-v8a`; no hay versión para teléfonos de 32 bits ni para Android 10 o anterior.
- El APK no está en Google Play: Android pedirá permiso para instalar desde fuera de la tienda.
- Algunas canciones pueden fallar al reproducirse en el teléfono por cambios de YouTube; «Comprobar playlists» ayuda a encontrarlas y sustituirlas.
- Con la pantalla apagada, algunos fabricantes cierran apps en segundo plano: si pasa, desactiva el ahorro de batería para ONX.

### Compilar el APK

Necesitas Android SDK, NDK 27, JDK 17 y `cargo install tauri-cli`.

```
cd src-tauri
cargo tauri android build --apk --target aarch64
```

En este repo el APK se compila y firma en local con `build-android.ps1` y `firmar-apk.ps1` (la clave de firma no se publica). Los detalles del port están en [`ONX-ANDROID.md`](ONX-ANDROID.md).

## 🔗 Compartir entre dispositivos

- **Compartir:** en una canción (menú ⋮ o icono de compartir de la fila), en una playlist propia, en un álbum o playlist de YouTube Music, y en los resultados de una búsqueda hay un botón **Compartir con marcador**. Muestra una imagen con un marcador (se guarda en la galería en Android, o en la carpeta de descargas → `Marcadores` en Windows y Linux, o se manda con el menú de compartir) y el **código** de 11 caracteres.
- **Recibir en el móvil:** la app **OID** (otro proyecto) lee el marcador con la cámara y abre ONX (`onx://cancion/…` o `onx://c/…`). Una canción suena al instante; una playlist o álbum pregunta si **guardarlo en tus playlists** o **reproducirlo**.
- **Recibir en Windows y Linux:** entrada **Recibir** en el menú lateral (también en Biblioteca → Tus playlists) para escribir el código o pegar el enlace `oid-marker.vercel.app/c/…`; pegar (`Ctrl+V`) un enlace de ONX fuera de un campo de texto lo abre directo.
- **Ficha completa:** lo compartido solo lleva IDs y títulos; al recibirlo ONX completa cada canción (artista, álbum, carátula cuadrada, duración, letra) y busca la versión de álbum de los videoclips (solo si es la misma canción). Las playlists guardadas antes de la 3.1.102 sin artista se reparan al abrirlas.
- **Límites:** un álbum viaja como *playlist* (el servidor de OID no tiene el tipo «álbum»); los interludios que YouTube Music no devuelve como canción se quedan como videoclip; las canciones locales y los videos no se comparten; hasta 200 canciones; el enlace dura 30 días y hay un máximo de 30 enlaces nuevos por hora.

## 🔒 Privacidad

- No hay telemetría por defecto ni cuentas obligatorias: la configuración, la caché, las descargas y las cookies de YouTube quedan **en tu dispositivo**.
- En Windows el servidor interno solo escucha en `127.0.0.1` y exige un token.
- De Spotify solo se leen los datos públicos de la lista (título, artistas, duración); el audio siempre sale de YouTube Music.
- **Compartir con marcador** es lo único que sale de tu equipo por una acción tuya: al pulsarlo se envían el nombre de la lista, los IDs y los títulos (o el texto de la búsqueda) al servicio de enlaces de OID (`oid-marker.vercel.app`), que los guarda 30 días. No se envían cookies, cuenta ni archivos. Compartir una sola canción desde el marcador no usa el servidor (el ID va dentro de la imagen).
- La cuenta ONX (nube con Supabase) existe en el código pero está **apagada**; el inicio de sesión es con YouTube.
- **Informes de errores (opcional):** ONX pregunta una vez si quieres enviar errores técnicos de forma anónima; viene **apagado** y se cambia en *Ajustes*. Antes de enviar se quitan direcciones, correos, cookies, rutas y títulos (ver [`docs/ERRORES-SUPABASE.md`](docs/ERRORES-SUPABASE.md)).

Más detalle en [`PRIVACIDAD.md`](PRIVACIDAD.md).

## 🧰 Tecnología

| Pieza | Para qué |
|---|---|
| ![Rust](https://img.shields.io/badge/-Rust-dea584?logo=rust&logoColor=black) | Núcleo, ventana, servidor local y gestión de descargas. |
| ![Tauri](https://img.shields.io/badge/-Tauri%202-24c8db?logo=tauri&logoColor=white) | Ventana (WebView2 en Windows, WebKitGTK en Linux, WebView en Android) con la interfaz HTML incrustada. |
| ![yt-dlp](https://img.shields.io/badge/-yt--dlp-ff0000?logo=youtube&logoColor=white) | Análisis, descarga y *streaming* de video y audio. |
| ![Python](https://img.shields.io/badge/-ytmusicapi-3776ab?logo=python&logoColor=white) | Motor de música: YouTube Music, letras, proxy de video y SponsorBlock. |
| ![FFmpeg](https://img.shields.io/badge/-FFmpeg-007808?logo=ffmpeg&logoColor=white) | Unir, convertir e incrustar carátulas y metadatos. |
| ![Deno](https://img.shields.io/badge/-Deno-000000?logo=deno&logoColor=white) | Entorno JS que yt-dlp usa para resolver los enlaces de YouTube. |

## 🧭 Roadmap

Estado actual: **v3.1.105** (Windows, Linux y Android). El detalle y las prioridades están en [`ROADMAP.md`](ROADMAP.md).

**✅ Hecho**
- [x] Descargador con cola, playlists y máxima calidad
- [x] Reproductor de música con letras sincronizadas, radio y recomendaciones
- [x] Reproductor de videos con SponsorBlock y mini reproductor flotante
- [x] Instalador con todas las herramientas incluidas
- [x] Compilación automática en GitHub Actions
- [x] Migración a **Tauri 2**
- [x] **Android**: APK con música y video en segundo plano y actualizador integrado
- [x] **Linux** (x86_64): `.deb` y `.tar.gz` con todo incluido, compilados en GitHub Actions, con actualizador integrado e inicio de sesión con Firefox (v3.1.87 a v3.1.105)
- [x] Informes de errores opcionales y anónimos (v3.1.89)
- [x] **Compartir con marcador OID**: canciones, playlists y búsquedas se convierten en una imagen con un marcador que lee la app OID (Android); el diálogo muestra también un **código** de 11 caracteres. En Windows y Linux, **Recibir por código** abre lo que se genera desde el móvil (canción, playlist o búsqueda) para mover música entre dispositivos; hay una entrada «Recibir» en el menú lateral, otro botón en Biblioteca → Tus playlists, y se puede pegar (Ctrl+V) un enlace de ONX en cualquier parte (v3.1.99 a v3.1.105)
- [x] Importar playlists, «Me gusta», artistas y álbumes de YouTube Music (v3.1.35 a v3.1.105)
- [x] Modo sin conexión, calidad WiFi/datos y canciones descargadas reconocidas en el móvil
- [x] Motor propio para resolver audio y video (v3.1.43 a v3.1.105), descargas verificadas, modo sin conexión automático y sección «Administrar música»

**🔧 v3.2 · Estabilizar**
- [ ] Firma de código del instalador (evitar el aviso de SmartScreen)
- [ ] Actualizador integrado de ONX y de yt-dlp
- [ ] Mejor manejo de errores de YouTube y botón «Copiar diagnóstico»

**🎯 v3.3 · Comodidad**
- [ ] Cola de descargas con pausa y reintentos
- [ ] Importar/exportar playlists y biblioteca
- [ ] Ecualizador, normalización de volumen y temporizador de apagado

**🚀 v4.0 · Multiplataforma**
- [ ] Linux: AppImage/Flatpak, ARM64, bandeja del sistema y pruebas en más distribuciones · macOS (Apple Silicon) e iOS
- [ ] Android: modo imagen en imagen, descargas en segundo plano y compilación del APK en GitHub Actions (hoy se compila y firma en local con `build-android.ps1` y `firmar-apk.ps1`)

**🏁 v5.0 · Estable**
- [ ] Ejecutables firmados, pruebas en todas las plataformas y guía de contribución

## 🔧 Compilar desde el código fuente

### Solo el ejecutable

En Windows ejecuta `build.bat` (instala Rust si falta) y obtendrás `ONX.exe`. El proyecto es una app de **Tauri 2** (`src-tauri/`); si la ruta de la carpeta tiene espacios, `build.bat` compila en `%LOCALAPPDATA%\onx-target`.
GitHub Actions también lo compila en cada *push*: pestaña **Actions** → artefacto `ONX-windows`.

### Linux

Se compila en GitHub Actions (`.github/workflows/linux.yml`, Ubuntu 22.04) y se empaqueta con `empaquetar-linux.sh <versión>`: genera el `.deb`, el `.tar.gz`, el archivo de actualización `linux-app` y su huella. Necesita `libwebkit2gtk-4.1-dev`, `libgtk-3-dev` y `libsoup-3.0-dev`; el flujo también prueba que el motor de música incluido arranca.

### Instalador completo

1. Copia a `dist\onx_stage\`:
   - `ONX.exe` (y `WebView2Loader.dll` si tu compilación lo pide)
   - `bin\yt-dlp\`: build *onedir* de yt-dlp para Windows (`yt-dlp_win.zip`)
   - `bin\ffmpeg\`: FFmpeg *gpl-shared* (ffmpeg.exe, ffprobe.exe y sus DLL)
   - `bin\deno\deno.exe`
   - `bin\python\`: Python 3.12 embebido (python-build-standalone)
   - `bin\music\`: `pip install --target bin\music ytmusicapi "yt-dlp[default]"`
   - `licencias\`: licencias de los componentes anteriores
2. `makensis installer\onx.nsi` → `dist\ONX-Setup.exe`

### Estructura

```
src-tauri/src/lib.rs       Tauri 2: ventana sin marco (WebView2), comando `ipc`, modos, mini reproductor
src-tauri/src/server.rs    servidor local 127.0.0.1 con token: API, biblioteca, streaming con Range
src-tauri/src/ytdlp.rs     análisis, cola de descargas y progreso (yt-dlp)
src-tauri/src/music.rs     lanza y habla con el motor de música
src-tauri/src/music.py     motor: ytmusicapi, motor propio de YouTube, yt-dlp, letras, proxy de video, SponsorBlock
src-tauri/src/login.rs     inicio de sesión en un navegador aparte y captura de cookies
src-tauri/src/tray.rs      bandeja del sistema (Win32)
empaquetar-linux.sh        empaqueta Linux: .deb, .tar.gz e instalador
src-tauri/src/taskbar.rs   botones en la vista previa de la barra de tareas (Win32)
src-tauri/src/util.rs      configuración, herramientas incluidas, actualizador de yt-dlp
src-tauri/gen/android/     proyecto Android: MainActivity, servicio de reproducción, notificación
ui/                        interfaz (index.html, mini.html, hls.min.js); se incrusta en la app
installer/onx.nsi          instalador NSIS (Windows)
build-android.ps1          compila el APK en local
firmar-apk.ps1             firma el APK (la clave no está en el repo)
docs/img/                  capturas del README
web/                       página web del proyecto (estática, lista para Vercel)
```

## ⚖️ Licencia y créditos

El código de ONX es **MIT** ([`LICENSE`](LICENSE)). El instalador incluye programas de terceros, cada uno con su
propia licencia:

| Componente | Licencia |
|---|---|
| yt-dlp | Unlicense |
| FFmpeg (build *gpl-shared*, programa independiente) | GPL |
| Deno | MIT |
| Python | PSF |
| ytmusicapi | MIT |
| hls.js | Apache-2.0 |
| tao / wry | MIT / Apache-2.0 |

Gracias a los proyectos en los que se apoya: [yt-dlp](https://github.com/yt-dlp/yt-dlp),
[ytmusicapi](https://github.com/sigma67/ytmusicapi), [FFmpeg](https://ffmpeg.org), [Deno](https://deno.com),
[LRCLIB](https://lrclib.net), [SponsorBlock](https://sponsor.ajay.app), [hls.js](https://github.com/video-dev/hls.js)
y [wry](https://github.com/tauri-apps/wry).

## 🧪 Estado y contacto

Versión **3.1.105** (Windows, Linux y Android). Si encuentras un problema, abre un [*issue*](https://github.com/BryanZzzz1/ONX/issues) e indica:

- **Windows:** tu versión de Windows y, si puedes, el contenido de `%USERPROFILE%\.onx\engine.log`.
- **Linux:** tu distribución, cómo la instalaste (`.deb` o `.tar.gz`) y las últimas líneas de `~/.onx/engine.log`.
- **Android:** modelo del teléfono, versión de Android y qué canción, video o playlist falló.
