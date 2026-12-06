# Tarea: llevar ONX a Android (APK por GitHub)

Eres un agente de código trabajando en el repositorio de **ONX**. Tu tarea es portar ONX a **Android** sin romper
la versión de Windows, dejando una sola base de código lista para, más adelante, Linux, macOS (Apple Silicon) e iOS.
Habla con el usuario en **español**, en palabras simples.

> **Distribución:** proyecto personal. El APK se publica en **GitHub Releases** (no Google Play).
> Mantén la licencia del repo y los avisos de licencias de terceros.

---

## 0. Antes de tocar nada

1. Lee el repo completo, en especial: `src/main.rs`, `src/server.rs`, `src/music.rs`, `src/music.py`,
   `src/ytdlp.rs`, `src/login.rs`, `src/util.rs`, `ui/index.html`.
2. Crea la rama `android` y trabaja ahí. **Un commit por paso terminado**, con mensajes claros en español.
3. Al terminar cada **etapa**, para y avisa al usuario qué probar (en Windows o en el celular) antes de seguir.
4. No cambies funciones de la app ni el diseño salvo lo que pide este documento. Si algo no está claro, pregunta.

### Cómo funciona ONX hoy (resumen)

| Pieza | Hoy (Windows) |
|---|---|
| Ventana | tao + wry (WebView2), sin marco, barra de título propia; IPC por `window.ipc.postMessage("…")` y `evaluate_script` |
| Interfaz | `ui/index.html` (un solo archivo) servido por un servidor HTTP local (`tiny_http`, `127.0.0.1`, con token y chequeo de `Host`) |
| API | `src/server.rs`: `/api/*` (estado, descargas, biblioteca, config, colecciones, música), `/media` con Range |
| Motor | `src/music.py` corre como **proceso aparte** (Python embebido) y habla por **líneas JSON** por stdin/stdout (`src/music.rs`). Hace ytmusicapi, yt-dlp en proceso, letras (YT Music/LRCLIB), SponsorBlock y un **proxy HTTP local** para streams de video |
| Descargas | `src/ytdlp.rs` lanza el **ejecutable yt-dlp** y lee su progreso |
| Herramientas | `bin/` junto al exe: yt-dlp (onedir), FFmpeg, Deno, Python, `bin/music` (paquetes) |
| Login | `src/login.rs`: abre Chrome/Edge con perfil aparte y captura cookies (CDP) → archivo Netscape |
| Solo Windows | bandeja (`tray.rs`), botones de barra de tareas (`taskbar.rs`), mini reproductor (ventana aparte), teclas multimedia |

---

## Etapa 1 — Pasar ONX a Tauri 2 (sin cambios visibles en Windows)

**Objetivo:** misma app en Windows, pero sobre **Tauri 2**, que es lo que permite compilar para Android/iOS.

1. Estructura estándar de Tauri 2: Rust en `src-tauri/` (mueve `src/*`, `build.rs`, `Cargo.toml`, `assets/`),
   la interfaz sigue en `ui/`. Actualiza `installer/`, `build.bat`, `README.md` y el workflow a las nuevas rutas.
2. `src-tauri/src/main.rs` + `lib.rs` con `tauri::Builder` (Tauri móvil necesita `#[cfg_attr(mobile, tauri::mobile_entry_point)] pub fn run()` en `lib.rs`).
3. **Conserva el servidor local** (`server.rs`) y abre la ventana apuntando a él
   (`WebviewUrl::External("http://127.0.0.1:PUERTO/?t=TOKEN")`). Así casi todo el código actual sigue igual.
   - Habilita IPC de Tauri para esa URL en `capabilities` (`remote.urls: ["http://127.0.0.1:*"]`).
   - `tauri.conf.json`: `app.withGlobalTauri = true`; `frontendDist` puede apuntar a `../ui`.
4. **IPC:** en `ui/index.html` cambia **solo** la función `ipc(msg)` para que, si existe `window.__TAURI__`, haga
   `window.__TAURI__.core.invoke("ipc", { msg })`; si no, siga usando `window.ipc.postMessage`. En Rust, un
   `#[tauri::command] fn ipc(msg: String, …)` que traduzca los mismos mensajes que hoy (`drag`, `min`, `max`,
   `close`, `mode:*`, `np:*`, `fs:1`/`fs:0`, `mini:*`, …). Lo que hoy es `evaluate_script` pasa a `webview.eval(...)`.
