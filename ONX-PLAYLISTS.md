# Tarea: compartir y abrir playlists (y búsquedas) con marcador OID

Eres un agente de código en el repositorio de **ONX**. Habla con el usuario en **español**, en palabras simples.
Carpeta de trabajo: `D:\Nueva carpeta (5)\onx-main-wt`, **rama `marcador-musical`**. Lee también `ONX-ANDROID.md` (la tarea anterior, ya probada: compartir una **canción** con marcador y abrirla con `onx://cancion/<id>`).

## Dónde estamos

- **Ya funciona** (probado en móvil): ONX genera el marcador «Surco» de una canción (`shareMarker`, `markerPng`, `canShare` en `ui/index.html`); la app **OID 0.29** lo escanea y abre `onx://cancion/<id>`; ONX valida el ID, pide la ficha con `mapi("trackinfo")` y reproduce (`window.onxShared`, `MainActivity.kt`, manifiesto).
- **El servidor de OID ya está hecho y publicado** (otro proyecto, **no lo toques**): `https://oid-marker.vercel.app/api/compartir`. Guarda 30 días lo que se comparte y devuelve un código de 11 caracteres. El marcador de una playlist lleva **ese código** (tipo 11), no las canciones.
- **La app OID ya lee ese marcador**: hace `GET /api/compartir?c=<código>`, muestra «Playlist: <nombre> (N canciones)» o «Búsqueda: …» y, si el usuario acepta, lanza `onx://c/<código>`. Hoy ONX responde a eso solo con un aviso («aún no se pueden abrir»). **Esa es la parte que hay que construir.**

### Contrato del servidor (no cambia)

- `POST /api/compartir` con JSON:
  - `{"tipo":"playlist","n":"<nombre ≤80>","ids":["<11 caracteres>", …],"ts":["<título ≤120>", …]}` — `ids` hasta **200**; `ts` opcional pero, si viene, **uno por cada id** (misma longitud). Opcional `pl`: ID de una playlist de YouTube (10–64 caracteres) si `ids` va vacío.
  - `{"tipo":"busqueda","q":"<texto ≤100>"}`
  - `{"tipo":"cancion","id":"<11>","t":"<título>","a":"<artista>"}`
  - Respuesta: `{"codigo":"<11 caracteres>","url":"https://oid-marker.vercel.app/c/<código>"}`.
- `GET /api/compartir?c=<código>` → `{tipo, …}` con los mismos campos (`n`, `ids`, `ts`, `pl`, `q`, …); 404 si caducó o no existe.
- Límites por IP: **30 enlaces nuevos por hora** y 2 MB por hora; lectura 60 por minuto. Los errores vienen como `{"error":"…"}` en español: muéstralos tal cual.

## Qué hay que hacer

### 1. Motor (`src-tauri/src/music.py`): dos comandos nuevos

ONX no tiene cliente HTTP en Rust, pero el motor Python ya usa `requests` (y funciona igual en Windows, Linux y Android). **No añadas crates ni abras CORS**: la interfaz llama a tu comando y el motor habla con el servidor. Sigue el patrón de `c_trackinfo` y regístralos en el diccionario de comandos (donde está `"trackinfo": c_trackinfo`).

- `c_sharecreate(a)`: recibe el mismo JSON de arriba (`tipo`, `n`, `ids`, `ts`, `q`…). **Valida otra vez** en el motor (ID de 11 caracteres `[A-Za-z0-9_-]`, máximo 200, textos recortados) y hace `requests.post("https://oid-marker.vercel.app/api/compartir", json=…, timeout=15)`. El host va **fijo en el código**, nunca viene de la interfaz. Devuelve `{codigo, url}`; si el servidor responde error, lanza `UserError` con su mensaje.
- `c_shareget(a)`: recibe `{c}`; valida `^[A-Za-z0-9_-]{11}$` y hace `GET …/api/compartir?c=<c>` (mismo host fijo). Devuelve el JSON tal cual. 404 → `UserError("Este enlace ya no existe (duran 30 días).")`. Sin internet → un mensaje claro, no un error técnico.

### 2. Interfaz: crear el marcador de una playlist (`ui/index.html`)

