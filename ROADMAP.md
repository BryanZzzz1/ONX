# 🧭 Roadmap de ONX

Estado actual: **v3.1.105** en Windows 10/11 64 bits, Linux x86_64 y **Android 11+**. Este documento lista lo que viene y en qué orden.
Es un plan vivo: las prioridades pueden cambiar y nada de lo que no está marcado como hecho está garantizado.

## ✅ Hecho (v3.x)

- [x] Descargador de video (hasta 4K/8K) y audio MP3 con carátula y metadatos; playlists completas
- [x] Reproductor de música con YouTube Music: artistas, álbumes, playlists, «Me gusta», radio y recomendaciones
- [x] Letras sincronizadas palabra por palabra, a pantalla completa y también en canciones descargadas
- [x] Reproductor de videos con recomendaciones, SponsorBlock, modo ambiente y calidad instantánea
- [x] Mini reproductor flotante, bandeja del sistema, teclas multimedia y botones en la barra de tareas
- [x] Biblioteca agrupada por fecha, artista, playlist o A–Z; una barra de búsqueda por pestaña
- [x] Instalador con todas las herramientas incluidas (yt-dlp, FFmpeg, Deno, Python + ytmusicapi)
- [x] Compilación automática en GitHub Actions (Windows)
- [x] Migración a Tauri 2 y **Android** (APK por GitHub Releases; música y video en segundo plano, actualizador integrado, QuickJS)
- [x] Importar de YouTube Music: playlists, «Me gusta», artistas y álbumes; playlists por link
- [x] Modo sin conexión **automático**, calidad WiFi/datos, canciones descargadas reconocidas, selección múltiple y sección «Administrar música»
- [x] **Motor propio de reproducción** (v3.1.43–3.1.105): audio y video con consulta directa a YouTube (~0,1–0,7 s en vez de 10–30 s), descarga por tramos, calidad real visible, búsqueda y «Mix» de videos sin yt-dlp; yt-dlp queda de respaldo
- [x] Descargas verificadas al terminar (tamaño, MP4 completo, duración) y corrección de canciones que traían la versión de video
- [x] Avisos de actualización automáticos (al abrir, al volver y al recuperar red)
- [x] **Linux** (v3.1.87–3.1.105): `.deb` (Ubuntu/Debian) y `.tar.gz` con instalador (Arch/Omarchy/Fedora), compilados en GitHub Actions con prueba del motor; inicio de sesión con Firefox y Chromium/Chrome/Edge/Brave; actualización desde la app; el `.deb` instala WebKitGTK y GStreamer
- [x] Archivos de caché de música vacíos o cortados se descartan y se vuelven a bajar (v3.1.89)
- [x] **Informes de errores** opcionales y anónimos a Supabase (apagados por defecto, botón «Reportar», datos limpiados antes de enviar y reporte general en SQL; v3.1.89)
- [x] **Compartir con marcador OID** (v3.1.96–3.1.105): canciones, playlists propias, álbumes, playlists de YouTube Music y búsquedas se convierten en una imagen con un marcador «Surco» y un código de 11 caracteres; la app OID lo lee y abre ONX con `onx://cancion/<id>` o `onx://c/<código>` (el servidor de enlaces es el de OID y guarda 30 días). Guardar la imagen en la galería (Android) o en `Marcadores` (Windows/Linux) y compartirla con el menú de Android
- [x] **Recibir por código** (v3.1.99–3.1.101, Windows y Linux): entrada «Recibir» en el menú lateral, botón en Biblioteca y pegado de enlaces con `Ctrl+V`; acepta el código, `oid-marker.vercel.app/c/…` o `onx://…`
- [x] **Fichas completas al recibir** (v3.1.102–3.1.105): las playlists y álbumes recibidos se completan con artista, álbum, carátula cuadrada y duración; una canción compartida con ID de videoclip se abre con su versión de álbum (carátula y letra) solo si es la misma; se prefiere el mismo álbum que se compartió; las playlists guardadas antes sin artista se reparan al abrirlas
- [x] Plegar y desplegar el menú ya no parpadea al hacer clic varias veces: el cambio es inmediato, sin animar el ancho del contenido (v3.1.95, Windows y Linux)
- [x] Las descargas aparecen al instante (la lista se refresca al iniciarlas y el botón de descargas sale mientras se prepara una canción) y el botón abre un panel con la cola, el progreso y los controles de cada una (v3.1.94, Windows y Linux)
- [x] Menú reordenado (Videos, Música, Biblioteca), sin la opción «Descargar»: un botón de descargas aparece abajo, sobre el de plegar, solo mientras se baja algo; textos de Ajustes más cortos (v3.1.93)
- [x] **Auditoría de seguridad** (v3.1.92, revisión por partes del servidor local, inicio de sesión y cookies, motor, interfaz y Android; la hizo un revisor automático con una segunda lectura y todo se comprobó en el código): el regreso de Google ya no acepta sesiones que la app no pidió (Windows, Linux y Android), la carpeta de descargas solo cambia con el selector nativo, el actualizador de Linux verifica la huella al instalar, las cookies quedan con permisos privados en Linux, el proxy de video solo acepta direcciones de YouTube/Google, las direcciones dentro de estilos y colores personalizados se sanean, y en Android el puente nativo valida las direcciones, el APK solo se baja de los releases de ONX y el respaldo excluye la sesión del WebView
- [x] Se quitaron el **modo simple** (Windows y Linux) y el **modo cine** de Videos: la app usa siempre la interfaz completa; «Viendo» se unificó con «Videos» y el botón de plegar pasó arriba del menú; Descargar en un video abre un menú sin pausarlo (v3.1.91, Windows y Linux)
- [x] Cuentas ONX con Supabase (sincronización) implementadas, pero **apagadas** desde v3.1.35 (`ACCOUNTS_ON = false`)

