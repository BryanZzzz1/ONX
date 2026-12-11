# 🧭 Roadmap de ONX

Estado actual: **v3.1.44** (Windows 10/11 64 bits y Android 11+). Este documento lista lo que viene y en qué orden.
Es un plan vivo: las prioridades pueden cambiar y nada de lo que no está marcado como hecho está garantizado.

## ✅ Hecho (v3.x)

- [x] Descargador de video (hasta 4K/8K) y audio MP3 con carátula y metadatos; playlists completas
- [x] Reproductor de música con YouTube Music: artistas, álbumes, playlists, «Me gusta», radio y recomendaciones
- [x] Letras sincronizadas palabra por palabra, a pantalla completa y también en canciones descargadas
- [x] Reproductor de videos con recomendaciones, SponsorBlock, modo cine/ambiente y calidad instantánea
- [x] Mini reproductor flotante, bandeja del sistema, teclas multimedia y botones en la barra de tareas
- [x] Biblioteca agrupada por fecha, artista, playlist o A–Z; una barra de búsqueda por pestaña
- [x] Instalador con todas las herramientas incluidas (yt-dlp, FFmpeg, Deno, Python + ytmusicapi)
- [x] Compilación automática en GitHub Actions (Windows)
- [x] Migración a Tauri 2 y **Android** (APK por GitHub Releases; música y video en segundo plano, actualizador integrado, QuickJS)
- [x] Importar de YouTube Music: playlists, «Me gusta», artistas y álbumes; playlists por link
- [x] Modo sin conexión, calidad WiFi/datos, canciones descargadas reconocidas y selección múltiple para eliminar
- [x] Avisos de actualización automáticos (al abrir, al volver y al recuperar red)
- [x] Cuentas ONX con Supabase (sincronización) implementadas, pero **apagadas** desde v3.1.35 (`ACCOUNTS_ON = false`)

## 🔧 v3.2 · Estabilizar

- [ ] Firma de código del instalador y del `.exe` (evitar el aviso de SmartScreen)
- [ ] Actualizador integrado: avisos de ONX ya hechos; falta actualizar yt-dlp sin reinstalar
- [ ] Pruebas en Windows 10 limpio y en equipos sin WebView2
- [ ] Mejor manejo de errores de YouTube (cambios del sitio, límites, videos con restricción de edad)
- [ ] Registro de errores más claro y botón «Copiar diagnóstico» para reportar problemas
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

- [x] Port de la interfaz y del servidor local a Tauri 2 (manteniendo el diseño y el modo simple/avanzado)
- [x] **Windows** (sigue siendo la plataforma principal)
- [ ] **Linux** (AppImage / .deb)
- [ ] **macOS** (Apple Silicon)
- [x] **Android** (APK distribuido por GitHub, no por Google Play; pendiente: PiP, descargas en primer plano y CI del APK)
- [ ] **iOS** (por definir según las restricciones de Apple)
- [ ] Sincronizar biblioteca y «Me gusta» entre dispositivos (opcional y sin servidores propios)

## 🏁 v5.0 · Estable

- [ ] Ejecutables firmados en todas las plataformas
- [ ] Pruebas superadas en Windows, Linux y macOS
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