- Las playlists propias están en `COL.playlists` (`{id, name, items}`) y se ven en la página `onxpl` (`M.page === "onxpl"`, `M.id` = id de la playlist; el botón de renombrar es `#mPlRen`). Revisa cómo se guardan los items (`ikey`, `tkey`: pueden ser pistas directas) y añade ahí un botón **Compartir** junto a los demás.
- Al pulsarlo:
  1. Toma los items que tengan **ID de YouTube válido** (`canShare`-like: 11 caracteres). Las canciones locales o sin ID **se omiten**: cuenta cuántas y díselo al usuario («3 canciones locales no se incluyen»).
  2. Si hay más de **200**, manda las primeras 200 y avisa.
  3. Si no queda ninguna con ID, avisa y no llames al servidor.
  4. Llama a `mapi("sharecreate", {tipo:"playlist", n: nombre, ids, ts: títulos})`. Muestra «Creando enlace…» y gestiona el error (límite por hora, sin internet).
  5. Con el `codigo` devuelto, abre el **mismo diálogo** que `shareMarker` (reutiliza y generaliza `markerPng`, que hoy recibe una pista): el marcador se dibuja con `oidMusicaSvg(codigo, { tipo: OID_M_TIPO_ENLACE })` (tipo **11**; confirma que esa constante existe en la copia del generador pegada en `index.html`). La imagen exportada lleva **solo marcador + nombre + «N canciones»**, **sin ninguna instrucción dentro de la imagen** (igual que con canciones).
  6. Mantén el botón destacado «Para escanearlo hay que tener la app OID instalada» y **Copiar enlace** (aquí copia la `url` del servidor), y añade una nota: «El enlace dura 30 días».
- **Búsquedas (opcional, hazlo si es poco):** botón Compartir en la página de resultados de una búsqueda, con `tipo:"busqueda", q`. Mismo diálogo, subtítulo «Búsqueda».

### 3. Interfaz: abrir lo compartido (`window.onxShared`)

Hoy, para `kind === "c"`, `onxShared` muestra el aviso. Cámbialo: llama a `mapi("shareget", {c: id})` y según `tipo`:
- `cancion` → igual que `onx://cancion/` (trackinfo + `playList`).
- `busqueda` → abre la búsqueda de ONX con ese `q` (no reproduce nada solo).
- `playlist` → muestra un diálogo de **confirmación** «Playlist «n», N canciones» con dos botones: **Guardar en mis playlists** (crea una entrada en `COL.playlists` con esas pistas y `saveCol()`) y **Reproducir ahora** (`playList`). Si trae `pl` y `ids` vacío, usa lo que ONX ya hace para abrir una playlist de YouTube (`playCollection`).
- Las pistas se construyen con `{id, title: ts[i] || "Canción", artist: "", duration: 0, thumb: "https://i.ytimg.com/vi/<id>/hqdefault.jpg"}`. **No pidas `trackinfo` de las 200** al abrir (tardaría y gastaría peticiones): completa la ficha solo al reproducir cada una, o déjalo como está y anótalo como limitación.
- **Seguridad:** todo lo que llega es dato no confiable. Valida cada ID con la regex, pinta nombres y títulos con `esc()` (nunca `innerHTML` sin escapar), no abras nunca direcciones web que vengan en los datos y no hagas nada sin que el usuario pulse un botón (salvo reproducir una canción suelta, como ya ocurre).

### 4. Abrir un enlace pegado (sirve en escritorio y en Android)

En Windows y Linux ONX **todavía no recibe `onx://`**, y OID es solo Android. Para que el escritorio también pueda abrir lo compartido sin tocar el sistema operativo, añade una entrada **«Abrir enlace compartido»** (menú de ONX o buscador) con un campo que acepte:
- `https://oid-marker.vercel.app/c/<código>`
- `onx://c/<código>` o `onx://cancion/<id>`
- el código suelto de 11 caracteres
Extrae el código con una regex estricta y pasa por el **mismo flujo del punto 3**. Rechaza cualquier otra cosa con un mensaje claro.

### 5. Solo investigar (no implementar)

Registrar `onx://` en **Windows** (instalador) y **Linux** (`.desktop`) con el plugin de enlaces profundos de Tauri 2 (`tauri-plugin-deep-link`). Revisa si encaja con la configuración actual y **reporta** el plan y el riesgo; no lo implementes en esta tarea.

## Compilar

Igual que en `ONX-ANDROID.md` (compila desde `onx-main-wt`, no desde el checkout principal; no cambies la versión; si firmas un APK, nómbralo con sufijo `-prueba`; **nunca** copies ni muestres las claves de `%USERPROFILE%\onx-signing`). Cambió `music.py` y `ui/index.html`, así que hay que recompilar el motor y la interfaz.

## Qué probar y reportar

