# Estudio de InnerTubeX y plan para el motor propio de ONX

Para: Bryan (decisión de arquitectura) y quien implemente el motor. Fecha: 11-dic-2026.

Fuente estudiada: `github.com/metrolistGroup/innertubex` (commit `96a4731`, 9-dic-2026), unas 19.600 líneas de Kotlin en `commonMain`. Lo que sigue sale de leer ese código y el `music.py` de ONX. **No ejecuté InnerTubeX ni probé nada contra YouTube**; las versiones de cliente y el comportamiento de cada cliente salen de sus comentarios y pueden estar vencidos.

## 0. Aviso de licencia (leer antes de escribir código)

InnerTubeX es **GPL-3.0**. ONX es **MIT**. Si copiamos o traducimos su código (aunque sea Kotlin → Python), ONX pasaría a ser obra derivada y tendría que ser GPL. Por eso el plan es **hacer nuestra versión desde lo aprendido**: usamos las ideas y los hechos del protocolo (endpoints, nombres de campos, flujo), y escribimos el código nosotros. Tampoco copiar tablas largas de constantes tal cual (versiones, user agents, params de filtros): se obtienen/validan por nuestra cuenta en las pruebas.

## 1. Qué es InnerTube y qué hace InnerTubeX

**InnerTube** es la API interna de YouTube (`/youtubei/v1/...`) que usan las apps y la web oficiales. No es pública ni estable. InnerTubeX es un cliente Kotlin de esa API, con tres capas:

| Capa | Qué hace | Archivos clave |
|---|---|---|
| 1. Transporte y sesión | Arma cada petición como la haría un cliente oficial: contexto, cabeceras, visitorData, cookies, SAPISIDHASH | `InnerTube.kt`, `models/Context.kt`, `models/YouTubeClient.kt` |
| 2. Páginas de música | `browse`, `search`, `next` → modelos limpios (canciones, álbumes, artistas, playlists, home, letras) | `pages/PageParser.kt`, `pages/InnerTubePages.kt` |
| 3. Extracción de audio | Elige un «cliente» de reproducción, pide `/player`, descifra URLs, escoge el mejor formato | `extraction/*`, `cipher/*`, `sabr/*` |

## 2. Cómo trae la música (el flujo real)

### 2.1 Cada petición es «un cliente falso»
Todo POST a `https://music.youtube.com/youtubei/v1/<endpoint>` (o `www`/`m`/`studio` según el cliente) lleva:

```
body: { context: { client: { clientName, clientVersion, hl, gl, visitorData, ... },
                   user: { onBehalfOfUser? } , request: { useSsl: true } },
        ...campos del endpoint }
headers: X-YouTube-Client-Name (id numérico), X-YouTube-Client-Version, Origin, Referer,
         X-Goog-Visitor-Id, Accept-Language, User-Agent propio del cliente,
         (con sesión) Cookie + Authorization: SAPISIDHASH <ts>_<sha1("ts SAPISID origin")> + X-Goog-AuthUser
```

Ideas que vale la pena copiar (como idea):
- Un **catálogo de perfiles de cliente** (`WEB_REMIX`, `TVHTML5`, `ANDROID_VR`, `VISIONOS`, `WEB_CREATOR`…) como datos, no como código. Cada perfil declara: nombre, versión, id, user agent, si acepta login, si necesita `signatureTimestamp`, si necesita PO token.
- **`gl`/`hl` en blanco se manda como `null`**: YouTube responde 400 con cadena vacía.
- Cabecera `X-Goog-FieldMask` en `/player` para pedir solo los campos que se usan (respuestas mucho más chicas y rápidas).
- Respuestas con **tope de tamaño** (4 MB) y reintentos acotados con `Retry-After` máximo 5 s.

### 2.2 visitorData (la «identidad anónima»)
Sin `visitorData` muchos clientes responden «no reproducible». Se obtiene así, en este orden:
1. `GET https://www.youtube.com/sw.js_data` (4 s de plazo): se quita la primera línea y se lee el JSON en la posición `[0][2][0][0][13]`.
2. Si falla, `GET https://music.youtube.com` y se busca `visitorData` con una expresión regular en el HTML.

Detalles de robustez: una sola petición «en vuelo» a la vez (las demás esperan el mismo resultado), y **enfriamiento tras un fallo** para no repetirlo por cada canción.