## 🔧 v3.2 · Estabilizar

- [ ] **Pendientes tras el uso real (v3.1.95):** corregir los errores que salgan con la app en uso; probar en el teléfono lo que solo se verificó en la PC (reproducción HLS de respaldo, insignias y diálogos, lag con video)
- [x] «Recomendados para ti» del inicio de Videos ahora usa el motor propio con tu sesión (sin lanzar yt-dlp, que queda solo de respaldo)
- [ ] Medir el lag con video en el teléfono; si persiste, reemplazar más usos de yt-dlp
- [ ] Confirmar la causa por la que a veces no aparecía el aviso de actualización (hay respaldo desde la 3.1.89)
- [ ] Fase 1 del plan InnerTube: búsqueda y páginas de YouTube Music propias en lugar de `ytmusicapi`, y capa de proveedores (ver `docs/INNERTUBE-ESTUDIO.md`)

- [ ] **Compartir, lo que falta:** tipo «álbum» en el servidor de OID (hoy viaja como playlist); registrar `onx://` en Windows (instalador) y Linux (`.desktop`) con `tauri-plugin-deep-link` (hoy solo Android abre el enlace y el escritorio usa «Recibir»); ficha de los interludios que YouTube Music no devuelve como canción; compartir artistas
- [ ] **Seguridad (lo que queda tras la auditoría):** firmar los binarios de actualización con una clave propia embebida en la app (hoy la integridad es un SHA-256 del mismo release); una Content-Security-Policy completa para la interfaz (hoy solo `object-src` y `base-uri`; hay que probarla con la app en uso); limpiar más los informes de errores (títulos sin comillas); límites en cachés, hilos y descargas simultáneas del motor; Content-Security-Policy y capacidad de Tauri acotada a un solo puerto en Android; pendiente auditar la cadena de publicación (CI e instaladores)
- [ ] **ONX Plugins (actualizar el motor sin sacar una versión nueva):** el motor `music.py` (reproducción, búsqueda, cookies) se descargaría como paquete firmado en `~/.onx/plugins` y la app lo cargaría en lugar del incluido, para arreglar fallos por cambios de YouTube sin reinstalar. Reglas: firma Ed25519 con clave pública dentro de la app y clave privada guardada fuera de GitHub; cada plugin declara con qué versiones de la app funciona; prueba rápida del motor antes de activarlo; vuelta automática al motor incluido si falla. Empezar por Windows y Linux; en Android cargar código descargado choca con la política de Google Play y puede inquietar a Play Protect, así que va después. No cubre cambios de Rust, permisos, instalador ni inicio de sesión con navegador, que siguen pidiendo versión completa. Resolvería de paso la firma de actualizaciones pendiente de la auditoría
- [ ] Firma de código del instalador y del `.exe` (evitar el aviso de SmartScreen)
  - Opciones: SignPath Foundation (gratis para código abierto, la firma se hace desde GitHub Actions) o un certificado de Certum para código abierto (de pago). Firmar no quita al instante el aviso de SmartScreen: la reputación se construye con las descargas.