5. Ventana sin marco: `decorations(false)`; `drag` → `window.start_dragging()`; tamaños de modo simple/avanzado
   como hoy (simple 880×640 fijo con min = max; avanzado 1240×800, mínimo 980×660).
6. WebView2: mantén los argumentos actuales (`--enable-features=HardwareMediaKeyHandling --autoplay-policy=no-user-gesture-required`)
   con `additional_browser_args`.
7. Bandeja y mini reproductor: puedes usar `tray-icon` de Tauri y una segunda `WebviewWindow` para `/mini`;
   los botones de la barra de tareas (`taskbar.rs`) se mantienen con Win32 usando el `HWND` de la ventana.
   Todo esto bajo `#[cfg(desktop)]` / `#[cfg(windows)]`.
8. El instalador sigue siendo NSIS con `bin/` (no uses el bundler de Tauri para Windows todavía, para no cambiar
   cómo se instala).

**Listo cuando:** en Windows funciona todo igual que la v3.1.6 (descargas, música, letras, videos, login,
bandeja, mini reproductor, pantalla completa). Pide al usuario que lo pruebe antes de la etapa 2.

---

## Etapa 2 — ONX en Android (funciona con la app abierta)

### 2.1 Proyecto Android

- `cargo tauri android init` → genera `src-tauri/gen/android` (**súbelo al repo**).
- `minSdk = 30` (Android 11+), `targetSdk` = el más reciente soportado por Tauri.
- ABIs: `arm64-v8a` (celulares) y `x86_64` (emulador). Nada de 32 bits.
- Permisos: `INTERNET`, `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_MEDIA_PLAYBACK`, `FOREGROUND_SERVICE_DATA_SYNC`,
  `POST_NOTIFICATIONS`, `WAKE_LOCK`.
- `network_security_config`: permitir tráfico **cleartext solo a `127.0.0.1`** (servidor local y proxy del motor).

### 2.2 Motor Python dentro de la app (Chaquopy)

En Android **no se pueden lanzar** Python, yt-dlp, Deno ni FFmpeg como hoy. El motor corre **dentro de la app**:

- Agrega el plugin Gradle **Chaquopy** al módulo `app` de `gen/android` (Python 3.12 o el más nuevo que soporte).
  Paquetes `pip`: `ytmusicapi`, `yt-dlp`, `yt-dlp-ejs`, `requests`, `certifi`, `mutagen`, `Pillow`
  (y `brotli` / `pycryptodomex` solo si Chaquopy tiene wheel; si no, omítelos).
- **No dupliques `music.py`:** una tarea de Gradle copia `src-tauri/src/music.py` a `app/src/main/python/` al compilar.
- Modo servidor del motor: agrega a `music.py` un modo `serve` (sin romper el modo stdin/stdout de escritorio) que
  levante un endpoint HTTP en `127.0.0.1` (puerto aleatorio + token) para `POST /cmd {"cmd","args"}` → misma
  respuesta JSON que hoy. Reutiliza el `ThreadingHTTPServer` que ya existe para el proxy.
- Un **plugin Tauri en Kotlin** (`ONXEngine`) arranca el motor en un hilo al abrir la app y devuelve puerto y token.
  En `music.rs`, con `#[cfg(target_os = "android")]`, en vez de lanzar un proceso se hace HTTP a ese endpoint
  (usa un cliente simple como `ureq`, o `std::net::TcpStream`). La API `/api/music*` no cambia para la interfaz.

### 2.3 JavaScript para YouTube: QuickJS en vez de Deno

- yt-dlp necesita un motor JS para los desafíos de YouTube y acepta **QuickJS / QuickJS-ng**. Compila `qjs` para
  `arm64-v8a` y `x86_64` con el NDK (en CI) y empaquétalo como `jniLibs/<abi>/libqjs.so` (los archivos de
  `nativeLibraryDir` se pueden ejecutar).
- Configura yt-dlp para usarlo (opción `js_runtimes` / `--js-runtimes quickjs:<ruta>`; **verifica el formato exacto
  en la documentación de yt-dlp**, sección EJS) apuntando a `applicationInfo.nativeLibraryDir + "/libqjs.so"`.