### 2.3 Búsqueda, inicio, álbum, artista, playlist, cola
Son `browse` / `search` / `next` con `WEB_REMIX`:
- `search` con `params` fijos por filtro (canciones, videos, álbumes, artistas, playlists, podcasts…) y `continuation` para más resultados.
- `browse` con `browseId`: `FEmusic_home`, `FEmusic_charts`, `FEmusic_moods_and_genres`, `MPREb…` (álbum), `UC…` (artista), `VL<id>` (playlist), `FEmusic_library_*` / `FEmusic_liked_*` (requieren login).
- `next` con `videoId`/`playlistId` devuelve la **cola/radio** y el `browseId` de la letra.
- Letras: `browse` con el id de letra, o `get_transcript` (sincronizadas, con tiempos).

**El parser es lo más reutilizable en concepto:** no recorre rutas fijas del JSON, **busca los «renderers» por nombre en cualquier parte** (`musicResponsiveListItemRenderer`, `musicShelfRenderer`, `sectionListRenderer`, `chipCloudChipRenderer`…). Así, si YouTube mueve un estante de una pestaña a otra, no se rompe. Las continuaciones guardan el token **junto con el visitorData de esa respuesta**.

### 2.4 Cómo saca el audio (`/player`)
1. Pide `/player` con un **cliente elegido** (ver 2.5), `videoId`, `playbackContext.signatureTimestamp` (si el cliente lo pide), `poToken` (si hace falta) y los flags `contentCheckOk/racyCheckOk`.
2. La respuesta trae `playabilityStatus` y `streamingData` con `adaptiveFormats` (cada formato: `itag`, `mimeType`, `bitrate`, `contentLength`, `audioQuality`, `loudnessDb`, `xtags`, y `url` **o** `signatureCipher`).
3. Si hay `signatureCipher` o el parámetro `n` en la URL, hay que **descifrar** ejecutando funciones del JavaScript del reproductor (`base.js`). InnerTubeX lo hace con su propio intérprete (QuackJS) y cachea el programa compilado por URL de reproductor (máx. 4).
4. **Selección de formato:** solo audio con URL; se descartan pistas dobladas usando `xtags` (`acont=original`); `LOW` = m4a de menor bitrate, `AUTO` = webm/opus de mejor puntaje, `HIGH` = el mejor por bitrate, `MP4` = el mejor m4a.
5. Tres transportes: URL directa (con rangos acotados de ~1 MB), HLS, o **SABR/UMP**.

### 2.5 El cerebro: catálogo + estrategia + salud
- **`PlaybackClientCatalog`**: ~15 perfiles con *manifest*: ciclo de vida (liberado / no liberado / deprecado), modo (automático o solo sondeo), prioridad, transportes, **qué contenido soporta** (normal, explícito, infantil, +18, en vivo), qué requiere (cifrado, JS, WebView, PO token) y **evidencia** (de dónde salió el dato y fecha de prueba).
- **`ContentAwareFallbackStrategy`**: ordena los clientes según el contenido (pistas con pistas: explícito, infantil, +18), si hay sesión, si hay motor JS, si hay WebView, y la **salud reciente** de cada cliente.
- **`ClientHealthTracker`**: cuenta éxitos/fallos por cliente y por tipo de contenido (`PLAYER_REQUEST`, `PLAYABILITY`, `TOKEN`, `MEDIA_FORBIDDEN`, `MEDIA_FAILURE`). Un cliente que falla seguido **baja al final** de la lista, no se borra.
- **`PlayerClientDirector`**: recorre candidatos con un tope de peticiones, plazo por petición, y en paralelo prepara visitorData y PO token.
- **Extractor**: caché de la configuración del reproductor (3 h), «veredictos terminales» cacheados (para no reintentar un video privado/borrado), presupuesto total de 30 s por extracción.
- Los clientes de Android/VR/visionOS suelen devolver **URL directa sin cifrado** (más rápido y simple); los de web/TV necesitan `signatureTimestamp`, descifrado y a veces PO token. Los comentarios del catálogo dicen que algunos clientes no sirven para explícito/infantil/+18 sin sesión.

### 2.6 PO token y SABR (lo difícil)
- **PO token** (Proof of Origin): token de «navegador real» que YouTube exige a ciertos clientes (sobre todo web) para entregar medios. Se genera con **BotGuard**, que corre en un navegador/WebView. InnerTubeX define una interfaz `TokenProvider` (el host la implementa) y trae utilidades para sacar el desafío de la página (`window.ytAtN`/`ytAtR`, `ytcfg.set`). Los tokens están atados al `videoId` o al `visitorData`.
- **SABR/UMP**: protocolo nuevo de streaming adaptativo por servidor. La app manda un POST binario (protobuf) con la posición, el formato elegido y un `ustreamerConfig`; la respuesta llega en «partes» UMP (framing propio). Ocupa ~2.500 líneas en InnerTubeX (codec protobuf a mano, lector UMP, procesador, reintentos). Anota que sin token válido se corta a ~50 s (`ATTESTATION_REQUIRED`).