- [ ] **Android: evitar la advertencia de Play Protect** al instalar fuera de Google Play: registrarse como desarrollador verificado en la Android Developer Console (paquete `com.onx.app` y la clave de firma actual), no cambiar nunca la clave de firma y pulsar «Analizar app» en el primer aviso. Pendiente confirmar con una captura cuál es el aviso exacto
- [ ] Publicar en `winget` (`winget install ONX`), que no pasa por revisión de contenido
- [ ] Evaluar repositorios de apps libres para Android (IzzyOnDroid / F-Droid); Google Play y Microsoft Store quedan descartadas por ahora
- [ ] Actualizador integrado: avisos de ONX ya hechos; falta actualizar yt-dlp sin reinstalar
- [ ] Pruebas en Windows 10 limpio y en equipos sin WebView2
- [ ] Mejor manejo de errores de YouTube (cambios del sitio, límites, videos con restricción de edad)
- [ ] Registro de errores más claro y botón «Copiar diagnóstico» (los informes automáticos ya están; falta una página para ver el reporte general)
- [ ] **Linux:** probar en más distribuciones reales (Fedora, Arch, Omarchy), bandeja del sistema, redimensionar la ventana sin marco y comprobar el cierre con varios navegadores
- [ ] Pruebas automáticas en CI además de la compilación

## 🎯 v3.3 · Comodidad

- [ ] Cola de descargas con pausa, reanudación y reintentos
- [ ] Descargas programadas y límite de velocidad
- [ ] Importar y exportar playlists y la biblioteca
- [ ] Ecualizador y normalización de volumen en el reproductor de música
- [ ] Temporizador de apagado y modo «dormir»
- [ ] Más idiomas de la interfaz
- [ ] Atajos de teclado configurables

## 🚀 v4.0 · Multiplataforma con Tauri 2

Migrar a **Tauri 2** para tener una misma base de código en todas las plataformas.

- [x] Port de la interfaz y del servidor local a Tauri 2 (manteniendo el diseño)
- [x] **Windows** (sigue siendo la plataforma principal)
- [x] **Linux** x86_64 (`.deb` y `.tar.gz`); pendiente: AppImage/Flatpak, ARM64 y más pruebas
- [ ] **macOS** (Apple Silicon)
  - Plan: 1) compilar en GitHub Actions (macOS Apple Silicon) con `.app` en `.dmg`/`.zip` y la misma prueba de arranque del motor que Linux; 2) incluir Python, FFmpeg, Deno y yt-dlp para Mac; 3) adaptar la barra de título (botones de ventana de Mac); 4) probar en un Mac real (no se puede emular macOS en Windows: la licencia de Apple solo lo permite en equipos Apple); 5) firma y notarización con cuenta de Apple Developer (99 USD al año), sin ella Mac muestra «está dañada» y hay que abrirla con clic derecho → Abrir
- [x] **Android** (APK distribuido por GitHub, no por Google Play; pendiente: PiP, descargas en primer plano y CI del APK)
- [ ] **iOS** (por definir según las restricciones de Apple)
- [ ] Sincronizar biblioteca y «Me gusta» entre dispositivos (opcional y sin servidores propios)

## 🏁 v5.0 · Estable

- [ ] Ejecutables firmados en todas las plataformas
- [ ] Pruebas superadas en Windows, Linux y macOS (hoy Linux solo se ha probado en una máquina virtual con Ubuntu)
- [ ] Guía de contribución y plantillas de *issues*
- [ ] Documentación de usuario

## 💡 Ideas sin fecha

- [ ] Descarga de subtítulos y selección de pista de audio
- [ ] Recorte rápido de clips antes de descargar
- [ ] Soporte de más sitios además de YouTube
- [ ] Modo portable (sin instalador)
- [ ] Temas compartibles entre usuarios

---

¿Tienes una idea o encontraste un problema? Abre un *issue* en el repositorio.