- Comprueba en el registro (`engine.log`) que los formatos de YouTube aparecen completos (si falta el motor JS,
  yt-dlp avisa que no pudo resolver el desafío «n»).

### 2.4 Descargas sin FFmpeg

`ytdlp.rs` hoy lanza el ejecutable; en Android las descargas las hace **el motor** (yt-dlp en Python):

- Comandos nuevos del motor: `dl_start {url, kind, quality, out_dir}`, `dl_status {id}`, `dl_cancel {id}`
  (progreso con `progress_hooks`, con los mismos campos que usa hoy la interfaz: porcentaje, velocidad, ETA, fase).
  En `ytdlp.rs`, con `#[cfg(target_os = "android")]`, la cola usa estos comandos en vez del ejecutable.
- **Video:** bajar imagen y audio por separado (mejor H.264+AAC; para >1080p, VP9+Opus) y **unirlos con
  `MediaExtractor` + `MediaMuxer`** de Android desde el plugin Kotlin (MP4 o WebM). Sin FFmpeg.
- **Música:** guardar en **M4A** (no MP3), con etiquetas (título, artista, álbum) y **carátula cuadrada** usando
  `mutagen` + `Pillow` (recorte al centro, igual que hoy en escritorio).
- Guardar en carpetas públicas para que se vean en la galería y en otras apps: **`Music/ONX/`** y **`Movies/ONX/`**
  (y subcarpeta por playlist como hoy). Con Android 11+ se puede escribir por ruta directa en esas carpetas;
  después llama a `MediaScannerConnection.scanFile`.
- La biblioteca (`/api/library`) lista esas dos carpetas.

### 2.5 Interfaz en el celular

- En `ui/index.html`, detecta móvil (`window.__TAURI__` + plataforma Android, o una clase `html.mobile` que ponga Rust).
- **Oculta en móvil:** botones de ventana, barra de título arrastrable, modo simple/avanzado (usa siempre el avanzado
  adaptado), bandeja, mini reproductor de ventana, «Abrir carpeta», selector de carpeta.
- **Navegación abajo** (Descargar · Música · Videos · Biblioteca · Ajustes) en vez de la barra lateral.
- Reproductor de música: barra compacta sobre la navegación; al tocarla, **pantalla completa** con carátula,
  controles y botón de letra. La vista de letra ya existente se usa a pantalla completa.
- Tamaños táctiles (mínimo 44 px), sin efectos *hover* necesarios para usar algo, gestos: deslizar la barra
  compacta para siguiente/anterior.
- Una sola barra de búsqueda arriba que cambia por pestaña (igual que en escritorio).
- Botón Atrás de Android: cierra la letra, la cola o el video antes de salir de la app.

**Listo cuando:** en un celular real se puede buscar música y videos, reproducir (con la app abierta), ver letras,
descargar video (MP4) y música (M4A con carátula), y ver todo en la Biblioteca. Pide al usuario que instale el APK
y pruebe antes de la etapa 3.

---

## Etapa 3 — Pulido Android

### 3.1 Música en segundo plano (obligatorio)

El audio de la WebView se corta al bloquear la pantalla. En Android la música la reproduce **Media3 (ExoPlayer)**:

- Plugin Kotlin `ONXPlayer` con un `MediaSessionService` + ExoPlayer: notificación con carátula y controles,
  pantalla de bloqueo, audífonos/Bluetooth, foco de audio (pausa con llamadas).
- Comandos desde JS: `setQueue(items, index)`, `play`, `pause`, `seek(sec)`, `next`, `prev`, `setShuffle`,
  `setRepeat`, `setVolume`. Eventos hacia JS: estado, posición (≈4 por segundo), pista actual, fin de cola.
- En `ui/index.html`, crea un **adaptador** con la misma forma que el `<audio>` que usa hoy `P.audio`
  (`play()`, `pause()`, `currentTime`, `duration`, `paused`, eventos `play/pause/timeupdate/ended/…`) que por
  dentro hable con `ONXPlayer`. Así la cola, la radio, las letras y todo lo demás **no cambian**.