## 3. Cómo lo hace ONX hoy

| Tema | Hoy en `music.py` | Observación |
|---|---|---|
| Búsqueda, álbum, artista, playlist, biblioteca | **`ytmusicapi`** (paquete externo) | Dependemos de su parser y de que lo actualicen. Perfil de cliente fijo (`en`/`CL`). |
| Sesión | Cookies Netscape → cabeceras para ytmusicapi; prueba `authuser` 0, 1 y 2 | No hay visitorData propio. |
| Audio de una canción | **`yt-dlp`** en proceso (`_resolve`): `extract_info` con formato `140/251`, caché 4 h | Cada resolución cuesta varios segundos; yt-dlp hace mucho más de lo necesario. |
| Si YouTube pide verificación | Prueba `android_vr`, `tv_simply`, `mweb`, `web_safari` en orden fijo (`_ALT_CLIENTS`) | Es una versión mínima de lo que hace el catálogo de InnerTubeX, pero **sin memoria de salud** y sin distinguir contenido. |
| Descifrado (sig/n) | yt-dlp + Deno (escritorio) o QuickJS (Android) | Funciona, pero es el motivo del arranque lento. |
| Letras | LRCLIB y YT Music | Ya hay base. |

Resumen: ONX **ya usa casi las mismas ideas** (clientes alternativos, caché de enlace directo, proxy local), pero delegadas a dos librerías ajenas (ytmusicapi y yt-dlp).

## 4. Propuesta: motor propio «ONX Tube», por fases

Principio: **cada fase se puede lanzar sola y se conserva yt-dlp como red de seguridad** hasta que la fase correspondiente demuestre ser estable. Nada de cambiar todo de golpe.

Módulo nuevo en Python dentro del mismo motor (`src-tauri/src/ytx/`), usando solo `requests` (ya incluido). Sin dependencias nuevas.

### Fase 1 — Sesión y páginas de música (reemplaza ytmusicapi)
- `session.py`: contexto, cabeceras, `visitorData` (sw.js_data → HTML), SAPISIDHASH, caché de visitorData en disco con enfriamiento tras fallo.
- `catalog.py`: perfiles de cliente como **un JSON de datos** (versión, id, UA, flags). Versiones validadas en nuestras pruebas, no copiadas.
- `pages.py`: `search`, `home`, `album`, `artist`, `playlist`, `next` (cola/radio), `library`, continuaciones, con **parser que busca renderers por nombre** (idea 2.3).
- Compatibilidad: devuelve **las mismas estructuras** que hoy devuelve `track()`, `card()`, etc., para no tocar `index.html`.
- Riesgo: bajo/medio. Es solo lectura y yt-dlp no interviene. Se prueba comparando resultados con ytmusicapi lado a lado.

### Fase 2 — Reproducción con clientes de URL directa
- `player.py`: `/player` con `X-Goog-FieldMask`, clientes que **no necesitan cifrado ni PO token** (los de Android VR / visionOS / TV simple, según qué funcione al probarlos), selección de formato como en 2.4.
- **Catálogo con salud**: puntaje por cliente y tipo de contenido en memoria + archivo; si falla N veces baja de prioridad; límite de peticiones y de tiempo por canción.
- Orden de resolución: caché → cliente propio mejor puntuado → siguientes → **yt-dlp** (el actual). Registrar en `engine.log` qué cliente ganó (sin URLs ni tokens).
- Meta medible: tiempo de «tocar → suena» (hoy depende de yt-dlp) y tasa de éxito por tipo de contenido. **Se mide antes y después** con las mismas 30 canciones.
- Riesgo: medio. Los clientes cambian de comportamiento sin aviso; por eso la salud y el respaldo.

### Fase 3 — Cifrado (sig / n) propio
- Descargar `base.js` del reproductor, cachear por URL (máx. 4), extraer las funciones de firma y de `n` y ejecutarlas.
- Opción realista: **ejecutar el JS con el QuickJS que ya llevamos** (Android) / Deno (escritorio) en lugar de escribir un intérprete. Escribir un intérprete propio como QuackJS es trabajo enorme y no se justifica.
- Solo se aborda si la Fase 2 deja contenido sin cubrir (explícito, +18, infantil). Si los clientes directos bastan, se salta.
- Riesgo: alto (el reproductor cambia seguido). Mantener yt-dlp como respaldo.