Necesitas internet y, para las pruebas con cámara, la app **OID 0.29 o superior** en el móvil.
1. Crea una playlist con **3 canciones de YouTube y 1 archivo local**. Pulsa Compartir: avisa «1 canción local no se incluye» y muestra el marcador con el nombre y «3 canciones». Guardar/Copiar imagen y Copiar enlace funcionan.
2. Escanéalo con OID: debe decir «Compartido desde ONX · Playlist: … (3 canciones)». Pulsa Abrir en ONX → aparece el diálogo de confirmación → **Guardar en mis playlists** → la playlist aparece en la biblioteca con sus 3 canciones, y **Reproducir ahora** suena la primera. Prueba con ONX cerrada y abierta.
3. Pega en «Abrir enlace compartido» la URL `https://oid-marker.vercel.app/c/<código>` (y el código suelto): mismo resultado. Con texto inválido: mensaje claro, nada se abre.
4. Playlist vacía o solo con archivos locales: avisa y **no** llama al servidor. Sin internet: error entendible. Un código caducado o inventado (`AAAAAAAAAAA`): «Este enlace ya no existe».
5. Más de 200 canciones (si puedes simularlo): manda 200 y avisa.
6. Búsqueda compartida (si la hiciste): al abrirla, ONX muestra los resultados y no reproduce nada solo.
7. Todo lo anterior (canciones sueltas, descargas, biblioteca, inicio de sesión) sigue igual.

**Cuidado con los límites:** el servidor permite 30 enlaces nuevos por hora por IP. No hagas pruebas en bucle; usa pocas playlists.

Entrega un informe corto: qué compiló, qué funcionó, qué falló (con capturas), comandos usados, y dilo claro lo que **no** pudiste probar (por ejemplo, la cámara) y lo investigado en el punto 5.

## Reglas

- **No hagas commit, push ni *release*** salvo que el usuario lo pida. Si hace falta commit, en la rama `marcador-musical`, nunca en `main`.
- Hay cambios sin commit en la carpeta que **no son tuyos** (versión, README, ROADMAP, `build-android.ps1`, `Cargo.toml`, `tauri.conf.json`, `gradlew`, `ipc.toml`): no los toques ni los incluyas.
- No modifiques el servidor ni la app OID (otro repositorio). Si ves un problema en ellos, solo repórtalo.
- No subas binarios ni claves (`*.apk`, `*.exe`, `*.jks` siguen ignorados). Las cookies del usuario nunca salen del dispositivo.
- El generador del marcador en `index.html` es una copia del de OID: no lo modifiques; usa su API (`oidMusicaSvg`, `OID_M_TIPO_ENLACE`).

---

# Ampliación: «Recibir por código» (solo escritorio) y código visible al compartir

Cambio ya hecho en `ui/index.html` (sin commit). **Solo falta compilar y probar**, en Windows (`build.bat`), en Android y, si se puede, en Linux.

- **Compartir (todas las plataformas):** el diálogo de compartir ahora muestra el **código** de 11 caracteres (con **Copiar código**). En una canción el código es su ID de YouTube (no caduca); en una playlist o búsqueda es el código del enlace (dura 30 días).
- **Recibir por código (solo escritorio):** el botón del enlace en la cabecera de música ahora se llama **Recibir por código** y **no aparece en Android** (`window.OnxAndroid`). Acepta el código suelto o el enlace. Un código suelto se busca primero como enlace; si no existe, se prueba como ID de canción (si `trackinfo` no la encuentra, avisa que revise mayúsculas y minúsculas).
- Esto **no** registra `onx://` en Windows/Linux (sigue pendiente, ver el punto 5).

## Pruebas

1. **Android:** compartir una canción y una playlist → se ve el código bajo el marcador y **Copiar código** funciona. En la cabecera de música **no** hay botón de recibir por código.
2. **Windows/Linux:** compartir una playlist → mismo código visible. Abrir **Recibir por código** y escribir el código de la playlist → diálogo de Guardar/Reproducir.
3. **Windows/Linux:** el código de una canción (su ID) → suena con su ficha. Un código de 11 caracteres inventado → mensaje de que no se encontró nada. Un texto con caracteres raros o muy corto → «Código no válido».
4. Pegar el enlace completo `https://oid-marker.vercel.app/c/<código>` también funciona.
5. Nada más cambió (reproducción, descargas, biblioteca). Recordatorio: máximo 30 enlaces nuevos por hora por IP.

Mismas reglas de arriba: sin commit/push/release, sin tocar los cambios ajenos pendientes, sin exponer claves.