- Fuentes: el archivo ya preparado en caché (`/api/music/prepare`) o el archivo descargado (ruta local).

### 3.2 Inicio de sesión de YouTube

- Plugin Kotlin abre una `Activity` con **WebView** en
  `https://accounts.google.com/ServiceLogin?service=youtube&continue=https://www.youtube.com/`.
- Cuando `CookieManager.getInstance().getCookie("https://www.youtube.com")` tenga **`SAPISID` o
  `__Secure-3PAPISID`**, guarda las cookies en formato **Netscape** en la misma ruta que usa escritorio
  (dominio `.youtube.com`, ruta `/`, segura, vencimiento lejano) y cierra la Activity.
- Si Google bloquea el login en WebView («navegador no seguro»), ofrece **importar un archivo de cookies**
  (selector de archivos) como alternativa.

### 3.3 Más

- Video en **imagen en imagen** (PiP de Android) al salir de la app viendo un video.
- Descargas que siguen con la pantalla apagada: servicio en primer plano con notificación de progreso
  («Descargando 3 de 10»).
- **Actualizar yt-dlp dentro de la app:** botón en Ajustes que baja el último `yt-dlp` (zip de PyPI/GitHub) a la
  carpeta de la app y lo pone primero en `sys.path` (YouTube cambia seguido; no hay que esperar otra versión de ONX).
- Pantalla de bienvenida móvil (iniciar sesión, permisos de notificaciones).

---

## Etapa 4 — APK automático en GitHub

Workflow `.github/workflows/android.yml` (en `ubuntu-latest`):

1. Java 17, Android SDK (ya viene en el runner), **NDK**, Rust con targets `aarch64-linux-android` y
   `x86_64-linux-android`, `tauri-cli` v2.
2. Compilar QuickJS para ambos ABI con el NDK.
3. `cargo tauri android build --apk` (arm64 para el release; x86_64 opcional para pruebas).
4. **Firma** con una clave del usuario guardada en *Secrets*: `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`,
   `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD`. Explícale al usuario cómo crearla una sola vez
   (`keytool -genkeypair -v -keystore onx.jks -keyalg RSA -keysize 2048 -validity 10000 -alias onx`) y cómo
   subirla en base64 a Secrets. **Nunca** subas el keystore al repo.
5. Subir el APK como artefacto en cada push, y **adjuntarlo al Release** cuando se publique un tag `v*`
   (`ONX-<versión>-android-arm64.apk`).

Mantén el workflow de Windows funcionando.

---

## Reglas

- **No romper Windows.** Todo lo de Android va bajo `#[cfg(target_os = "android")]` / `#[cfg(mobile)]` o en el
  plugin Kotlin. Lo de escritorio bajo `#[cfg(desktop)]`.
- **Las cookies del usuario nunca salen del dispositivo** y nunca se suben al repo ni a un servidor.
- No subas binarios grandes ni claves al repo (`.gitignore`: `*.apk`, `*.aab`, `*.jks`, `*.keystore`, `*.exe`).
- Mantén el registro `engine.log` (en Android, en la carpeta de datos de la app) y un botón para compartirlo
  desde Ayuda; es como se diagnostican problemas.
- Si una librería o versión mencionada aquí no existe o cambió, **verifica en su documentación oficial**, elige la
  alternativa más cercana y explícale al usuario el cambio.

## Cómo prueba el usuario

- **Windows (etapa 1):** el instalador o el `ONX.exe` del artefacto de Actions.
- **Android:** el APK del artefacto o del Release → copiarlo al celular → abrirlo → permitir «instalar apps
  desconocidas». Para probar más rápido puede activar **Depuración USB** y tú le das el comando
  `adb install -r ONX.apk`.
- Si algo falla, pídele **capturas** y el archivo `engine.log` (Ayuda → Registro de diagnóstico).

## Después de Android (no ahora)

Con Tauri 2 ya listo: **Linux** (AppImage/.deb; ONX ya funciona en Linux), **macOS Apple Silicon**
(mismo enfoque que Windows: Python, yt-dlp, FFmpeg y Deno incluidos en la app) e **iOS** (como Android:
motor dentro de la app y QuickJS; requiere Mac con Xcode; instalación por AltStore/SideStore o cuenta de
desarrollador de Apple).