### Fase 4 — PO token (solo si hace falta)
- Requiere ejecutar BotGuard en un WebView (Android WebView y WebView2 ya están en la app). Interfaz `TokenProvider` con caché por `videoId`/`visitorData`.
- Riesgo: alto y frágil. Decidir con datos de la Fase 2: ¿qué porcentaje de canciones realmente lo necesita?

### Fase 5 — SABR (probablemente no)
- ~2.500 líneas de protocolo binario. **No recomiendo hacerla**: se usa cuando YouTube quita las URL directas, y ahí es más sensato seguir con yt-dlp (que lo mantiene una comunidad enorme). Reevaluar solo si el 20 % o más de las canciones ya no tiene URL directa.

### Orden recomendado
Fase 1 → medir → Fase 2 → medir → decidir 3, 4, 5 con datos. Fases 1 y 2 dan casi todo el beneficio visible (menos dependencias, arranque más rápido, control de errores) con riesgo acotado.

## 4b. Decisión: cero dependencia de InnerTubeX y diseño por proveedores

Decidido con Bryan: **no se usa InnerTubeX ni su código**. «InnerTube» es la API de YouTube; la hablamos directo con código propio que entendemos y podemos mantener. InnerTubeX queda solo como material de estudio.

Para poder sumar música y videos de **otros proveedores** sin tocar lo existente, el motor se organiza en dos capas:

```
ui/index.html  ──►  API de ONX (/api/music*, /api/video*)   (no cambia)
                          │
                    motor: capa común  (ytx/core)
                    · modelos neutrales: Track, Album, Artist, Playlist, Video, StreamInfo
                    · registro de proveedores + orden de preferencia
                    · caché, salud por proveedor/cliente, tiempos y reintentos, engine.log
                          │
        ┌─────────────────┼──────────────────┐
   proveedor youtube   proveedor «X»      respaldo yt-dlp
   (ytx/providers/     (futuro, mismo     (hoy; se conserva)
    youtube/)           contrato)
```

**Contrato de un proveedor** (el mismo para cualquiera):
- `search(query, tipo, continuación)` → lista de `Track | Album | Artist | Playlist | Video`
- `get_album(id)`, `get_artist(id)`, `get_playlist(id)`, `home()`, `radio(track_id)`
- `resolve_stream(item_id, calidad, solo_audio)` → `StreamInfo` (URL directa o manifiesto, cabeceras, formato, duración, caducidad)
- `lyrics(track_id)` (opcional)
- `capabilities()` → qué soporta (login, explícito, video, biblioteca…), para que la capa común sepa a quién preguntar

**Reglas de diseño** para que no se enrede:
1. Los ids llevan prefijo de proveedor (`yt:abc123`, `otro:xyz`), así la biblioteca, las playlists y las descargas no se mezclan.
2. Nada de YouTube se filtra a la interfaz: la UI recibe solo los modelos neutrales. Hoy `index.html` ya espera una forma concreta (`track()`, `card()`); la fase 1 produce **exactamente esa forma**, así la UI no cambia.
3. Cada proveedor guarda su propio estado (sesión, visitorData, salud de clientes) en su carpeta.
4. Un proveedor nuevo = una carpeta nueva que cumple el contrato + una línea en el registro. No se toca la capa común.
5. Cada proveedor nuevo debe revisarse por separado en lo legal (términos de servicio y licencia de su contenido) antes de añadirlo; eso no lo decide el código.

Esto cambia un poco las fases de la sección 4: el trabajo de la fase 1 se hace dentro de `ytx/providers/youtube/` y se agrega antes un esqueleto mínimo de `ytx/core` (modelos y registro). Es poco código extra y evita reescribir después.

## 4c. Implementado: resolución propia de audio (11-dic-2026)

Código en `src-tauri/src/music.py`, sección «ytx» (un solo archivo, porque el motor se incrusta y se copia a Android tal cual). Sin dependencias nuevas (`requests`).

**Cómo funciona:** `visitorData` anónimo (sw.js_data → página) → `/player` con el cliente `ios_producer` (AAC 128k, itag 140/139) o `visionos` (Opus, itag 251) → prueba de 1 KB para confirmar que el enlace sirve → enlace directo con caché. Descarga a disco por tramos con `Range`. Si ningún cliente propio sirve, sigue yt-dlp como antes. Los clientes son datos y se pueden reemplazar con `ytx_clients.json` en la carpeta de datos.

**Qué se descubrió probando (no estaba en la documentación de nadie):**
- `android_vr` sin PO token solo entrega **el primer ~1 MB** y luego da 403: por eso no se usa.
- `ios_producer` y `visionos` entregaron el archivo **completo**, sin cifrado y sin token.
- YouTube corta las peticiones sin `Range` (a ~1 MB) y limita cada respuesta a ~1,3 MB: toda descarga debe ir por tramos y avanzar según lo realmente recibido. Antes, la caché en segundo plano de `aplay` usaba un GET simple.

**Medido en esta PC (Windows, red doméstica, 6 canciones, 1 sola ronda):**

| Paso | Antes (yt-dlp) | Ahora (propio) |
|---|---|---|
| Resolver una canción | 3,3–3,7 s | 0,3 s la primera vez (incluye `visitorData`), 0,05–0,3 s después |
| `aplay` completo (resolver + dejar listo el proxy) | ~3,5 s | 0,6 s |
| Descarga completa de 3,4–4,6 MB | — | 0,3–0,6 s |

Verificado: los bytes que sirve el proxy (con saltos de posición) son idénticos al archivo en caché; el respaldo a yt-dlp funciona; ID inexistente devuelve «sin resultado» sin excepción.

**No verificado:** en el celular (Chaquopy, red móvil; los 10–15 s que se ven allí no se pudieron reproducir aquí), con cuenta iniciada, con contenido restringido (+18, infantil, regional) ni durante días. Los clientes pueden dejar de funcionar sin aviso; la salud por cliente (3 fallos seguidos → descanso de 1–30 min) y el respaldo a yt-dlp están para eso.

## 5. Riesgos y límites (con franqueza)

- **API privada y no documentada.** YouTube puede cambiar versiones de cliente, parámetros o comportamiento sin avisar. Es el mismo riesgo que ya tenemos con yt-dlp, pero ahora el mantenimiento recae en nosotros. El catálogo como datos (archivo JSON actualizable desde la app) y el respaldo con yt-dlp reducen el impacto.
- **Términos de servicio.** Imitar clientes oficiales y descargar contenido puede ir contra los términos de YouTube. ONX ya lo advierte en el README; esto no lo cambia, pero aumenta la dependencia de comportamientos «no oficiales».
- **No copiar código de InnerTubeX** (GPL-3.0). Si quieres una dependencia en vez de código propio, la licencia exigiría revisar la de ONX.
- **Datos no verificados:** las versiones de cliente (por ejemplo `WEB_REMIX 1.20260707…`), los `params` de filtros y qué cliente funciona para qué contenido **no los probé**. Hay que validarlos en vivo en la Fase 1 y 2.
- Lo que sé de InnerTubeX viene de su código y comentarios; algunos comentarios citan benchmarks propios del equipo que no pude reproducir.

## 6. Qué haría yo primero (si das el visto bueno)

1. Fase 1 mínima: `session.py` + `search` + `next` (cola/radio) con comparación contra ytmusicapi en 20 consultas.
2. Prototipo de Fase 2 con **un solo cliente** y medición de tiempos y tasa de éxito contra la ruta actual de yt-dlp, para decidir si vale la pena seguir.
3. Con esos números, volver a decidir fases 3–5.

## 4d. Videos y listas con el motor propio (v3.1.46–3.1.47)

Estudiado: PipePipe (PipePipeExtractor, GPL-3.0) pide el `/player` de YouTube directo con sus propios clientes y usa los enlaces de los formatos; no pasa por un extractor pesado. **Solo se tomó la idea; no se copió código** (ONX es MIT). Los datos de los clientes siguen saliendo de la tabla pública de yt-dlp (Unlicense).

Implementado en `music.py`:
- `_vx_info(vid)`: `/player` con `visionos` (hasta 4K: AVC/VP9/AV1) y `ios_producer` (AVC hasta 1080p); devuelve un dict con la forma del de yt-dlp, así `c_vinfo` no cambió. Prueba de 1 KB antes de confiar en el enlace; incluye el manifiesto HLS como respaldo con audio incluido; capítulos leídos de la descripción. Respaldo a yt-dlp si el video es en vivo, está restringido o el enlace falla.
- `_vx_flat`: búsqueda de videos (`/search`) y «Mix» (`/next`) con el cliente WEB, sin yt-dlp.
- `c_appupd`: consulta de versiones con respaldo por la página pública de GitHub.

**Medido en esta PC (1 sola ronda):** resolver un video 0,7 s (yt-dlp: 20–30 s según el uso en el teléfono); primer tramo de 3 MB en 0,1–0,9 s; búsqueda 0,3–0,9 s.
**No verificado en el teléfono:** reproducción real del video resuelto y del HLS, y cuánto baja el lag (también se quitó el desenfoque de vidrio mientras hay video).
**Pendiente:** «Recomendados para ti» (requiere sesión) sigue con yt-dlp; ver ROADMAP v3.2.
