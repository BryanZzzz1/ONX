"""
ONX · motor de YouTube Music (proceso auxiliar).

Habla por stdin/stdout en líneas JSON:
    entrada:  {"id": 1, "cmd": "search", "args": {"q": "..."}}
    salida:   {"id": 1, "ok": true, "data": {...}}   |   {"id": 1, "ok": false, "error": "..."}

Usa ytmusicapi. Si existe el archivo de cookies de ONX (variable ONX_COOKIES), se autentica
con la sesión del usuario (biblioteca, Me gusta, playlists propias, calificar canciones).
"""
import json
import os
import re
import sys
import threading
import time
import traceback

FAKE = os.environ.get("ONX_MUSIC_FAKE") == "1"
ANDROID = bool(os.environ.get("ONX_ANDROID"))
COOKIES = os.environ.get("ONX_COOKIES", "")

if not FAKE:
    from ytmusicapi import YTMusic

_out_lock = threading.Lock()


_tl = threading.local()


def send(obj):
    sink = getattr(_tl, "sink", None)
    if sink is not None:
        sink.append(obj)
        return
    line = json.dumps(obj, ensure_ascii=False)
    with _out_lock:
        sys.stdout.write(line + "\n")
        sys.stdout.flush()


# ----------------------------------------------------------------- autenticación
def cookie_header(path):
    """Arma el header Cookie para music.youtube.com desde un cookies.txt (formato Netscape)."""
    jar, gjar = {}, {}
    try:
        with open(path, encoding="utf-8") as f:
            for line in f:
                if not line.strip() or line.startswith("#"):
                    continue
                p = line.rstrip("\n").split("\t")
                if len(p) < 7:
                    continue
                domain, name, value = p[0], p[5], p[6]
                if domain.lstrip(".").endswith("youtube.com"):
                    # Preferimos las de .youtube.com sobre subdominios
                    if name not in jar or domain == ".youtube.com":
                        jar[name] = value
                elif domain.lstrip(".") == "google.com" and name in ("SAPISID", "__Secure-3PAPISID", "__Secure-1PAPISID"):
                    gjar[name] = value
    except OSError:
        return ""
    # Si YouTube aún no copió SAPISID, sirve el de Google (es el mismo valor para la cuenta)
    for k, v in gjar.items():
        jar.setdefault(k, v)
    return "; ".join(f"{k}={v}" for k, v in jar.items())


_yt = None
_yt_auth = False
_yt_mtime = None
_yt_retry = 0.0


def _acc_file():
    return os.path.join(os.path.dirname(COOKIES), "ytaccount.json") if COOKIES else ""


def _ok_file():
    return os.path.join(os.path.dirname(COOKIES), "auth_ok.json") if COOKIES else ""


def _ok_load():
    """Última vez que YouTube Music reconoció de verdad ESTE archivo de cookies: {'au': '0', 't': epoch}."""
    try:
        with open(_ok_file(), encoding="utf-8") as f:
            d = json.load(f)
        return d if isinstance(d, dict) else {}
    except Exception:  # noqa: BLE001
        return {}


def _ok_save(au):
    try:
        with open(_ok_file(), "w", encoding="utf-8") as f:
            json.dump({"au": str(au), "t": time.time()}, f)
    except Exception:  # noqa: BLE001
        pass


def _acc_page():
    """pageId de la cuenta de canal elegida ('' = tu cuenta personal)."""
    try:
        with open(_acc_file(), encoding="utf-8") as f:
            return str(json.load(f).get("pageId") or "")
    except Exception:  # noqa: BLE001
        return ""


def _wait_refresh():
    """Si ONX está renovando la sesión en segundo plano (Windows), se espera a que termine: así no hay un error al abrir la app."""
    if not COOKIES:
        return
    lock = os.path.join(os.path.dirname(COOKIES), "session_refresh.lock")
    t0 = time.time()
    try:
        while os.path.exists(lock) and time.time() - t0 < 45 and time.time() - os.path.getmtime(lock) < 90:
            time.sleep(0.4)
    except OSError:
        pass


def yt():
    """Instancia de YTMusic; se recrea si cambió el archivo de cookies (nuevo login)."""
    global _yt, _yt_auth, _yt_mtime
    _wait_refresh()
    mtime = os.path.getmtime(COOKIES) if COOKIES and os.path.isfile(COOKIES) else None
    _af = _acc_file()
    if mtime is not None and _af and os.path.isfile(_af):
        mtime = mtime + os.path.getmtime(_af)   # cambiar de cuenta recrea la sesión
    global _yt_retry
    if _yt is not None and mtime == _yt_mtime and (_yt_auth or mtime is None or time.time() < _yt_retry):
        return _yt
    _yt_retry = time.time() + 20
    _yt_mtime = mtime
    _yt_auth = False
    if mtime is not None:
        cookie = cookie_header(COOKIES)
        if "__Secure-3PAPISID" in cookie or "SAPISID" in cookie:
            headers = {
                "cookie": cookie,
                "authorization": "SAPISIDHASH 0_0",  # ytmusicapi lo recalcula en cada petición
                "x-goog-authuser": "0",
                "origin": "https://music.youtube.com",
                "user-agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
            }
            global _yt_auth_err
            ck = dict(kv.split("=", 1) for kv in cookie.split("; ") if "=" in kv)
            try:
                y = None
                ok = _ok_load()
                order = [str(ok.get("au"))] if str(ok.get("au")) in ("0", "1", "2") else []
                order += [a for a in ("0", "1", "2") if a not in order]   # primero la cuenta que ya funcionó
                for au in order:  # la cuenta puede no ser la primera del navegador
                    headers["x-goog-authuser"] = au
                    y = _make_ytm(dict(headers), ck, _acc_page())
                    if _signed_in(y):
                        _yt, _yt_auth, _yt_auth_err = y, True, ""
                        _ok_save(au)
                        return _yt
                # Si este mismo archivo de cookies ya fue reconocido antes, un fallo suelto de la comprobación no tira la sesión:
                # se sigue con ella y, si de verdad caducó, las llamadas reales avisan (y entonces sí se pide iniciar sesión)
                if ok.get("t") and time.time() - ok["t"] < 600 and ok["t"] >= (os.path.getmtime(COOKIES) if os.path.isfile(COOKIES) else 1e18) - 1:
                    headers["x-goog-authuser"] = str(ok.get("au") or "0")
                    _yt, _yt_auth, _yt_auth_err = _make_ytm(dict(headers), ck, _acc_page()), True, ""
                    log("sesión: la comprobación falló pero estas cookies ya funcionaron; se mantiene la sesión")
                    return _yt
                _yt_auth_err = ("YouTube Music no reconoce tu sesión. Vuelve a iniciar sesión con el botón de la llave "
                                "(arriba a la derecha); si sigue igual, entra una vez a music.youtube.com con esa cuenta.")
            except Exception as e:  # noqa: BLE001
                text = str(e)
                if any(k in text for k in ("HTTPSConnectionPool", "Max retries", "ProxyError", "NameResolution", "timed out")):
                    # Falla de red: no recordar este estado, así se reintenta en la próxima petición.
                    _yt, _yt_mtime = None, None
                    raise
                # Cookies inválidas: seguimos sin sesión.
    _yt = YTMusic(language="en", location="CL")
    return _yt


_yt_auth_err = ""


def need_auth():
    yt()
    if not _yt_auth:
        raise UserError(_yt_auth_err or "Necesitas iniciar sesión (botón de la llave, arriba) para ver tu biblioteca de YouTube Music.")


def _sid_authorization(ck, origin):
    """Firma de sesión como la que manda hoy la web de YouTube (igual que yt-dlp):
    SAPISIDHASH + SAPISID1PHASH + SAPISID3PHASH. Solo con la primera, YouTube Music a veces responde «Sign in»."""
    import hashlib
    ts = str(int(time.time()))
    out = []
    for scheme, sid in (("SAPISIDHASH", ck.get("SAPISID") or ck.get("__Secure-3PAPISID")),
                        ("SAPISID1PHASH", ck.get("__Secure-1PAPISID")),
                        ("SAPISID3PHASH", ck.get("__Secure-3PAPISID"))):
        if sid:
            out.append(f"{scheme} {ts}_{hashlib.sha1(f'{ts} {sid} {origin}'.encode()).hexdigest()}")
    return " ".join(out)


def _make_ytm(headers, ck, page=""):
    class _YTM(YTMusic):
        @property
        def headers(self):
            h = super().headers
            h["authorization"] = _sid_authorization(ck, "https://music.youtube.com")
            h["x-youtube-bootstrap-logged-in"] = "true"
            h["x-origin"] = "https://music.youtube.com"
            return h
    if page:
        try:
            return _YTM(auth=headers, language="en", location="CL", user=page)
        except Exception:  # noqa: BLE001
            pass
    return _YTM(auth=headers, language="en", location="CL")


def _signed_in(y):
    """¿YouTube Music reconoce de verdad la sesión? (petición liviana)"""
    try:
        info = y.get_account_info()
        return bool(info and (info.get("accountName") or info.get("channelHandle")))
    except Exception as e:  # noqa: BLE001
        t = str(e)
        if any(k in t for k in ("HTTPSConnectionPool", "Max retries", "ProxyError", "NameResolution", "timed out")):
            raise
        return False


class UserError(Exception):
    pass


# ----------------------------------------------------------------- normalización
def thumb(obj, big=True):
    if not isinstance(obj, dict):
        return ""
    th = obj.get("thumbnails")
    if not th:
        t = obj.get("thumbnail")
        th = t.get("thumbnails") if isinstance(t, dict) else t if isinstance(t, list) else None
    if not th:
        return ""
    url = (th[-1] if big else th[0]).get("url", "")
    # Las portadas de YT Music aceptan tamaño en la URL: pedimos una más grande y nítida
    if big and "googleusercontent.com" in url and "=w" in url:
        url = url.split("=w")[0] + "=w544-h544-l90-rj"
    return url


def secs(t):
    if t.get("duration_seconds"):
        return int(t["duration_seconds"])
    d = t.get("duration") or t.get("length") or ""
    try:
        parts = [int(x) for x in str(d).split(":")]
    except ValueError:
        return 0
    s = 0
    for p in parts:
        s = s * 60 + p
    return s


def artists_of(t):
    arts = t.get("artists") or []
    if isinstance(arts, dict):
        arts = [arts]
    names = [a.get("name", "") for a in arts if a.get("name")]
    aid = next((a.get("id") for a in arts if a.get("id")), None)
    return ", ".join(names), aid


ATV = "MUSIC_VIDEO_TYPE_ATV"


def track(t, album=None, album_thumb=""):
    if not t or not t.get("videoId"):
        return None
    # Si es un videoclip y existe la versión canción (audio del álbum), usamos la canción
    cp = t.get("counterpart")
    if cp and cp.get("videoId") and t.get("videoType") != ATV and cp.get("videoType") in (ATV, None):
        t = {**t, **{k: v for k, v in cp.items() if v}, "videoType": ATV}
    name, aid = artists_of(t)
    if not name:
        # Sin artista en la ficha: usamos el autor/canal, o los artistas del álbum, antes de dejarla vacía
        au = t.get("author") or t.get("artist")
        if isinstance(au, str):
            name = au
        elif isinstance(au, (list, dict)):
            name, aid = artists_of({"artists": au})
        if not name and album:
            name, aid2 = artists_of({"artists": album.get("artists") or []})
            aid = aid or aid2
    name = re.sub(r"\s*-\s*Topic$", "", name or "", flags=re.I).strip()
    alb = t.get("album") or {}
    if isinstance(alb, str):
        alb = {"name": alb}
    return {
        "id": t["videoId"],
        "title": t.get("title", ""),
        "artist": name,
        "artistId": aid,
        "album": (album or {}).get("title") or alb.get("name", ""),
        "albumId": (album or {}).get("browseId") or alb.get("id"),
        "duration": secs(t),
        "thumb": thumb(t) or album_thumb,
        "explicit": bool(t.get("isExplicit")),
        "liked": t.get("likeStatus") == "LIKE",
        "video": bool(t.get("videoType")) and t.get("videoType") != ATV,
    }


def tracks(lst, **kw):
    out = [x for x in (track(t, **kw) for t in (lst or [])) if x]
    named = [x for x in out if x.get("artist")]
    return named if named else out   # búsquedas y recomendaciones: fuera las que no traen artista


def prefer_songs(lst, keep=4):
    """Quita videos (subidas de usuarios, videoclips sin versión canción) cuando hay suficientes canciones reales.
    Las que no traen artista se descartan si quedan otras que sí lo traen."""
    named = [t for t in lst if t.get("artist")]
    if named:
        lst = named
    real = [t for t in lst if not t.get("video")]
    return real if len(real) >= keep else lst


TYPE_ES = {"Album": "Álbum", "Single": "Sencillo", "EP": "EP", "Playlist": "Playlist", "Song": "Canción", "Video": "Video", "Artist": "Artista"}


def subs_es(s):
    if not s:
        return ""
    s = str(s).replace(" subscribers", "").replace(" subscriber", "")
    return f"{s} suscriptores"


def card(it, kind):
    """Álbum / artista / playlist en formato de tarjeta."""
    if kind == "artist":
        arts = it.get("artists") or []
        first = arts[0] if arts and isinstance(arts[0], dict) else {}
        aid = it.get("browseId") or it.get("channelId") or first.get("id")
        name = it.get("artist") or it.get("title") or first.get("name") or ""
        return {"kind": "artist", "id": aid, "title": name, "sub": subs_es(it.get("subscribers")) or "Artista", "thumb": thumb(it)}
    if kind == "album":
        name, _ = artists_of(it)
        return {"kind": "album", "id": it.get("browseId"), "title": it.get("title", ""),
                "sub": " · ".join(x for x in [TYPE_ES.get(it.get("type"), it.get("type")) or "Álbum", name, str(it.get("year") or "")] if x), "thumb": thumb(it)}
    if kind == "playlist":
        return {"kind": "playlist", "id": it.get("browseId") or it.get("playlistId"), "title": it.get("title", ""),
                "sub": " · ".join(x for x in [it.get("author") if isinstance(it.get("author"), str) else (artists_of({"artists": it.get("author") or []})[0]),
                                               str(it.get("itemCount") or it.get("count") or "")] if x), "thumb": thumb(it)}
    return None


# ----------------------------------------------------------------- comandos
def c_appupd(a):
    """Última versión publicada de ONX. Respaldo de la revisión de la app: primero la API de GitHub y, si está limitada o
    falla, la página pública de «releases» (sin límite de peticiones)."""
    import requests
    repo = a.get("repo") or "BryanZzzz1/ONX"
    osn = a.get("os")
    win = osn == "windows"
    pat = r"windows-app\.exe$" if win else (r"linux-app$" if osn == "linux" else r"android.*\.apk$")
    what = "windows-app\\.exe" if win else ("linux-app" if osn == "linux" else r"android[^\"]*\.apk")
    h = {"User-Agent": "ONX-updater", "Accept": "application/vnd.github+json"}
    try:
        r = requests.get(f"https://api.github.com/repos/{repo}/releases?per_page=10", headers=h, timeout=10)
        if r.status_code == 200:
            for j in r.json():   # la más nueva que SÍ trae el archivo de este sistema
                if j.get("draft") or j.get("prerelease"):
                    continue
                ap = next((x for x in j.get("assets", []) if re.search(pat, x.get("name", ""), re.I)), None)
                if ap:
                    sh = next((x for x in j.get("assets", []) if x.get("name") == ap["name"] + ".sha256"), None)
                    return {"tag": j.get("tag_name") or "", "url": ap["browser_download_url"], "sha": sh["browser_download_url"] if sh else "",
                            "notes": j.get("body") or "", "via": "api"}
    except Exception as e:  # noqa: BLE001
        log(f"appupd api: {str(e)[:120]}")
    r = requests.get(f"https://github.com/{repo}/releases/latest", headers={"User-Agent": "ONX-updater"}, timeout=10, allow_redirects=True)
    m = re.search(r"/releases/tag/([^/?#]+)", r.url)
    if not m:
        raise UserError("No se pudo consultar las versiones publicadas.")
    tag = m.group(1)
    page = requests.get(f"https://github.com/{repo}/releases/expanded_assets/{tag}", headers={"User-Agent": "ONX-updater"}, timeout=10).text
    ap = re.search(r'href="(/' + re.escape(repo) + r'/releases/download/[^"]*' + what + r')"', page, re.I)
    if not ap:
        raise UserError("La versión publicada no trae " + ("la actualización de Windows." if win else ("la actualización de Linux." if osn == "linux" else "APK de Android.")))
    sh = re.search(r'href="(' + re.escape(ap.group(1)) + r'\.sha256)"', page)
    return {"tag": tag, "url": "https://github.com" + ap.group(1), "sha": ("https://github.com" + sh.group(1)) if sh else "", "notes": "", "via": "web"}


_WINUPD = {"state": "idle", "pct": 0, "err": ""}
_UPD_BASE = "https://github.com/BryanZzzz1/ONX/releases/download/"


def c_winupd_state(a):
    return dict(_WINUPD)


def c_winupd(a):
    """Descarga la actualización de Windows (solo ONX.exe, unos 8 MB) de las versiones publicadas de ONX, comprueba su huella
    SHA-256 y la deja junto al programa como ONX.exe.new. Nada se instala aquí: lo hace el programa al reiniciar."""
    import hashlib
    import requests
    url, shau, dest = a.get("url") or "", a.get("sha_url") or "", a.get("dest") or ""
    lin = url.endswith("linux-app")
    if not (url.startswith(_UPD_BASE) and shau.startswith(_UPD_BASE) and (url.endswith("windows-app.exe") or lin) and shau == url + ".sha256"):
        raise UserError("Dirección de actualización no válida.")
    if os.path.basename(dest) != ("onx.new" if lin else "ONX.exe.new"):
        raise UserError("Destino de actualización no válido.")
    _WINUPD.update(state="download", pct=0, err="")
    part = dest + ".part"
    try:
        hdr = {"User-Agent": "ONX-updater"}
        want = requests.get(shau, headers=hdr, timeout=20).text.strip().split()[0].lower()
        if not re.fullmatch(r"[0-9a-f]{64}", want):
            raise UserError("La actualización no trae huella de verificación.")
        h = hashlib.sha256()
        with requests.get(url, headers=hdr, stream=True, timeout=30) as r:
            r.raise_for_status()
            total, got = int(r.headers.get("content-length") or 0), 0
            with open(part, "wb") as f:
                for chunk in r.iter_content(262144):
                    f.write(chunk)
                    h.update(chunk)
                    got += len(chunk)
                    if total:
                        _WINUPD["pct"] = min(99, got * 100 // total)
        if h.hexdigest() != want:
            raise UserError("La descarga no coincide con su huella de verificación; no se instalará.")
        with open(part, "rb") as f:
            head = f.read(2)
        if head != (b"\x7f" + b"E" if lin else b"MZ") or os.path.getsize(part) < 2_000_000:
            raise UserError("El archivo descargado no es válido.")
        os.replace(part, dest)
        _WINUPD.update(state="ready", pct=100)
        return {"ok": True, "sha": want}
    except Exception as e:  # noqa: BLE001
        try:
            os.remove(part)
        except OSError:
            pass
        _WINUPD.update(state="error", err=str(e)[:160])
        raise


def c_status(a):
    yt()
    has = False
    try:
        ck = cookie_header(COOKIES) if COOKIES and os.path.isfile(COOKIES) else ""
        has = "__Secure-3PAPISID" in ck or "SAPISID" in ck
    except Exception:  # noqa: BLE001
        pass
    return {"auth": _yt_auth, "cookies": has, "err": "" if _yt_auth else _yt_auth_err}


def _album_songs(y, albums, ok):
    """Canciones de sencillos/álbumes que YouTube Music no lista en «Canciones» (suele pasar con los sencillos: sale
    como álbum «Iris (con X)»). `ok(álbum)` decide qué álbumes valen la pena; se abren como máximo 2."""
    out = []
    for al in albums:
        if len(out) >= 2 or not ok(al):
            continue
        try:
            d = y.get_album(al.get("browseId"))
        except Exception:  # noqa: BLE001
            continue
        out.extend(tracks(d.get("tracks"), album={"title": d.get("title"), "browseId": al.get("browseId"), "artists": d.get("artists") or al.get("artists")},
                          album_thumb=thumb(d) or thumb(al)))
    return out


def c_search(a):
    q = (a.get("q") or "").strip()
    if not q:
        return {"top": None, "songs": [], "albums": [], "artists": [], "playlists": []}
    y = yt()
    flt = a.get("filter")
    if flt in ("songs", "albums", "artists", "playlists"):
        res = y.search(q, filter="community_playlists" if flt == "playlists" else flt, limit=40)
        out = {"songs": [], "albums": [], "artists": [], "playlists": []}
        if flt == "songs":
            out["songs"] = prefer_songs(tracks(res))
        else:
            out[flt] = [c for c in (card(r, flt[:-1]) for r in res) if c and c["id"]]
        return out
    mixed = y.search(q, limit=20)
    songs = prefer_songs(tracks(y.search(q, filter="songs", limit=20)))
    # Sencillos/álbumes cuyo título y artista están en la búsqueda: sus canciones van primero
    qw = set(_na(q).split())

    def _alb_ok(al):
        tw = set(_na(re.sub(r"[\(\[].*?[\)\]]", " ", al.get("title") or "")).split())
        aw = set(_na(artists_of(al)[0]).split())
        return bool(tw) and tw <= qw and bool(aw) and aw <= qw
    extra = [x for x in _album_songs(y, [r for r in mixed if r.get("resultType") == "album"][:3], _alb_ok) if x["id"] not in {s["id"] for s in songs}]
    songs = extra + songs
    out = {"top": None, "songs": songs, "albums": [], "artists": [], "playlists": []}
    for r in mixed:
        rt = r.get("resultType")
        cat = r.get("category")
        c = None
        if rt == "artist":
            c = card(r, "artist")
            out["artists"].append(c)
        elif rt == "album":
            c = card(r, "album")
            out["albums"].append(c)
        elif rt == "playlist":
            c = card(r, "playlist")
            out["playlists"].append(c)
        elif rt in ("song", "video") and cat == "Top result":
            c = track(r)
            if c:
                c["kind"] = "song"
        if cat in ("Top result", "Resultado principal", "Mejor resultado") and out["top"] is None and c and c.get("id"):
            out["top"] = c
    # Si el resultado principal es un videoclip, preferimos la canción equivalente
    top = out["top"]
    if top and top.get("kind") == "song" and top.get("video") and songs:
        norm = lambda x: re.sub(r"[\(\[].*?[\)\]]|official|video|oficial|audio|\W", "", (x or "").lower())
        same = next((sg for sg in songs if norm(sg["title"]) == norm(top["title"])), None)
        if same:
            out["top"] = dict(same, kind="song")
    if out["top"] is None and songs:
        out["top"] = dict(songs[0], kind="song")
    for k in ("albums", "artists", "playlists"):
        out[k] = [c for c in out[k] if c and c.get("id")][:12]
    return out


def need_id(a):
    if not a.get("id"):
        raise UserError("No se encontró el identificador. Abre el elemento desde otra parte (por ejemplo, desde el nombre del artista en una canción).")


def c_artist(a):
    need_id(a)
    y = yt()
    r = y.get_artist(a["id"])
    songs = tracks((r.get("songs") or {}).get("results"))
    def cards(key, kind):
        return [c for c in (card(x, kind) for x in ((r.get(key) or {}).get("results") or [])) if c and c["id"]]
    return {
        "name": r.get("name", ""), "thumb": thumb(r), "description": (r.get("description") or "")[:600],
        "subscribers": subs_es(r.get("subscribers")).replace(" suscriptores", ""), "songs": songs,
        "songsPlaylist": (r.get("songs") or {}).get("browseId"),
        "radioId": r.get("radioId") or r.get("shuffleId"),
        "albums": cards("albums", "album"), "singles": cards("singles", "album"),
        "related": cards("related", "artist"),
    }


def c_album(a):
    need_id(a)
    y = yt()
    r = y.get_album(a["id"])
    al_thumb = thumb(r)
    name, aid = artists_of(r)
    tr = tracks(r.get("tracks"), album={"title": r.get("title"), "browseId": a["id"]}, album_thumb=al_thumb)
    for t in tr:
        t["thumb"] = t["thumb"] or al_thumb
        if not t["artist"]:
            t["artist"], t["artistId"] = name, aid
    return {"kind": "album", "title": r.get("title", ""), "thumb": al_thumb, "artist": name, "artistId": aid,
            "sub": " · ".join(x for x in [TYPE_ES.get(r.get("type"), r.get("type")) or "Álbum", name, str(r.get("year") or "")] if x),
            "year": r.get("year"),
            "playlistId": r.get("audioPlaylistId"), "tracks": tr}


def c_playlist(a):
    need_id(a)
    y = yt()
    pid = a["id"]
    if pid.startswith("VL"):
        pid = pid[2:]
    try:
        r = y.get_playlist(pid, limit=a.get("limit", 300))
    except Exception as e:  # noqa: BLE001
        if any(k in str(e) for k in ("HTTPSConnectionPool", "Max retries", "ProxyError", "NameResolution", "timed out")):
            raise
        return _playlist_ydl(pid, e)   # listas de videos normales de YouTube: YouTube Music no las abre
    author = r.get("author")
    if isinstance(author, dict):
        author = author.get("name")
    return {"kind": "playlist", "title": r.get("title", ""), "thumb": thumb(r), "artist": author or "",
            "sub": " · ".join(x for x in ["Playlist", author or "", f"{r.get('trackCount') or len(r.get('tracks') or [])} canciones"] if x),
            "playlistId": pid, "tracks": tracks(r.get("tracks"))}


def _playlist_ydl(pid, err):
    """Respaldo: lee la playlist como lista de YouTube normal (videos de cualquier usuario)."""
    try:
        r = _ydl_inproc("https://www.youtube.com/playlist?list=" + pid,
                        {"extract_flat": "in_playlist", "playlistend": 500, "ignoreerrors": True}, 90)
    except Exception as e:  # noqa: BLE001
        log(f"playlist {pid}: {err} / {e}")
        raise UserError("No pude abrir esa playlist. Puede ser privada o estar borrada.") from e
    out = []
    for e in (r.get("entries") or []):
        if not e or not e.get("id") or len(str(e["id"])) != 11:
            continue
        t = e.get("title") or ""
        if t in ("[Private video]", "[Deleted video]"):
            continue
        out.append({"id": e["id"], "title": t, "artist": re.sub(r"\s*-\s*Topic$", "", e.get("uploader") or e.get("channel") or ""),
                    "artistId": e.get("channel_id") or None, "album": "", "albumId": None,
                    "duration": int(e.get("duration") or 0), "thumb": f"https://i.ytimg.com/vi/{e['id']}/hqdefault.jpg",
                    "explicit": False, "liked": False, "video": False})
    if not out:
        raise UserError("Esa playlist no tiene canciones disponibles (puede ser privada).")
    author = r.get("uploader") or r.get("channel") or ""
    return {"kind": "playlist", "title": r.get("title") or "Playlist", "thumb": out[0]["thumb"], "artist": author,
            "sub": " · ".join(x for x in ["Playlist", author, f"{len(out)} canciones"] if x),
            "playlistId": pid, "tracks": out}


def c_liked(a):
    need_auth()
    try:
        r = yt().get_liked_songs(limit=a.get("limit", 500))
    except Exception as e:  # noqa: BLE001
        if "twoColumnBrowseResultsRenderer" in str(e) or "Sign in" in str(e):
            global _yt_auth
            _yt_auth = False
            raise UserError("YouTube Music no reconoce tu sesión. Vuelve a iniciar sesión con el botón de la llave.") from e
        raise
    return {"kind": "playlist", "title": "Me gusta", "thumb": "", "artist": "", "sub": "Tus canciones favoritas",
            "playlistId": "LM", "tracks": tracks(r.get("tracks"))}


def c_library(a):
    need_auth()
    try:
        pls = yt().get_library_playlists(limit=100)
    except Exception as e:  # noqa: BLE001
        if "twoColumnBrowseResultsRenderer" in str(e) or "Sign in" in str(e):
            global _yt_auth
            _yt_auth = False
            try:
                os.remove(_ok_file())   # de verdad caducó: ya no se confía en ella
            except OSError:
                pass
            raise UserError("YouTube Music no reconoce tu sesión. Vuelve a iniciar sesión con el botón de la llave.") from e
        raise
    return {"playlists": [c for c in (card(p, "playlist") for p in pls) if c and c["id"] and c["id"] not in ("LM", "VLLM")]}


def _walk(o, key, out):
    if isinstance(o, dict):
        if key in o:
            out.append(o[key])
        for v in o.values():
            _walk(v, key, out)
    elif isinstance(o, list):
        for v in o:
            _walk(v, key, out)


def _txt(o):
    if isinstance(o, dict):
        if "simpleText" in o:
            return o["simpleText"]
        return "".join(x.get("text", "") for x in o.get("runs", []))
    return str(o or "")


def c_accounts(a):
    """Cuentas disponibles en tu sesión de Google: la personal y las de canal (creador/marca)."""
    need_auth()
    import requests
    cookie = cookie_header(COOKIES)
    ck = dict(kv.split("=", 1) for kv in cookie.split("; ") if "=" in kv)
    h = {"cookie": cookie, "authorization": _sid_authorization(ck, "https://music.youtube.com"),
         "x-goog-authuser": "0", "origin": "https://music.youtube.com", "x-origin": "https://music.youtube.com",
         "x-youtube-bootstrap-logged-in": "true",
         "user-agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"}
    body = {"context": {"client": {"clientName": "WEB_REMIX", "clientVersion": "1.20241127.01.00", "hl": "es"}}}
    cur = _acc_page()
    out, seen = [], set()
    for url in ("https://music.youtube.com/youtubei/v1/account/account_menu?prettyPrint=false",
                "https://music.youtube.com/getAccountSwitcherEndpoint"):
        try:
            if "youtubei" in url:
                resp = requests.post(url, json=body, headers=h, timeout=15)
            else:
                resp = requests.get(url, headers=h, timeout=15)
            txt = resp.text
            if txt.startswith(")]}'"):
                txt = txt[4:]
            data = json.loads(txt)
        except Exception as e:  # noqa: BLE001
            log(f"accounts {url}: {e}")
            continue
        items = []
        _walk(data, "accountItem", items)
        for it in items:
            name = _txt(it.get("accountName"))
            toks = []
            _walk(it.get("serviceEndpoint"), "supportedTokens", toks)
            page = ""
            for group in toks:
                for t in group:
                    pid = (t.get("pageIdToken") or {}).get("pageId")
                    if pid:
                        page = str(pid)
            key = page or name
            if not name or key in seen:
                continue
            seen.add(key)
            th = (it.get("accountPhoto") or {}).get("thumbnails") or []
            out.append({"name": name, "byline": _txt(it.get("accountByline")), "pageId": page,
                        "thumb": th[-1]["url"] if th else "", "current": (page == cur) if cur else not page})
        if out:
            break
    if not out:
        raise UserError("No pude leer tus cuentas de YouTube. Vuelve a iniciar sesión e inténtalo otra vez.")
    return {"accounts": out}


def c_setaccount(a):
    global _yt, _yt_mtime
    f = _acc_file()
    if not f:
        raise UserError("No hay sesión de YouTube.")
    with open(f, "w", encoding="utf-8") as fh:
        json.dump({"pageId": str(a.get("pageId") or ""), "name": a.get("name") or ""}, fh)
    _yt, _yt_mtime = None, None
    need_auth()
    return {"ok": True}


def c_libextra(a):
    """Artistas y álbumes guardados en tu biblioteca de YouTube Music."""
    need_auth()
    y = yt()
    out = {"artists": [], "albums": []}
    seen = set()
    for fn in (y.get_library_artists, y.get_library_subscriptions):
        try:
            for it in fn(limit=200) or []:
                c = card(it, "artist")
                if c and c["id"] and c["id"] not in seen:
                    seen.add(c["id"])
                    out["artists"].append(c)
        except Exception as e:  # noqa: BLE001
            log(f"libextra artistas: {e}")
    try:
        out["albums"] = [c for c in (card(x, "album") for x in (y.get_library_albums(limit=200) or [])) if c and c["id"]]
    except Exception as e:  # noqa: BLE001
        log(f"libextra albumes: {e}")
    return out


_songof = {}


def c_songof(a):
    """ID de la versión canción (YouTube Music) de un video; si no existe, el mismo ID."""
    vid = a["id"]
    if vid in _songof:
        return {"id": _songof[vid]}
    out = vid
    try:
        w = yt().get_watch_playlist(videoId=vid, limit=1)
        t = (w.get("tracks") or [{}])[0]
        if t.get("videoId") == vid and t.get("videoType") != ATV:
            cp = t.get("counterpart") or {}
            if cp.get("videoId"):
                out = cp["videoId"]
    except Exception as e:  # noqa: BLE001
        log(f"songof {vid}: {e}")
    _songof[vid] = out
    return {"id": out}


def _artistas(x):
    """Nombres de artista de un texto «A, B & C» (normalizados) para comparar si dos fichas son del mismo artista."""
    return {_na(p) for p in re.split(r",|&|\bfeat\.?|\bft\.?|\by\b|\band\b|\bx\b", x or "", flags=re.I) if _na(p)}


_MODS = re.compile(r"slowed|reverb|sped|speed|remix|live|cover|karaoke|instrumental|acoustic|nightcore|8d|mashup|version|edit|demo|en vivo|en directo", re.I)


def _as_song(tr, hint=""):
    """Si el ID compartido es de un videoclip (carátula de video, sin álbum), busca su versión canción de YouTube Music
    (la misma que sale al buscar dentro de ONX: carátula del álbum y letra). Solo acepta la misma canción: mismo título,
    mismo artista y sin variantes (remix, slowed, en vivo…) que el original no tenga. `hint` es el nombre del álbum o la
    lista que se compartió: si coincide con el álbum de una versión, esa se prefiere (y se tolera más diferencia de duración).
    Si no hay coincidencia, deja la ficha como está."""
    if not tr or not tr.get("video"):
        return tr
    try:
        base = _norm_t(tr.get("title") or "")
        mods0 = set(m.lower() for m in _MODS.findall(tr.get("title") or ""))
        h = _norm_t(hint)
        q = f"{tr.get('artist') or ''} {tr.get('title') or ''} {hint or ''}".strip()
        best, bs = None, None
        for c in tracks(yt().search(q, filter="songs", limit=10)) or []:
            if not c.get("id") or c.get("video"):
                continue
            if set(m.lower() for m in _MODS.findall(c.get("title") or "")) != mods0:
                continue
            if not (_artistas(tr.get("artist")) & _artistas(c.get("artist"))):
                continue   # otro artista (versión de otra persona): no es la misma canción
            if not base or _norm_t(c.get("title") or "") != base:
                continue
            d = abs((c.get("duration") or 0) - (tr.get("duration") or 0))
            am = bool(h) and _norm_t(c.get("album") or "") == h
            if d > (30 if am else 10):
                continue
            sc = (0 if am else 1, d)
            if bs is None or sc < bs:
                best, bs = c, sc
        return best or tr
    except Exception as e:  # noqa: BLE001
        log(f"as_song {tr.get('id')}: {e}")
    return tr


def c_trackinfo(a):
    """Ficha completa (título, artista, álbum, carátula, duración) de una canción a partir de su ID de YouTube.
    La usa la apertura de marcadores compartidos, que solo traen el ID. Si no se encuentra: {track: None}."""
    vid = a.get("id") or ""
    if not re.fullmatch(r"[\w-]{11}", vid):
        raise UserError("Canción no válida.")
    try:
        w = yt().get_watch_playlist(videoId=vid, limit=1)
        t = (w.get("tracks") or [None])[0]
        return {"track": _as_song(track(t)) if t and t.get("videoId") == vid else None}
    except Exception as e:  # noqa: BLE001
        log(f"trackinfo {vid}: {e}")
        return {"track": None}


_SHARE_API = "https://oid-marker.vercel.app/api/compartir"   # fijo: la interfaz nunca elige el servidor
_RE_ID11 = re.compile(r"[A-Za-z0-9_-]{11}")


def _share_err(r):
    try:
        msg = (r.json() or {}).get("error")
    except Exception:  # noqa: BLE001
        msg = None
    return str(msg)[:200] if msg else "El servidor de enlaces no respondió bien. Intenta de nuevo."


def c_sharecreate(a):
    """Crea un enlace para compartir (canción, búsqueda o playlist) en el servidor de OID y devuelve {codigo, url}."""
    import requests
    tipo = a.get("tipo")
    if tipo == "playlist":
        ids = [i for i in (a.get("ids") or []) if isinstance(i, str) and _RE_ID11.fullmatch(i)][:200]
        if not ids:
            raise UserError("No hay canciones de YouTube para compartir.")
        ts = a.get("ts")
        body = {"tipo": "playlist", "n": str(a.get("n") or "Playlist")[:80], "ids": ids}
        if isinstance(ts, list) and len(ts) == len(a.get("ids") or []):
            # solo los títulos de los ids que quedaron (el servidor pide uno por id)
            orig = a.get("ids") or []
            body["ts"] = [str(ts[k] or "")[:120] for k, i in enumerate(orig) if isinstance(i, str) and _RE_ID11.fullmatch(i)][:200]
            if len(body["ts"]) != len(ids):
                del body["ts"]
    elif tipo == "busqueda":
        q = str(a.get("q") or "").strip()[:100]
        if not q:
            raise UserError("No hay nada que buscar.")
        body = {"tipo": "busqueda", "q": q}
    else:
        raise UserError("No se puede compartir esto.")
    try:
        r = requests.post(_SHARE_API, json=body, timeout=15)
    except Exception:  # noqa: BLE001
        raise UserError("No hay conexión con el servidor de enlaces. Revisa tu internet.")
    if r.status_code != 200:
        raise UserError(_share_err(r))
    j = r.json() or {}
    c = j.get("codigo") or ""
    if not _RE_ID11.fullmatch(c):
        raise UserError("El servidor devolvió un enlace no válido.")
    return {"codigo": c, "url": "https://oid-marker.vercel.app/c/" + c}


def c_shareget(a):
    """Lee lo que se compartió con un código (canción, búsqueda o playlist)."""
    import requests
    c = a.get("c") or ""
    if not _RE_ID11.fullmatch(c):
        raise UserError("El código del enlace no es válido.")
    try:
        r = requests.get(_SHARE_API, params={"c": c}, timeout=15)
    except Exception:  # noqa: BLE001
        raise UserError("No hay conexión con el servidor de enlaces. Revisa tu internet.")
    if r.status_code == 404:
        raise UserError("Este enlace ya no existe (duran 30 días).")
    if r.status_code != 200:
        raise UserError(_share_err(r))
    j = r.json()
    if not isinstance(j, dict):
        raise UserError("El enlace no se pudo leer.")
    return j


def c_trackinfos(a):
    """Fichas completas (artista, carátula, álbum, duración) de varias canciones por ID: sirve para completar una playlist
    recibida, que solo trae IDs y títulos. Las que no se encuentran se omiten."""
    from concurrent.futures import ThreadPoolExecutor
    ids = []
    for i in a.get("ids") or []:
        if isinstance(i, str) and _RE_ID11.fullmatch(i) and i not in ids:
            ids.append(i)
    ids = ids[:200]
    hint = str(a.get("album") or "")[:120]

    def one(vid):
        try:
            w = yt().get_watch_playlist(videoId=vid, limit=1)
            t = (w.get("tracks") or [None])[0]
            r = _as_song(track(t), hint) if t and t.get("videoId") == vid else None
            return {**r, "src": vid} if r else None   # src: el ID que se pidió (si se cambió por la versión canción, el ID de la ficha es otro)
        except Exception as e:  # noqa: BLE001
            log(f"trackinfos {vid}: {e}")
            return None

    with ThreadPoolExecutor(max_workers=6) as ex:
        res = list(ex.map(one, ids))
    return {"tracks": [r for r in res if r]}


def c_savepng(a):
    """Guarda la imagen PNG de un marcador (escritorio). La carpeta la decide el programa, no la página. Devuelve {path}."""
    import base64
    d = a.get("dir") or ""
    if not d:
        raise UserError("No hay carpeta donde guardar.")
    name = re.sub(r"[^A-Za-z0-9_-]+", "_", str(a.get("name") or "marcador"))[:40].strip("_") or "marcador"
    b64 = a.get("b64") or ""
    if not isinstance(b64, str) or len(b64) > 6_000_000:
        raise UserError("La imagen no es válida.")
    try:
        raw = base64.b64decode(b64, validate=True)
    except Exception:  # noqa: BLE001
        raise UserError("La imagen no es válida.")
    if not raw.startswith(b"\x89PNG\r\n\x1a\n"):
        raise UserError("La imagen no es válida.")
    os.makedirs(d, exist_ok=True)
    p, n = os.path.join(d, name + ".png"), 1
    while os.path.exists(p):
        n += 1
        p = os.path.join(d, f"{name}-{n}.png")
    with open(p, "wb") as f:
        f.write(raw)
    return {"path": p}


def c_songfix(a):
    """Cuando el audio que suena no dura lo que dice la canción (otra versión): busca la que sí coincide."""
    title, artist, dur = a.get("title") or "", a.get("artist") or "", float(a.get("duration") or 0)
    bad = a.get("bad")
    try:
        res = tracks(yt().search(f"{artist} {title}".strip(), filter="songs", limit=10))
    except Exception:  # noqa: BLE001
        return {"id": ""}
    best = None
    for r in res or []:
        if not r.get("id") or r["id"] == bad:
            continue
        s = _match(title, artist, dur, "", r, maxdd=6)
        if s is not None and s >= _need(artist) and (best is None or s > best[0]):
            best = (s, r["id"])
    return {"id": best[1] if best else ""}


def c_radio(a):
    y = yt()
    r = y.get_watch_playlist(videoId=a["id"], radio=True, limit=a.get("limit", 30))
    return {"tracks": prefer_songs(tracks(r.get("tracks")), 6), "lyrics": r.get("lyrics")}


# ----------------------------------------------------------------- letras
LRC_TAG = re.compile(r"\[(\d+):(\d+(?:[.:]\d+)?)\]")


def parse_lrc(text):
    """Convierte letras LRC ([mm:ss.xx] línea) en [{t, text}] ordenadas."""
    out = []
    for raw in (text or "").splitlines():
        tags = LRC_TAG.findall(raw)
        if not tags:
            continue
        line = LRC_TAG.sub("", raw).strip()
        for m, sec in tags:
            out.append({"t": int(m) * 60 + float(sec.replace(":", ".")), "text": line})
    out.sort(key=lambda x: x["t"])
    return out


def clean_title(t):
    t = re.sub(r"\s*[\(\[](feat\.?|ft\.?|con|with|prod\.?)[^\)\]]*[\)\]]", "", t or "", flags=re.I)
    t = re.sub(r"\s*[\(\[](official|oficial|video|audio|lyrics?|letra|remaster(ed)?|hd|4k|album version|single version|radio edit|explicit|clean|visualizer)[^\)\]]*[\)\]]", "", t, flags=re.I)
    return t.strip(" -")


def lrclib(title, artist, album, duration):
    """Letras de LRCLIB; si se corta la conexión, reintenta una vez."""
    for n in range(2):
        r = _lrclib(title, artist, album, duration, n == 1)
        if r != "ERR":
            return r
        time.sleep(0.5)
    return None


def _lrclib(title, artist, album, duration, last):
    """Letras de LRCLIB (base abierta de letras sincronizadas)."""
    import requests
    s = requests.Session()
    s.headers["User-Agent"] = "ONX/2 (reproductor personal)"
    name, art = clean_title(title), (artist or "").split(",")[0].split("&")[0].strip()
    if not name or not art:
        return None
    try:
        params = {"track_name": name, "artist_name": art}
        if album:
            params["album_name"] = album
        if duration:
            params["duration"] = int(duration)
        exact = None
        r = s.get("https://lrclib.net/api/get", params=params, timeout=8)
        if r.status_code == 200:
            exact = r.json()
            if exact.get("syncedLyrics") or exact.get("instrumental"):
                return exact
        # La coincidencia exacta no trae tiempos: buscar otra versión que sí esté sincronizada
        r = s.get("https://lrclib.net/api/search", params={"track_name": name, "artist_name": art}, timeout=8)
        lst = r.json() if r.ok else []
        if not lst:
            r = s.get("https://lrclib.net/api/search", params={"q": f"{art} {name}"}, timeout=8)
            lst = r.json() if r.ok else []
        if not lst:
            return exact
        dur = float(duration or 0)
        # Preferir sincronizadas y de duración parecida (misma versión de la canción)
        lst.sort(key=lambda x: (not x.get("syncedLyrics"), (abs(float(x.get("duration") or 0) - dur) > 4) if dur else 0,
                                abs(float(x.get("duration") or 0) - dur) if dur else 0))
        return lst[0]
    except Exception as e:  # noqa: BLE001
        return None if last or not _is_net_err(str(e)) else "ERR"


def yt_lyrics(vid):
    y = yt()
    w = y.get_watch_playlist(videoId=vid, limit=1)
    browse = w.get("lyrics")
    tr = (w.get("tracks") or [{}])[0]
    ln_ = str(tr.get("length") or "")
    ref_dur = None
    if re.fullmatch(r"\d+(:\d+){1,2}", ln_):
        ref_dur = 0
        for part in ln_.split(":"):
            ref_dur = ref_dur * 60 + int(part)
    if not browse:
        return None
    try:
        r = y.get_lyrics(browse, timestamps=True)
    except Exception:
        r = y.get_lyrics(browse)
    if not r:
        return None
    lyr = r.get("lyrics") if isinstance(r, dict) else getattr(r, "lyrics", None)
    src = (r.get("source") if isinstance(r, dict) else getattr(r, "source", "")) or ""
    has_ts = r.get("hasTimestamps") if isinstance(r, dict) else getattr(r, "hasTimestamps", False)
    if has_ts and isinstance(lyr, list):
        lines = []
        for ln in lyr:
            text = ln.get("text") if isinstance(ln, dict) else getattr(ln, "text", "")
            start = ln.get("start_time") if isinstance(ln, dict) else getattr(ln, "start_time", 0)
            lines.append({"t": (start or 0) / 1000.0, "text": text or ""})
        return {"lines": lines, "text": "", "synced": True, "source": src.replace("Source: ", ""), "dur": ref_dur}
    return {"lines": [], "text": lyr or "", "synced": False, "source": src.replace("Source: ", "")}


def _local_meta(a):
    """Limpia título/artista de archivos descargados: «Artista - Canción (Official Audio)», «Canal - Topic»…"""
    title, artist = a.get("title") or "", re.sub(r"\s*-\s*Topic$", "", a.get("artist") or "", flags=re.I).strip()
    m = re.match(r"^(.+?)\s+[-–—]\s+(.+)$", title)
    if m and (not artist or m.group(1).lower().startswith(artist.lower()[:6]) or artist.lower().startswith(m.group(1).lower()[:6])):
        artist = artist or m.group(1)
        title = m.group(2)
    elif m and not artist:
        artist, title = m.group(1), m.group(2)
    return clean_title(title), artist


def _find_song_id(title, artist, duration):
    """Busca en YouTube Music la canción de un archivo local (para usar su letra con tiempos)."""
    try:
        res = yt().search(f"{artist} {title}", filter="songs", limit=5)
    except Exception:  # noqa: BLE001
        return None
    norm = lambda x: re.sub(r"\W", "", clean_title(x or "").lower())
    for r in res or []:
        if not r.get("videoId"):
            continue
        ok_t = norm(r.get("title")) == norm(title) or norm(title) in norm(r.get("title"))
        ok_d = not duration or not r.get("duration_seconds") or abs(r["duration_seconds"] - float(duration)) <= 6
        if ok_t and ok_d:
            return r["videoId"]
    return None


def c_lyrics(a):
    """Orden: YT Music sincronizada → LRCLIB sincronizada → YT Music texto → LRCLIB texto."""
    if a.get("local") or not a.get("id"):
        t, ar = _local_meta(a)
        a = dict(a, title=t, artist=ar, album=None if a.get("local") else a.get("album"))
    yt_res = None
    if a.get("id"):
        try:
            yt_res = yt_lyrics(a["id"])
        except Exception:
            yt_res = None
    if yt_res and yt_res["synced"]:
        return yt_res
    lr = lrclib(a.get("title"), a.get("artist"), a.get("album"), a.get("duration"))
    if not (lr and (lr.get("syncedLyrics") or lr.get("instrumental"))) and not a.get("id") and a.get("title") and a.get("artist"):
        # Archivo local sin letra con tiempos en LRCLIB: probar con la canción de YouTube Music
        sid = _find_song_id(a["title"], a["artist"], a.get("duration"))
        log(f"letra local «{a['artist']} - {a['title']}»: canción YT Music {sid}")
        if sid:
            try:
                yt_res = yt_lyrics(sid)
            except Exception:  # noqa: BLE001
                yt_res = None
            if yt_res and yt_res["synced"]:
                return yt_res
    if lr and lr.get("instrumental"):
        return {"lines": [], "text": "", "synced": False, "instrumental": True, "source": "LRCLIB"}
    if lr and lr.get("syncedLyrics"):
        return {"lines": parse_lrc(lr["syncedLyrics"]), "text": "", "synced": True, "source": "LRCLIB", "dur": lr.get("duration")}
    if yt_res and yt_res["text"]:
        return yt_res
    if lr and lr.get("plainLyrics"):
        return {"lines": [], "text": lr["plainLyrics"], "synced": False, "source": "LRCLIB"}
    return {"lines": [], "text": "", "synced": False, "source": ""}


def c_rate(a):
    need_auth()
    from ytmusicapi.models.content.enums import LikeStatus
    yt().rate_song(a["id"], LikeStatus.LIKE if a.get("like") else LikeStatus.INDIFFERENT)
    return {"liked": bool(a.get("like"))}


_ytdlp_ready = threading.Event()


def _warm():
    """Precarga yt-dlp en segundo plano para que la primera canción arranque rápido."""
    try:
        import yt_dlp  # noqa: F401
    except Exception:
        pass
    _ytdlp_ready.set()


def _drop_empty(out):
    """Borra archivos vacíos de intentos anteriores: si no, yt-dlp los da por «ya descargados» y el reproductor recibe 0 bytes."""
    import glob
    for f in glob.glob(glob.escape(out).replace("%(ext)s", "*")) if "%(ext)s" in out else glob.glob(glob.escape(out)):
        try:
            if os.path.isfile(f) and os.path.getsize(f) < 4096 and not f.endswith((".part", ".ytdl")):
                os.remove(f)
        except OSError:
            pass


def c_fetch(a):
    """Baja el audio de una canción a la caché. args: url, out (plantilla con %(ext)s)."""
    import shutil
    import tempfile
    import yt_dlp
    url, out = a["url"], a["out"]
    _drop_empty(out)
    mv = re.search(r"[?&]v=([\w-]{11})(?:&|$)", url)
    if mv:   # motor propio: ~0,1 s para resolver y la descarga por tramos; si falla, sigue yt-dlp como antes
        try:
            q = a.get("q") if a.get("q") in _FMT else "normal"
            direct, hdrs, ext, _t = _resolve(mv.group(1), url, q, ytdlp=False)
            dest = out.replace("%(ext)s", ext)
            _ytx_download(direct, hdrs, dest)
            return {"path": dest}
        except Exception as e:  # noqa: BLE001
            log(f"fetch propio falló, se usa yt-dlp: {str(e)[:120]}")
    opts = {
        "quiet": True, "no_warnings": True, "noprogress": True, "noplaylist": True,
        "format": _FMT.get(a.get("q"), _FMT["normal"]),
        "outtmpl": out, "retries": 3, "fragment_retries": 3, "concurrent_fragment_downloads": 4,
        "cachedir": os.path.join(os.path.dirname(COOKIES) if COOKIES else tempfile.gettempdir(), "ytdlp_cache"),
        "updatetime": False,
    }
    if os.environ.get("ONX_QJS"):
        opts["js_runtimes"] = {"quickjs": {"path": os.environ["ONX_QJS"]}}
    tmp_cookies = None
    if COOKIES and os.path.isfile(COOKIES):
        # Copia propia por pedido: yt-dlp reescribe el archivo y puede haber varias descargas a la vez
        fd, tmp_cookies = tempfile.mkstemp(prefix="onx_ck_", suffix=".txt")
        os.close(fd)
        shutil.copyfile(COOKIES, tmp_cookies)
        opts["cookiefile"] = tmp_cookies
    try:
        try:
            with yt_dlp.YoutubeDL(opts) as ydl:
                info = ydl.extract_info(url, download=True)
                path = info.get("requested_downloads", [{}])[0].get("filepath") or ydl.prepare_filename(info)
        except Exception as e0:  # noqa: BLE001
            m0 = str(e0)
            if not (_BOT_RE.search(m0) or "Requested format" in m0):
                raise
            extra = {k: v for k, v in opts.items() if k not in ("format", "skip_download")}
            extra["skip_download"] = False
            info, _err = _extract_alt(url, extra, download=True)
            if info is None:
                raise e0
            path = info.get("requested_downloads", [{}])[0].get("filepath")
    except Exception as e:  # noqa: BLE001
        msg = str(e)
        raise UserError(re.sub(r"\x1b\[[0-9;]*m", "", msg)) from e
    finally:
        if tmp_cookies:
            try:
                os.remove(tmp_cookies)
            except OSError:
                pass
    try:
        if not path or os.path.getsize(path) < 4096:
            if path:
                os.remove(path)
            raise UserError("La descarga quedó vacía. Reintenta.")
    except OSError:
        pass
    return {"path": path}


_FMT = {"low": "139/worstaudio[ext=m4a]/worstaudio/worst", "normal": "140/bestaudio[ext=m4a]/bestaudio/best", "high": "251/bestaudio[ext=webm]/bestaudio/best"}
_BOT_RE = re.compile(r"not a bot|confirm you.re|sign in to confirm", re.I)
# Si YouTube pide verificación («no soy un bot»), se prueban otros clientes que no la exigen (formato más pesado pero suena igual)
_ALT_CLIENTS = ["android_vr", "tv_simply", "mweb", "web_safari"]


def _extract_alt(url, extra, download=False):
    """Prueba otros clientes de YouTube cuando el normal pide verificación. Devuelve (info, None) o (None, último error)."""
    import yt_dlp
    last = None
    for c in _ALT_CLIENTS:
        o, tmp = _ydl_opts({"noplaylist": True, "format": "bestaudio/best", "extractor_args": {"youtube": {"player_client": [c]}}, **extra})
        try:
            with yt_dlp.YoutubeDL(o) as y:
                return y.extract_info(url, download=download), None
        except Exception as e:  # noqa: BLE001
            last = e
        finally:
            if tmp:
                try:
                    os.remove(tmp)
                except OSError:
                    pass
    return None, last


_ucache = {}            # id -> (enlace directo, cabeceras, ext, hora): resolver una canción cuesta varios segundos, se guarda ~4 h
_ulocks = {}
_ulock_g = threading.Lock()
UTTL = 4 * 3600


# ----------------------------------------------------------------- ytx: resolución propia del audio
# Código propio de ONX (no usa ni copia ninguna librería de terceros para esto). Pide el audio a la API interna de
# YouTube (/youtubei/v1/player) haciéndose pasar por clientes que entregan enlaces directos sin cifrar y sin token:
# resolver una canción tarda ~0,1 s (yt-dlp: 4-15 s). Los clientes son datos (se pueden actualizar con un archivo
# `ytx_clients.json` en la carpeta de datos, sin reinstalar). Si algo falla, _resolve cae a yt-dlp como siempre.
_YTX_UA_WEB = "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:140.0) Gecko/20100101 Firefox/140.0"
_YTX_CLIENTS = [
    {"name": "ios_producer", "id": 92, "ver": "0.147.945",
     "ua": "com.google.ios.youtubeproducer/0.147.945 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
     "ctx": {"clientName": "IOS_PRODUCER", "clientVersion": "0.147.945", "deviceMake": "Apple", "deviceModel": "iPhone16,2",
             "osName": "iPhone", "osVersion": "18.3.2.22D82"}},
    {"name": "visionos", "id": 101, "ver": "1.02",
     "ua": "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15",
     "ctx": {"clientName": "VISIONOS", "clientVersion": "1.02", "deviceMake": "Apple", "deviceModel": "RealityDevice17,1",
             "osName": "visionOS", "osVersion": "26.5.23O471"}},
]
# itags de audio que se prefieren según la calidad (139 = AAC bajo, 140 = AAC 128k, 251 = Opus ~130k)
_YTX_ITAGS = {"low": (139, 140), "normal": (140, 251, 139), "high": (251, 140, 139)}
_ytx_lock = threading.Lock()
_ytx_vd = {"v": None, "t": 0.0, "retry": 0.0}   # visitorData anónimo (identidad de visitante) y su hora
_ytx_health = {}                                 # cliente -> {"fails": n, "until": hora}: los que fallan seguido descansan un rato
_ytx_http = None
_ulen = {}    # «id:calidad» -> duración real (s) del audio resuelto: sirve para detectar versiones equivocadas
_uitag = {}   # «id:calidad» -> itag del audio elegido (para mostrar la calidad real en la app)


def _ytx_session():
    global _ytx_http
    if _ytx_http is None:
        import requests
        _ytx_http = requests.Session()
    return _ytx_http


def _ytx_clients():
    """Perfiles de cliente: los de fábrica o los del archivo ytx_clients.json (si existe y es válido)."""
    try:
        base = os.path.dirname(COOKIES) if COOKIES else ""
        p = os.path.join(base, "ytx_clients.json") if base else ""
        if p and os.path.isfile(p):
            with open(p, encoding="utf-8") as f:
                lst = json.load(f)
            if isinstance(lst, list) and lst and all(isinstance(c, dict) and {"name", "id", "ver", "ua", "ctx"} <= set(c) for c in lst):
                return lst
    except (OSError, ValueError):
        pass
    return _YTX_CLIENTS


def _ytx_visitor(force=False):
    """visitorData anónimo: sin él varios clientes responden «no reproducible». Primero sw.js_data, si no la página."""
    now = time.time()
    with _ytx_lock:
        if _ytx_vd["v"] and not force and now - _ytx_vd["t"] < 6 * 3600:
            return _ytx_vd["v"]
        if not force and now < _ytx_vd["retry"]:
            return _ytx_vd["v"]            # fallo reciente: no insistir en cada canción
    s = _ytx_session()
    v = None
    try:
        r = s.get("https://www.youtube.com/sw.js_data", headers={"User-Agent": _YTX_UA_WEB}, timeout=5)
        if r.status_code == 200:
            v = json.loads(r.text.split("\n", 1)[1].lstrip())[0][2][0][0][13] or None
    except Exception:  # noqa: BLE001
        v = None
    if not v:
        try:
            r = s.get("https://music.youtube.com/", headers={"User-Agent": _YTX_UA_WEB, "Accept-Language": "en-US,en;q=0.8"}, timeout=8)
            m = re.search(r'"visitorData"\s*:\s*"([^"]+)"', r.text) or re.search(r'VISITOR_DATA["\\:\s]+([A-Za-z0-9%_=-]{10,})', r.text)
            v = m.group(1) if m else None
        except Exception:  # noqa: BLE001
            v = None
    with _ytx_lock:
        if v:
            _ytx_vd.update(v=v, t=time.time(), retry=0.0)
        else:
            _ytx_vd["retry"] = time.time() + 60
        return _ytx_vd["v"]


def _ytx_usable(name):
    h = _ytx_health.get(name)
    return not h or time.time() >= h.get("until", 0)


def _ytx_mark(name, ok):
    with _ytx_lock:
        if ok:
            _ytx_health.pop(name, None)
            return
        h = _ytx_health.setdefault(name, {"fails": 0, "until": 0})
        h["fails"] += 1
        if h["fails"] >= 3:   # 3 fallos seguidos: descansa 1, 2, 4… minutos (máx. 30)
            h["until"] = time.time() + min(1800, 60 * 2 ** (h["fails"] - 3))


def _ytx_player(cl, vid, vd):
    ctx = dict(cl["ctx"], hl="en", gl="US")
    if vd:
        ctx["visitorData"] = vd
    body = {"context": {"client": ctx, "request": {"useSsl": True}}, "videoId": vid, "contentCheckOk": True, "racyCheckOk": True}
    h = {"User-Agent": cl["ua"], "X-YouTube-Client-Name": str(cl["id"]), "X-YouTube-Client-Version": cl["ver"],
         "Origin": "https://www.youtube.com", "Content-Type": "application/json"}
    if vd:
        h["X-Goog-Visitor-Id"] = vd
    r = _ytx_session().post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false", json=body, headers=h, timeout=8)
    if r.status_code != 200:
        raise RuntimeError(f"HTTP {r.status_code}")
    return r.json()


def _ytx_pick(d, q):
    """Mejor formato de audio con enlace directo según la calidad pedida, o None."""
    ps = (d.get("playabilityStatus") or {}).get("status")
    if ps != "OK":
        return None, ps or "sin estado"
    fmts = [f for f in (d.get("streamingData") or {}).get("adaptiveFormats", [])
            if str(f.get("mimeType", "")).startswith("audio/") and f.get("url")]
    for itag in _YTX_ITAGS.get(q, _YTX_ITAGS["normal"]):
        for f in fmts:
            if f.get("itag") == itag:
                return f, "OK"
    return None, "sin audio directo"


def _ytx_probe(url, ua):
    """Prueba barata (1 KB) de que el enlace sirve: YouTube a veces entrega enlaces que luego dan 403."""
    r = _ytx_session().get(url, headers={"User-Agent": ua, "Range": "bytes=0-1023"}, timeout=8)
    ok = r.status_code in (200, 206) and len(r.content) > 0
    r.close()
    return ok


def _ytx_resolve(vid, q="normal"):
    """(enlace directo, cabeceras, ext, hora) o None si ningún cliente propio pudo. Nunca lanza excepción."""
    t0 = time.time()
    try:
        vd = _ytx_visitor()
        clients = [c for c in _ytx_clients() if _ytx_usable(c["name"])]
        if q == "high":
            clients.sort(key=lambda c: c["name"] != "visionos")   # Opus (251) solo lo ofrece visionOS
        why = []
        for cl in clients:
            try:
                d = _ytx_player(cl, vid, vd)
                f, st = _ytx_pick(d, q)
                if f is None:
                    # El video no se puede pedir de forma anónima o no tiene audio directo: no es culpa del cliente
                    why.append(f"{cl['name']}:{st}")
                    continue
                if not _ytx_probe(f["url"], cl["ua"]):
                    why.append(f"{cl['name']}:enlace rechazado")
                    _ytx_mark(cl["name"], False)
                    continue
                _ytx_mark(cl["name"], True)
                mt = str(f.get("mimeType", ""))
                ext = "webm" if "webm" in mt else "m4a"
                ttl = UTTL
                m = re.search(r"[?&]expire=(\d+)", f["url"])
                if m:
                    ttl = max(60, min(UTTL, int(m.group(1)) - time.time() - 600))
                _uitag[vid + ":" + q] = f.get("itag")
                try:
                    _ulen[vid + ":" + q] = float((d.get("videoDetails") or {}).get("lengthSeconds") or 0)
                except (TypeError, ValueError):
                    pass
                log(f"ytx {vid} {q} ok con {cl['name']} itag {f.get('itag')} en {time.time() - t0:.2f}s")
                return (f["url"], {"User-Agent": cl["ua"]}, ext, time.time() - (UTTL - ttl))
            except Exception as e:  # noqa: BLE001
                why.append(f"{cl['name']}:{str(e)[:60]}")
                _ytx_mark(cl["name"], False)
                if "visitor" in str(e).lower():
                    vd = _ytx_visitor(force=True)
        log(f"ytx {vid} {q} sin resultado en {time.time() - t0:.2f}s ({'; '.join(why) or 'sin clientes disponibles'}) → yt-dlp")
    except Exception as e:  # noqa: BLE001
        log(f"ytx {vid} error inesperado: {e}")
    return None


def _ytx_download(url, hdrs, dest, size=None):
    """Baja el audio a un archivo por tramos con Range (YouTube corta las peticiones largas sin Range) y comprueba el tamaño."""
    import requests
    part = dest + ".part"
    m = re.search(r"[?&]clen=(\d+)", url)
    if size is None and m:
        size = int(m.group(1))
    pos, step, stalls = 0, 4 * 1024 * 1024, 0
    try:
        with open(part, "wb") as fh:
            while size is None or pos < size:
                h = dict(hdrs, Range=f"bytes={pos}-{pos + step - 1}")
                with requests.get(url, headers=h, stream=True, timeout=20) as r:
                    if r.status_code not in (200, 206):
                        raise RuntimeError(f"HTTP {r.status_code}")
                    cr = re.match(r"bytes (\d+)-(\d+)/(\d+)", r.headers.get("Content-Range", ""))
                    if cr:
                        size = int(cr.group(3))
                    elif r.status_code == 200 and size is None:
                        size = int(r.headers.get("Content-Length") or 0) or None
                    n = 0
                    for chunk in r.iter_content(256 * 1024):
                        if chunk:
                            fh.write(chunk)
                            n += len(chunk)
                pos += n
                stalls = stalls + 1 if n == 0 else 0
                if stalls >= 3:
                    raise RuntimeError("la descarga se detuvo")
                if size is None and n == 0:
                    break
        if size is not None and pos != size:
            raise RuntimeError(f"descarga incompleta ({pos}/{size})")
        os.replace(part, dest)
    except BaseException:
        try:
            os.remove(part)
        except OSError:
            pass
        raise


def _resolve(vid, url, q="normal", ytdlp=True, force_ytdlp=False):
    """Enlace directo del audio de una canción (con caché y sin repetir el trabajo si ya se está resolviendo).
    Primero el motor propio (ytx); si no puede y ytdlp=True, yt-dlp."""
    q = q if q in _FMT else "normal"
    ck = vid + ":" + q
    hit = _ucache.get(ck)
    if hit and time.time() - hit[3] < UTTL:
        return hit
    with _ulock_g:
        lk = _ulocks.setdefault(ck, threading.Lock())
    with lk:
        hit = _ucache.get(ck)
        if hit and time.time() - hit[3] < UTTL:
            return hit
        mine = None if force_ytdlp else _ytx_resolve(vid, q)
        if mine:
            _ucache[ck] = mine
            return mine
        if not ytdlp:
            raise UserError("No se pudo resolver el audio con el motor propio.")
        import yt_dlp
        o, tmp = _ydl_opts({"noplaylist": True, "format": _FMT[q]})
        try:
            with yt_dlp.YoutubeDL(o) as y:
                info = y.extract_info(url, download=False)
        except Exception as e:  # noqa: BLE001
            msg = re.sub(r"\[[0-9;]*m", "", str(e))
            info = None
            if _BOT_RE.search(msg) or "Requested format" in msg:
                info, _err = _extract_alt(url, {"skip_download": True})
            if info is None:
                raise UserError(msg) from e
        finally:
            if tmp:
                try:
                    os.remove(tmp)
                except OSError:
                    pass
        f = info
        if not f.get("url") and info.get("requested_formats"):
            f = info["requested_formats"][0]
        direct = f.get("url")
        if not direct:
            raise UserError("No se encontró el audio de esta canción.")
        hdrs = dict(f.get("http_headers") or info.get("http_headers") or {})
        res = (direct, hdrs, f.get("ext") or "m4a", time.time())
        _uitag[ck] = int(f["format_id"]) if str(f.get("format_id", "")).isdigit() else None
        _ulen[ck] = float(info.get("duration") or 0)
        _ucache[ck] = res
        if len(_ucache) > 300:
            for k in sorted(_ucache, key=lambda k: _ucache[k][3])[:100]:
                _ucache.pop(k, None)
        return res


def c_apre(a):
    """Resuelve por adelantado (sin descargar) para que la canción suene al instante cuando se elija."""
    vid = a["id"]
    _resolve(vid, f"https://music.youtube.com/watch?v={vid}", a.get("q") or "normal")
    return {}


def _media_ok(direct, hdrs):
    """Pide el primer tramo igual que lo haría el reproductor (por el proxy) y comprueba que llegue audio de verdad."""
    h = dict(hdrs or {})
    h.pop("Accept-Encoding", None)
    if "googlevideo.com" in direct and "clen=" in direct:
        u = direct + ("&" if "?" in direct else "?") + "range=0-65535"
    else:
        u = direct
        h["Range"] = "bytes=0-65535"
    try:
        r = _http_get(u, h)
    except Exception as e:  # noqa: BLE001
        return False, str(e)[:80]
    try:
        if r.status_code not in (200, 206):
            return False, f"HTTP {r.status_code}"
        data = b""
        for ch in r.iter_content(65536):
            data += ch
            if len(data) >= 16384:
                break
    except Exception as e:  # noqa: BLE001
        return False, str(e)[:80]
    finally:
        r.close()
    if len(data) < 8000:
        return False, "respuesta vacía"
    if data[4:8] == b"ftyp" or data[:4] == b"\x1aE\xdf\xa3" or data[:3] == b"ID3" or data[:4] in (b"OggS", b"fLaC") or data[:2] in (b"\xff\xfb", b"\xff\xf3"):
        return True, ""
    return False, "no es audio"


def _check_one(vid, q):
    """(ok, motivo, duración real): resuelve con el motor propio y, si no sirve de verdad, con yt-dlp."""
    last = "sin resolver"
    for force in (False, True):
        try:
            _ucache.pop(vid + ":" + q, None)
            direct, hdrs, _ext, _t = _resolve(vid, f"https://music.youtube.com/watch?v={vid}", q, force_ytdlp=force)
        except Exception as e:  # noqa: BLE001
            last = str(e)[:100]
            if any(k in last for k in ("HTTPSConnectionPool", "Max retries", "NameResolution", "timed out")):
                raise
            continue
        ok, why = _media_ok(direct, hdrs)
        if ok:
            return True, "", _ulen.get(vid + ":" + q) or 0
        last = why
    _ucache.pop(vid + ":" + q, None)
    return False, last, 0


def c_check(a):
    """¿Esta canción suena de verdad en este equipo? Si no, busca otra versión que sí. args: id, title, artist, duration.
    Devuelve {ok, id, replaced, track?, why}."""
    vid, q = a.get("id") or "", a.get("q") if a.get("q") in _FMT else "normal"
    title, artist, dur = a.get("title") or "", a.get("artist") or "", float(a.get("duration") or 0)
    why = "sin id"
    if re.fullmatch(r"[\w-]{11}", vid):
        ok, why, real = _check_one(vid, q)
        if ok and not (dur and real and abs(real - dur) > 12):
            return {"ok": True, "id": vid, "replaced": False}
        if ok:
            why = f"dura {int(real)} s y se esperaba {int(dur)} s"
    # otra versión: búsqueda de canciones parecidas (mismo título, duración cercana)
    if not title:
        return {"ok": False, "why": why}
    cands = []
    for qq in (f"{artist.split(',')[0].strip()} {title}".strip(), title):
        try:
            res = tracks(yt().search(qq, filter="songs", limit=8))
        except Exception as e:  # noqa: BLE001
            if any(k in str(e) for k in ("HTTPSConnectionPool", "Max retries", "NameResolution", "timed out")):
                raise
            res = []
        for t in res:
            if t["id"] == vid or any(c["id"] == t["id"] for c in cands):
                continue
            s = _match(title, artist, dur, "", t, maxdd=10)   # mismo artista y misma versión: así no entran covers
            if s is not None and s >= _need(artist):
                cands.append(dict(t, _s=s))
        if len(cands) >= 3:
            break
    cands.sort(key=lambda t: -t["_s"])
    for t in cands[:4]:
        ok, w2, _real = _check_one(t["id"], q)
        if ok:
            t.pop("_s", None)
            return {"ok": True, "id": t["id"], "replaced": True, "track": t}
    return {"ok": False, "why": why}


_altcache = {}   # id del video -> id de la versión canción que sí dura lo esperado («» = no hay)


def c_aplay(a):
    """Arranque rápido de una canción: devuelve el enlace directo (a través del proxy local) y deja una descarga
    en segundo plano que llena la caché para la próxima vez. args: id, out (plantilla), q, y opcionalmente
    title/artist/duration: si el audio resuelto no dura lo que dice la lista (video en vez de canción), se busca la versión
    canción y se usa esa antes de empezar a sonar."""
    vid, out = a["id"], a["out"]
    q = a.get("q") if a.get("q") in _FMT else "normal"
    used = vid
    fresh = bool(a.get("fresh"))
    if fresh:   # reintento tras un fallo: se descarta lo guardado y se resuelve con yt-dlp (otro camino)
        _ucache.pop(vid + ":" + q, None)
    direct, hdrs, ext, _t = _resolve(vid, f"https://music.youtube.com/watch?v={vid}", q, force_ytdlp=fresh)
    exp, real = float(a.get("duration") or 0), _ulen.get(vid + ":" + q) or 0
    if exp and real and abs(real - exp) > 12 and a.get("title"):
        if vid not in _altcache:
            try:
                _altcache[vid] = c_songfix({"title": a["title"], "artist": a.get("artist") or "", "duration": exp, "bad": vid}).get("id") or ""
            except Exception as e:  # noqa: BLE001
                log(f"aplay versión {vid}: {e}")
                _altcache[vid] = ""
        alt = _altcache.get(vid)
        if alt:
            try:
                d2 = _resolve(alt, f"https://music.youtube.com/watch?v={alt}", q)
                log(f"aplay {vid}: dura {real:.0f}s y se esperaba {exp:.0f}s → versión canción {alt}")
                direct, hdrs, ext, _t = d2
                used = alt
            except Exception as e:  # noqa: BLE001
                log(f"aplay versión {alt}: {e}")
    dest = out.replace("%(ext)s", ext)
    if not _proxy_port:
        _start_proxy()

    ck = used + ":" + q

    def bg():
        try:
            _ytx_download(direct, hdrs, dest)
        except Exception as e:  # noqa: BLE001
            log("aplay cache: " + str(e))
            _ucache.pop(ck, None)
    threading.Thread(target=bg, daemon=True).start()
    return {"url": _register(direct, hdrs), "itag": _uitag.get(ck), "id": used}

# ----------------------------------------------------------------- videos de YouTube
import secrets
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

_streams = {}        # clave -> (url, headers): solo se sirven URLs registradas por el propio motor
_proxy_port = 0
_PROXY_KEY = secrets.token_hex(8)


class _Proxy(BaseHTTPRequestHandler):
    """Reenvía video/audio de YouTube (o un archivo de la caché) al reproductor de ONX.
    Soporta Range y listas HLS (.m3u8), cuyas URLs internas se reescriben para pasar también por aquí."""
    protocol_version = "HTTP/1.1"

    def log_message(self, *a):
        pass

    def _send_err(self, code, msg=""):
        body = msg.encode()
        self.send_response(code)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Access-Control-Allow-Origin", "*")
        self.end_headers()
        self.wfile.write(body)

    def _file(self, path, head):
        try:
            size = os.path.getsize(path)
        except OSError:
            return self._send_err(404)
        start, end = 0, size - 1
        rng = self.headers.get("Range")
        m = re.match(r"bytes=(\d*)-(\d*)", rng or "")
        if m and (m.group(1) or m.group(2)):
            if m.group(1):
                start = int(m.group(1))
                end = min(int(m.group(2)), size - 1) if m.group(2) else size - 1
            else:
                start = max(0, size - int(m.group(2)))
            if start >= size:
                self.send_response(416)
                self.send_header("Content-Range", f"bytes */{size}")
                self.send_header("Content-Length", "0")
                self.end_headers()
                return
            self.send_response(206)
            self.send_header("Content-Range", f"bytes {start}-{end}/{size}")
        else:
            self.send_response(200)
        ext = os.path.splitext(path)[1].lower()
        self.send_header("Content-Type", {".mp4": "video/mp4", ".m4a": "audio/mp4", ".webm": "video/webm"}.get(ext, "application/octet-stream"))
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Length", str(end - start + 1))
        self.send_header("Access-Control-Allow-Origin", "*")
        self.end_headers()
        if head:
            return
        try:
            with open(path, "rb") as f:
                f.seek(start)
                left = end - start + 1
                while left > 0:
                    chunk = f.read(min(256 * 1024, left))
                    if not chunk:
                        break
                    self.wfile.write(chunk)
                    left -= len(chunk)
        except (BrokenPipeError, ConnectionResetError, OSError):
            pass

    def _forward(self, head=False):
        parts = self.path.split("/")
        if len(parts) < 4 or parts[1] != _PROXY_KEY or parts[2] not in _streams:
            return self._send_err(404)
        url, headers = _streams[parts[2]]
        if url.startswith("file:"):
            return self._file(url[5:], head)
        h = dict(headers or {})
        h.pop("Accept-Encoding", None)
        if ("googlevideo.com" in url or os.environ.get("ONX_TEST_CHUNK")) and "clen=" in url and "/hls_" not in url and "manifest" not in url:
            return self._chunked(parts[2], url, h, head)
        if self.headers.get("Range"):
            h["Range"] = self.headers["Range"]
        try:
            r = _http_get(url, h)
        except Exception as e:  # noqa: BLE001
            _stat[parts[2]] = f"red: {e}"
            log(f"proxy {parts[2]} error de red: {e}")
            return self._send_err(502, str(e))
        if r.status_code >= 400:
            log(f"proxy {parts[2]} -> {r.status_code} {url[:80]}")
        _stat[parts[2]] = r.status_code
        ctype = r.headers.get("Content-Type", "")
        is_m3u8 = "mpegurl" in ctype.lower() or url.split("?")[0].endswith(".m3u8") or "/hls_playlist/" in url or "/hls_variant/" in url
        if is_m3u8 and r.status_code < 400:
            text = r.text
            r.close()
            body = _rewrite_m3u8(text, r.url or url, headers).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/vnd.apple.mpegurl")
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Access-Control-Allow-Origin", "*")
            self.send_header("Cache-Control", "no-cache")
            self.end_headers()
            if not head:
                self.wfile.write(body)
            return
        self.send_response(r.status_code)
        for k in ("Content-Type", "Content-Length", "Content-Range", "Accept-Ranges"):
            if r.headers.get(k):
                self.send_header(k, r.headers[k])
        if not r.headers.get("Content-Length"):
            self.send_header("Connection", "close")
            self.close_connection = True
        self.send_header("Access-Control-Allow-Origin", "*")
        self.end_headers()
        if head:
            r.close()
            return
        try:
            for chunk in r.iter_content(256 * 1024):
                self.wfile.write(chunk)
        except (BrokenPipeError, ConnectionResetError, OSError):
            pass
        finally:
            r.close()

    def _chunked(self, key, url, h, head):
        """YouTube corta (o frena) las peticiones largas sin `&range=`. Igual que yt-dlp, se pide por tramos
        y se le entrega al reproductor un flujo continuo con Range normal: arranca rápido y se puede adelantar."""
        from urllib.parse import parse_qs, urlparse, unquote
        q = parse_qs(urlparse(url).query)
        size = int(q["clen"][0])
        mime = unquote(q.get("mime", ["video/mp4"])[0])
        start, end = 0, size - 1
        m = re.match(r"bytes=(\d*)-(\d*)", self.headers.get("Range") or "")
        partial = bool(m and (m.group(1) or m.group(2)))
        if partial:
            if m.group(1):
                start = int(m.group(1))
                if m.group(2):
                    end = min(int(m.group(2)), size - 1)
            else:
                start = max(0, size - int(m.group(2)))
        if start >= size:
            self.send_response(416)
            self.send_header("Content-Range", f"bytes */{size}")
            self.send_header("Content-Length", "0")
            self.send_header("Access-Control-Allow-Origin", "*")
            self.end_headers()
            return

        def get(a, b):
            sep = "&" if "?" in url else "?"
            t0 = time.time()
            r = _http_get(f"{url}{sep}range={a}-{b}", h)
            if r.status_code >= 400 or a == start:
                log(f"stream {key} {a}-{b} -> {r.status_code} en {time.time() - t0:.2f}s")
            return r
        first = min(end, start + 1024 * 1024 - 1)  # primer tramo chico: la imagen aparece al instante
        r = None
        if not head:
            try:
                r = get(start, first)
            except Exception as e:  # noqa: BLE001
                _stat[key] = f"red: {e}"
                log(f"stream {key} error de red: {e}")
                return self._send_err(502, str(e))
            _stat[key] = r.status_code
            if r.status_code >= 400:
                r.close()
                return self._send_err(r.status_code, "YouTube rechazó el stream")
        self.send_response(206 if partial else 200)
        if partial:
            self.send_header("Content-Range", f"bytes {start}-{end}/{size}")
        self.send_header("Content-Type", mime)
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Length", str(end - start + 1))
        self.send_header("Access-Control-Allow-Origin", "*")
        self.end_headers()
        if head:
            return
        pos, chunk = start, 10 * 1024 * 1024
        try:
            while True:
                for data in r.iter_content(256 * 1024):
                    self.wfile.write(data)
                    pos += len(data)
                r.close()
                if pos > end:
                    break
                for attempt in range(3):
                    try:
                        r = get(pos, min(end, pos + chunk - 1))
                        if r.status_code < 400:
                            break
                        r.close()
                    except Exception:  # noqa: BLE001
                        pass
                    time.sleep(0.5 * (attempt + 1))
                else:
                    break
        except (BrokenPipeError, ConnectionResetError, OSError):
            pass
        finally:
            if r is not None:
                r.close()
        self.close_connection = pos <= end

    def do_GET(self):
        self._forward()

    def do_HEAD(self):
        self._forward(head=True)

    def do_OPTIONS(self):
        self.send_response(204)
        self.send_header("Access-Control-Allow-Origin", "*")
        self.send_header("Access-Control-Allow-Headers", "*")
        self.send_header("Content-Length", "0")
        self.end_headers()


_stat = {}  # clave -> último estado HTTP visto (diagnóstico)
_net = None
_net_lock = threading.Lock()


class _Resp:
    def __init__(self, status, headers, body, url):
        self.status_code, self.headers, self._b, self.url = status, headers, body, url

    def iter_content(self, n):
        while True:
            d = self._b.read(n)
            if not d:
                break
            yield d

    @property
    def text(self):
        return self._b.read().decode("utf-8", "replace")

    def close(self):
        try:
            self._b.close()
        except Exception:  # noqa: BLE001
            pass


def _http_get(url, headers):
    """GET con la misma red que usa yt-dlp para descargar (que funciona); si no se puede, con requests."""
    global _net
    try:
        import yt_dlp
        from yt_dlp.networking import Request
        from yt_dlp.networking.exceptions import HTTPError
        with _net_lock:
            if _net is None:
                _net = yt_dlp.YoutubeDL({"quiet": True, "no_warnings": True})
        try:
            r = _net.urlopen(Request(url, headers=headers))
            return _Resp(r.status, r.headers, r, r.url)
        except HTTPError as e:
            return _Resp(e.status, e.response.headers, e.response, url)
    except ImportError:
        import requests
        r = requests.get(url, headers=headers, stream=True, timeout=20)
        return _Resp(r.status_code, r.headers, r.raw, r.url)


def _cookie_jar():
    """Cookies de la sesión (algunos streams de YouTube las piden)."""
    jar = {}
    if COOKIES and os.path.isfile(COOKIES):
        try:
            with open(COOKIES, encoding="utf-8") as f:
                for line in f:
                    p = line.rstrip("\n").split("\t")
                    if len(p) >= 7 and not line.startswith("#") and p[0].lstrip(".").endswith("youtube.com"):
                        jar[p[5]] = p[6]
        except OSError:
            pass
    return jar


_OK_HOSTS = ("googlevideo.com", "youtube.com", "ytimg.com", "googleusercontent.com", "ggpht.com", "google.com", "gstatic.com")


def _host_ok(u):
    """https y un servidor de YouTube/Google (o subdominio). Sirve para el proxy de video y para bajar portadas."""
    from urllib.parse import urlparse
    try:
        p = urlparse(u)
        h = (p.hostname or "").lower()
    except ValueError:
        return False
    return p.scheme == "https" and any(h == d or h.endswith("." + d) for d in _OK_HOSTS)


def _rewrite_m3u8(text, base, headers):
    from urllib.parse import urljoin

    def reg(u):
        full = urljoin(base, u)
        # Solo se registran direcciones https de YouTube/Google: una lista maliciosa no puede pedir file:, loopback ni servidores ajenos
        if not _host_ok(full):
            return ""
        return _register(full, headers)
    out = []
    for line in text.splitlines():
        t = line.strip()
        if t and not t.startswith("#"):
            out.append(reg(t))
        elif 'URI="' in t:
            out.append(re.sub(r'URI="([^"]+)"', lambda m: f'URI="{reg(m.group(1))}"', line))
        else:
            out.append(line)
    return "\n".join(out) + "\n"


def _start_proxy():
    global _proxy_port
    srv = ThreadingHTTPServer(("127.0.0.1", 0), _Proxy)
    srv.daemon_threads = True
    _proxy_port = srv.server_address[1]
    threading.Thread(target=srv.serve_forever, daemon=True).start()


def _register(url, headers):
    k = secrets.token_hex(6)
    _streams[k] = (url, headers)
    if len(_streams) > 6000:  # no acumular sin fin (las listas HLS registran muchos segmentos)
        for old in list(_streams)[:3000]:
            _streams.pop(old, None)
    return f"http://127.0.0.1:{_proxy_port}/{_PROXY_KEY}/{k}/s"


def _ydl_opts(extra=None):
    import shutil
    import tempfile
    o = {"quiet": True, "no_warnings": True, "noprogress": True, "skip_download": True,
         "cachedir": os.path.join(os.path.dirname(COOKIES) if COOKIES else tempfile.gettempdir(), "ytdlp_cache")}
    tmp = None
    if COOKIES and os.path.isfile(COOKIES):
        fd, tmp = tempfile.mkstemp(prefix="onx_ck_", suffix=".txt")
        os.close(fd)
        shutil.copyfile(COOKIES, tmp)
        o["cookiefile"] = tmp
    if os.environ.get("ONX_QJS"):  # Android: motor JavaScript QuickJS (sin Deno)
        o["js_runtimes"] = {"quickjs": {"path": os.environ["ONX_QJS"]}}
    o.update(extra or {})
    return o, tmp


_cli_first = False  # si el yt-dlp interno falla y el programa yt-dlp funciona, se usa el programa en adelante


def log(msg):
    """Registro para diagnosticar problemas (…/.onx/engine.log, máx. ~1 MB)."""
    path = os.environ.get("ONX_LOG")
    if not path:
        return
    try:
        if os.path.isfile(path) and os.path.getsize(path) > 1024 * 1024:
            os.replace(path, path + ".1")
        with open(path, "a", encoding="utf-8") as f:
            f.write(time.strftime("%Y-%m-%d %H:%M:%S ") + str(msg).replace("\n", "\n    ") + "\n")
    except OSError:
        pass


def _ydl_inproc(url, extra, timeout):
    import yt_dlp
    box = {}

    def run():
        o, tmp = _ydl_opts(extra)
        try:
            with yt_dlp.YoutubeDL(o) as y:
                box["r"] = y.extract_info(url, download=False)
        except Exception as e:  # noqa: BLE001
            box["e"] = e
            if _BOT_RE.search(str(e)):   # YouTube pidió verificación: se prueban otros clientes
                for c in _ALT_CLIENTS:
                    o2, tmp2 = _ydl_opts({**(extra or {}), "extractor_args": {"youtube": {"player_client": [c]}}})
                    try:
                        with yt_dlp.YoutubeDL(o2) as y2:
                            box["r"] = y2.extract_info(url, download=False)
                        box.pop("e", None)
                        break
                    except Exception:  # noqa: BLE001
                        pass
                    finally:
                        if tmp2:
                            try:
                                os.remove(tmp2)
                            except OSError:
                                pass
        finally:
            if tmp:
                try:
                    os.remove(tmp)
                except OSError:
                    pass
    th = threading.Thread(target=run, daemon=True)
    th.start()
    th.join(timeout)
    if th.is_alive():
        raise TimeoutError(f"yt-dlp interno no respondió en {timeout} s")
    if "e" in box:
        raise box["e"]
    return box["r"]


def _ydl_cli(url, extra):
    """El mismo yt-dlp que usan las descargas (que funcionan), como programa aparte."""
    import shutil
    import subprocess
    exe = shutil.which("yt-dlp")
    if not exe:
        raise UserError("No encontré yt-dlp.")
    o, tmp = _ydl_opts(extra)
    args = [exe, "-J", "--no-warnings", "--no-progress", "--ignore-config", "--cache-dir", o["cachedir"]]
    if o.get("extract_flat"):
        args.append("--flat-playlist")
    if o.get("playlistend"):
        args += ["-I", f"1:{o['playlistend']}"]
    if o.get("format"):
        args += ["-f", o["format"]]
    if o.get("noplaylist"):
        args.append("--no-playlist")
    if tmp:
        args += ["--cookies", tmp]
    args.append(url)
    try:
        p = subprocess.run(args, capture_output=True, timeout=120, creationflags=0x08000000 if os.name == "nt" else 0)
    except subprocess.TimeoutExpired as e:
        raise UserError("YouTube tardó demasiado en responder.") from e
    finally:
        if tmp:
            try:
                os.remove(tmp)
            except OSError:
                pass
    if p.returncode != 0 or not p.stdout.strip():
        err = p.stderr.decode("utf-8", "replace").strip().splitlines()
        msg = next((l for l in reversed(err) if "ERROR" in l), err[-1] if err else "yt-dlp falló")
        raise UserError(re.sub(r"\x1b\[[0-9;]*m", "", msg.replace("ERROR: ", "")))
    return json.loads(p.stdout.decode("utf-8", "replace").splitlines()[-1])


def _ydl(url, extra=None):
    """Extrae información con yt-dlp: primero el interno (rápido) y, si falla o se cuelga, el programa yt-dlp."""
    global _cli_first
    t0 = time.time()
    if not _cli_first:
        try:
            r = _ydl_inproc(url, extra, 35)
            log(f"ydl interno ok {time.time() - t0:.1f}s {url[:90]}")
            return r
        except Exception as e:  # noqa: BLE001
            first = re.sub(r"\x1b\[[0-9;]*m", "", str(e))
            log(f"ydl interno FALLÓ {time.time() - t0:.1f}s {url[:90]}: {first[:400]}")
            if any(k in first for k in ("Private video", "unavailable", "removed", "members-only", "age", "copyright")):
                raise UserError(first) from e
    t1 = time.time()
    try:
        r = _ydl_cli(url, extra)
        log(f"ydl programa ok {time.time() - t1:.1f}s {url[:90]}")
        if not _cli_first:
            _cli_first = True
            log("en adelante se usa el programa yt-dlp")
        return r
    except Exception as e:  # noqa: BLE001
        log(f"ydl programa FALLÓ {url[:90]}: {str(e)[:400]}")
        raise UserError(re.sub(r"\x1b\[[0-9;]*m", "", str(e))) from e


def vcard(e):
    vid = e.get("id")
    if not vid or len(vid) != 11:
        return None
    return {"kind": "video", "id": vid, "title": e.get("title") or "", "channel": e.get("channel") or e.get("uploader") or "",
            "channelId": e.get("channel_id"), "duration": int(e.get("duration") or 0), "views": e.get("view_count"),
            "thumb": f"https://i.ytimg.com/vi/{vid}/hqdefault.jpg", "live": e.get("live_status") == "is_live"}


_YTX_WEB = {"clientName": "WEB", "clientVersion": "2.20260101.01.00", "hl": "es", "gl": "US"}


def _vx_post(ep, body):
    vd = _ytx_visitor()
    ctx = dict(_YTX_WEB)
    if vd:
        ctx["visitorData"] = vd
    r = _ytx_session().post(f"https://www.youtube.com/youtubei/v1/{ep}?prettyPrint=false", json=dict(body, context={"client": ctx}),
                            headers={"User-Agent": _YTX_UA_WEB, "Origin": "https://www.youtube.com", "X-YouTube-Client-Name": "1",
                                     "X-YouTube-Client-Version": ctx["clientVersion"], "Content-Type": "application/json"}, timeout=8)
    if r.status_code != 200:
        raise RuntimeError(f"HTTP {r.status_code}")
    return r.json()


def _vx_secs(t):
    try:
        n = [int(x) for x in re.sub(r"[^\d:]", "", t or "").split(":") if x != ""]
        return sum(v * 60 ** i for i, v in enumerate(reversed(n)))
    except ValueError:
        return 0


def _vx_txt(o):
    if not isinstance(o, dict):
        return ""
    return o.get("simpleText") or "".join(r.get("text", "") for r in o.get("runs", []))


def _vx_walk(o, key, out):
    """Recorre el JSON de YouTube y junta todos los objetos bajo `key` (su estructura cambia seguido)."""
    if isinstance(o, dict):
        for k, v in o.items():
            if k == key and isinstance(v, dict):
                out.append(v)
            else:
                _vx_walk(v, key, out)
    elif isinstance(o, list):
        for v in o:
            _vx_walk(v, key, out)


def _vx_card(r):
    vid = r.get("videoId")
    if not vid or len(vid) != 11:
        return None
    by = r.get("ownerText") or r.get("shortBylineText") or r.get("longBylineText") or {}
    ch = _vx_txt(by)
    cid = ((by.get("runs") or [{}])[0].get("navigationEndpoint") or {}).get("browseEndpoint", {}).get("browseId")
    dur = _vx_txt(r.get("lengthText")) or ""
    views = re.sub(r"\D", "", _vx_txt(r.get("viewCountText")).split(" ")[0]) if r.get("viewCountText") else ""
    live = any("LIVE" in str((b.get("metadataBadgeRenderer") or {}).get("style", "")) for b in r.get("badges", []))
    return {"kind": "video", "id": vid, "title": _vx_txt(r.get("title")), "channel": ch, "channelId": cid, "duration": _vx_secs(dur),
            "views": int(views) if views else None, "thumb": f"https://i.ytimg.com/vi/{vid}/hqdefault.jpg", "live": live}


def _vx_flat(url, limit):
    """Búsquedas y «Mix» con la API de YouTube directa (0,3 s) en vez de yt-dlp (varios segundos de CPU). None si no aplica o falla."""
    try:
        m = re.match(r"ytsearch\d*:(.+)$", url, re.S)
        if m:
            d = _vx_post("search", {"query": m.group(1), "params": "EgIQAQ%3D%3D"})   # filtro: solo videos
            rs = []
            _vx_walk(d, "videoRenderer", rs)
        else:
            m = re.match(r"https://www\.youtube\.com/watch\?v=([\w-]{11})&list=(RD[\w-]+)$", url)
            if not m:
                return None
            d = _vx_post("next", {"videoId": m.group(1), "playlistId": m.group(2)})
            rs = []
            _vx_walk(d, "playlistPanelVideoRenderer", rs)
        out, seen = [], set()
        for r in rs:
            c = _vx_card(r)
            if c and c["id"] not in seen and c["title"]:
                seen.add(c["id"])
                out.append(c)
        return out[:limit] or None
    except Exception as e:  # noqa: BLE001
        log(f"vx lista: {str(e)[:150]}")
        return None


def _flat(url, limit=30):
    got = _vx_flat(url, limit)
    if got:
        return got
    info = _ydl(url, {"extract_flat": "in_playlist", "playlistend": limit})
    return [c for c in (vcard(e) for e in (info.get("entries") or [])) if c]


def c_vsearch(a):
    q = (a.get("q") or "").strip()
    if not q:
        return {"videos": []}
    return {"videos": _flat(f"ytsearch{int(a.get('limit', 30))}:{q}", 40)}


def _try_flat(url, limit, why):
    """_flat que nunca lanza: devuelve [] y deja el motivo en el registro."""
    try:
        return _flat(url, limit)
    except Exception as e:  # noqa: BLE001
        log(f"recomendaciones ({why}) fallaron: {str(e)[:200]}")
        return []


def c_vrelated(a):
    """Videos parecidos. Siempre devuelve algo, sin importar el contenido del video.

    Se prueba, en orden, hasta juntar suficientes: la «Mix» de YouTube para ese video, una búsqueda por
    título + canal, el resto de videos del canal, palabras clave del título y, como último recurso,
    videos populares."""
    vid = a["id"]
    title = (a.get("title") or "").strip()
    channel = (a.get("channel") or "").strip()
    vids, seen = [], {vid}
    WANT = 15

    def add(items):
        for v in items:
            if v["id"] not in seen:
                seen.add(v["id"])
                vids.append(v)

    add(_try_flat(f"https://www.youtube.com/watch?v={vid}&list=RD{vid}", 30, "mix"))

    if len(vids) < WANT and (title or channel):
        clean = re.sub(r"[\(\[].*?[\)\]]|official|video|oficial|lyrics?|letra|\|.*$", " ", title, flags=re.I)
        q = " ".join((clean + " " + channel).split())[:80] or title[:80] or channel
        add(_try_flat(f"ytsearch25:{q}", 25, "título y canal"))

    if len(vids) < WANT and channel:
        add(_try_flat(f"ytsearch20:{channel}", 20, "canal"))

    if len(vids) < WANT and title:
        words = [w for w in re.findall(r"\w{4,}", title, flags=re.U)][:4]
        if words:
            add(_try_flat(f"ytsearch20:{' '.join(words)}", 20, "palabras clave"))

    # Último recurso: si no hay nada, videos populares (nunca se deja la columna vacía).
    if len(vids) < 5:
        for q in ("ytsearch25:videos populares", "ytsearch25:música en tendencia", "ytsearch25:trending"):
            add(_try_flat(q, 25, "populares"))
            if len(vids) >= WANT:
                break
    log(f"recomendaciones de {vid}: {len(vids)}")
    return {"videos": vids}

def _vx_views(t):
    """«186 vistas», «12 mil vistas», «1,2 M de vistas», «3.4K views» → número."""
    m = re.match(r"\s*([\d.,]+)\s*(mil millones|mil|millones|mill\.?|M|K|B)?", t or "", re.I)
    if not m:
        return ""
    num = m.group(1)
    suf = (m.group(2) or "").lower()
    if suf:
        num = num.replace(",", ".")
        if num.count(".") > 1:
            num = num.replace(".", "")
        mult = {"mil": 1e3, "k": 1e3, "m": 1e6, "mill": 1e6, "mill.": 1e6, "millones": 1e6, "mil millones": 1e9, "b": 1e9}.get(suf, 1)
        try:
            return str(int(float(num) * mult))
        except ValueError:
            return ""
    return re.sub(r"\D", "", num)


def _vx_lockup(r):
    """Tarjeta de video del formato nuevo de YouTube (lockupViewModel), que ya usa el inicio de la web."""
    vid = r.get("contentId")
    if not vid or len(str(vid)) != 11 or r.get("contentType") not in (None, "LOCKUP_CONTENT_TYPE_VIDEO"):
        return None
    md = (r.get("metadata") or {}).get("lockupMetadataViewModel") or {}
    title = (md.get("title") or {}).get("content") or ""
    rows = ((md.get("metadata") or {}).get("contentMetadataViewModel") or {}).get("metadataRows") or []
    parts = [[(x.get("text") or {}).get("content", "") for x in (row.get("metadataParts") or [])] for row in rows]
    ch = parts[0][0] if parts and parts[0] else ""
    views = ""
    for row in parts[1:]:
        for t in row:
            if re.search(r"vistas|views|visualizaciones", t, re.I):
                views = _vx_views(t)
    cid = ""
    _e = []
    _vx_walk(md, "browseEndpoint", _e)
    if _e:
        cid = _e[0].get("browseId") or ""
    dur, live = 0, False
    badges = []
    _vx_walk(r.get("contentImage"), "thumbnailBadgeViewModel", badges)
    for b in badges:
        t = b.get("text") or ""
        if re.fullmatch(r"(\d{1,2}:)?\d{1,2}:\d{2}", t.strip()):
            dur = _vx_secs(t)
        elif re.search(r"live|directo|vivo", t, re.I):
            live = True
    if not title:
        return None
    return {"kind": "video", "id": vid, "title": title, "channel": ch, "channelId": cid or None, "duration": dur,
            "views": int(views) if views else None, "thumb": f"https://i.ytimg.com/vi/{vid}/hqdefault.jpg", "live": live}


def _vx_home(limit=40):
    """«Recomendados para ti» con la API de YouTube directa y tu sesión (0,5 s) en vez de yt-dlp. [] si no hay sesión o falla."""
    import requests
    if not (COOKIES and os.path.isfile(COOKIES)):
        return []
    try:
        cookie = cookie_header(COOKIES)
        ck = dict(kv.split("=", 1) for kv in cookie.split("; ") if "=" in kv)
        if not (ck.get("SAPISID") or ck.get("__Secure-3PAPISID")):
            return []
        au = str(_ok_load().get("au") or "0")
        page = _acc_page()
        ctx = dict(_YTX_WEB)
        out, seen, cont = [], set(), None
        for _ in range(3):
            h = {"cookie": cookie, "authorization": _sid_authorization(ck, "https://www.youtube.com"), "x-goog-authuser": au,
                 "origin": "https://www.youtube.com", "x-origin": "https://www.youtube.com", "x-youtube-bootstrap-logged-in": "true",
                 "x-youtube-client-name": "1", "x-youtube-client-version": ctx["clientVersion"], "content-type": "application/json",
                 "user-agent": _YTX_UA_WEB}
            if page:
                h["x-goog-pageid"] = page
            body = {"context": {"client": ctx}}
            body.update({"continuation": cont} if cont else {"browseId": "FEwhat_to_watch"})
            r = requests.post("https://www.youtube.com/youtubei/v1/browse?prettyPrint=false", json=body, headers=h, timeout=10)
            if r.status_code != 200:
                raise RuntimeError(f"HTTP {r.status_code}")
            d = r.json()
            cards = []
            vr = []
            _vx_walk(d, "videoRenderer", vr)
            cards += [_vx_card(x) for x in vr]
            lk = []
            _vx_walk(d, "lockupViewModel", lk)
            cards += [_vx_lockup(x) for x in lk]
            for c in cards:
                if c and c["id"] not in seen and c["title"]:
                    seen.add(c["id"])
                    out.append(c)
            if len(out) >= limit:
                break
            tok = []
            _vx_walk(d, "continuationCommand", tok)
            cont = (tok[0].get("token") if tok else None)
            if not cont:
                break
        return out[:limit]
    except Exception as e:  # noqa: BLE001
        log(f"vx inicio: {str(e)[:150]}")
        return []


def c_vhome(a):
    """Inicio: recomendaciones de tu cuenta; si no hay sesión, mezclas de lo último que viste."""
    out, source = [], ""
    if COOKIES and os.path.isfile(COOKIES):
        out = _vx_home(40)
        if out:
            source = "Recomendados para ti"
        else:
            try:
                out = _flat("https://www.youtube.com/feed/recommended", 40)   # respaldo: yt-dlp
                source = "Recomendados para ti"
            except Exception:
                out = []
    if not out:
        seen = set()
        for sid in (a.get("seeds") or [])[:3]:
            try:
                for v in c_vrelated({"id": sid})["videos"][:12]:
                    if v["id"] not in seen:
                        seen.add(v["id"])
                        out.append(v)
            except Exception:
                pass
        source = "Basado en lo que viste" if out else ""
    if not out:
        out = _flat("ytsearch30:música en tendencia", 30)
        source = "Populares"
    return {"videos": out, "source": source}


def sponsor_segments(vid):
    """SponsorBlock: tramos de patrocinio/autopromoción marcados por la comunidad."""
    import requests
    try:
        r = requests.get("https://sponsor.ajay.app/api/skipSegments",
                         params={"videoID": vid, "categories": json.dumps(["sponsor", "selfpromo", "interaction", "music_offtopic"])},
                         timeout=6)
        if r.status_code != 200:
            return []
        return [{"start": s["segment"][0], "end": s["segment"][1], "category": s["category"]} for s in r.json()]
    except Exception:
        return []


def _is_hls(f):
    return str(f.get("protocol") or "").startswith("m3u8")


def _vcodec_rank(f):
    vc = str(f.get("vcodec") or "")
    return 3 if vc.startswith("avc1") else 2 if vc.startswith("vp09") or vc.startswith("vp9") else 1 if vc.startswith("av01") else 0


def _vx_chapters(desc):
    out = []
    for ln in (desc or "").splitlines():
        m = re.match(r"\s*[\-•▶►]?\s*\(?((?:\d{1,2}:)?\d{1,2}:\d{2})\)?\s*[\-–—:.)]?\s*(.+?)\s*$", ln)
        if m:
            parts = [int(x) for x in m.group(1).split(":")]
            t = parts[-1] + 60 * parts[-2] + (3600 * parts[0] if len(parts) == 3 else 0)
            if not out or t > out[-1]["start_time"]:
                out.append({"start_time": t, "title": m.group(2)[:100]})
    return out if len(out) >= 3 and out[0]["start_time"] == 0 else []


def _vx_info(vid):
    """Video resuelto con el motor propio (clientes visionOS / iOS): enlaces directos en ~0,1 s en vez de 20-30 s con yt-dlp.
    Devuelve un dict con la misma forma que el de yt-dlp (así c_vinfo no cambia) o None si no se pudo."""
    try:
        vd = _ytx_visitor()
        for cl in sorted(_ytx_clients(), key=lambda c: c["name"] != "visionos"):
            if not _ytx_usable(cl["name"]):
                continue
            try:
                d = _ytx_player(cl, vid, vd)
            except Exception as e:  # noqa: BLE001
                _ytx_mark(cl["name"], False)
                log(f"vx {cl['name']} {vid}: {e}")
                continue
            det = d.get("videoDetails") or {}
            if (d.get("playabilityStatus") or {}).get("status") != "OK" or det.get("isLive") or det.get("isLiveContent") and not det.get("lengthSeconds"):
                _ytx_mark(cl["name"], (d.get("playabilityStatus") or {}).get("status") == "OK")
                continue
            sd = d.get("streamingData") or {}
            fmts = []
            hdr = {"User-Agent": cl["ua"]}
            for f in sd.get("adaptiveFormats", []) + sd.get("formats", []):
                if not f.get("url"):
                    continue
                mt = str(f.get("mimeType", ""))
                kind = mt.split("/")[0]
                m = re.match(r'(\w+)/(\w+);\s*codecs="([^"]+)"', mt)
                if not m:
                    continue
                codec = m.group(3).split(",")[0].strip()
                both = "," in m.group(3)
                x = {"format_id": str(f.get("itag")), "url": f["url"], "protocol": "https", "http_headers": hdr,
                     "ext": "m4a" if kind == "audio" and m.group(2) == "mp4" else m.group(2),
                     "tbr": (f.get("averageBitrate") or f.get("bitrate") or 0) / 1000.0}
                if kind == "video":
                    x.update(vcodec=codec, acodec=("mp4a" if both else "none"), height=f.get("height"), width=f.get("width"), fps=f.get("fps"))
                elif kind == "audio":
                    x.update(vcodec="none", acodec=codec, abr=x["tbr"], format_note=(f.get("audioTrack") or {}).get("displayName") or "",
                             language_preference=10 if (f.get("audioTrack") or {}).get("audioIsDefault") else 0)
                else:
                    continue
                fmts.append(x)
            vids = [f for f in fmts if f["vcodec"] != "none"]
            if not vids or not any(f["vcodec"] == "none" for f in fmts):
                _ytx_mark(cl["name"], False)
                continue
            # Respaldo con imagen y sonido juntos: el manifiesto HLS de YouTube (el reproductor elige la calidad)
            hls = sd.get("hlsManifestUrl")
            if hls:
                fmts.append({"format_id": "hls", "url": hls, "protocol": "m3u8_native", "http_headers": hdr, "ext": "mp4", "tbr": 1.0,
                             "vcodec": "avc1", "acodec": "mp4a", "height": min(1080, max(f.get("height") or 0 for f in vids))})
            # prueba barata (1 KB) de que el enlace sirve; si da 403 se prueba el otro cliente o yt-dlp
            probe = min(vids, key=lambda f: f.get("height") or 9999)
            try:
                if not _ytx_probe(probe["url"], cl["ua"]):
                    raise RuntimeError("enlace rechazado")
            except Exception as e:  # noqa: BLE001
                _ytx_mark(cl["name"], False)
                log(f"vx {cl['name']} {vid}: sin acceso a los datos ({e})")
                continue
            _ytx_mark(cl["name"], True)
            mf = (d.get("microformat") or {}).get("playerMicroformatRenderer") or {}
            desc = det.get("shortDescription") or ""
            log(f"vx {vid}: {cl['name']} · {len(vids)} calidades")
            return {"id": vid, "title": det.get("title"), "channel": det.get("author"), "uploader": det.get("author"),
                    "channel_id": det.get("channelId"), "view_count": int(det.get("viewCount") or 0) or None,
                    "upload_date": (mf.get("publishDate") or "").replace("-", "")[:8] or None, "description": desc,
                    "duration": int(det.get("lengthSeconds") or 0) or None, "live_status": "not_live",
                    "chapters": _vx_chapters(desc), "formats": fmts}
    except Exception as e:  # noqa: BLE001
        log(f"vx {vid}: {e}")
    return None


_vic = {}  # id -> (hora, info): la consulta a YouTube es lo más lento; se reutiliza 25 min
_vic_lock = {}


def _vcached(vid):
    import time
    lk = _vic_lock.setdefault(vid, threading.Lock())
    with lk:
        c = _vic.get(vid)
        if c and time.time() - c[0] < 1500:
            return c[1]
        info = _vx_info(vid) or _ydl(f"https://www.youtube.com/watch?v={vid}", {"format": "bv*+ba/b"})
        if len(_vic) > 40:
            _vic.pop(next(iter(_vic)), None)
        _vic[vid] = (time.time(), info)
        return info


def c_vpre(a):
    """Precarga la consulta de un video (al tocarlo/verlo en pantalla) para que abra al instante."""
    if not re.fullmatch(r"[\w-]{11}", a.get("id") or ""):
        raise UserError("Video no válido.")
    threading.Thread(target=lambda: _vcached(a["id"]), daemon=True).start()
    return {"ok": True}


def c_vinfo(a):
    """Datos y streams de un video para verlo dentro de ONX, con TODAS las calidades disponibles
    (así cambiar de 1080p a 360p es instantáneo, sin volver a consultar a YouTube)."""
    vid = a["id"]
    if not re.fullmatch(r"[\w-]{11}", vid or ""):
        raise UserError("Video no válido.")
    want = int(a.get("height") or 720)
    sb = {}
    th = threading.Thread(target=lambda: sb.setdefault("s", sponsor_segments(vid)), daemon=True)
    th.start()
    info = _vcached(vid)
    if info.get("live_status") == "is_upcoming":
        raise UserError("Este video todavía no se estrena.")
    fmts = [f for f in info.get("formats") or [] if f.get("url")]
    streams, kind, audio, atype = {}, "file", None, "file"
    if not a.get("hls"):
        # Imagen sola por HTTPS, una por altura (preferimos H.264, luego VP9 y AV1)
        for f in fmts:
            if f.get("protocol") != "https" or f.get("vcodec") in (None, "none") or f.get("acodec") not in (None, "none") or not f.get("height"):
                continue
            hh = int(f["height"])
            if hh > 2160:
                continue
            if hh <= 1080 and not str(f.get("vcodec", "")).startswith("avc1") and any(
                    str(g.get("vcodec", "")).startswith("avc1") and g.get("height") == hh and g.get("protocol") == "https" for g in fmts):
                continue
            cur = streams.get(hh)
            key = (_vcodec_rank(f), f.get("fps") or 0, f.get("tbr") or 0)
            if not cur or key > cur[0]:
                streams[hh] = (key, f)
        auds = [f for f in fmts if f.get("protocol") == "https" and f.get("vcodec") in (None, "none") and f.get("acodec") not in (None, "none")]
        auds.sort(key=lambda f: (f.get("ext") == "m4a", "original" in str(f.get("format_note") or "").lower() or f.get("language_preference", 0) >= 10, f.get("abr") or 0), reverse=True)
        audio = auds[0] if auds else None
        if not audio:
            streams = {}
    if not streams:
        # Sin MP4 directos: HLS (imagen y sonido juntos)
        kind = "hls"
        for f in fmts:
            if str(f.get("protocol") or "").startswith("m3u8") and f.get("height") and f.get("acodec") not in ("none",):
                hh = int(f["height"])
                cur = streams.get(hh)
                key = (_vcodec_rank(f), f.get("tbr") or 0)
                if hh <= 2160 and (not cur or key > cur[0]):
                    streams[hh] = (key, f)
        audio = None
    if not streams:
        f = info if info.get("url") else (info.get("requested_formats") or [None])[0]
        if not f or not f.get("url"):
            raise UserError("YouTube no entregó ningún formato reproducible para este video.")
        streams = {int(f.get("height") or 360): ((0,), f)}
        kind = "hls" if _is_hls(f) else "file"
    # Respaldo con imagen y sonido JUNTOS (por si el audio aparte no suena en el equipo)
    muxed = {}
    for f in fmts:
        if f.get("vcodec") in (None, "none") or f.get("acodec") in (None, "none") or not f.get("height"):
            continue
        hh, hls = int(f["height"]), _is_hls(f)
        if f.get("protocol") != "https" and not hls:
            continue
        key = (_vcodec_rank(f), not hls, f.get("tbr") or 0)
        if hh <= 1080 and (hh not in muxed or key > muxed[hh][0]):
            muxed[hh] = (key, f)
    mux = [{"h": hh, "url": _register(muxed[hh][1]["url"], muxed[hh][1].get("http_headers")), "type": "hls" if _is_hls(muxed[hh][1]) else "file"}
           for hh in sorted(muxed, reverse=True)]
    if audio:
        log(f"vinfo {vid}: audio {audio.get('format_id')} {audio.get('acodec')} {audio.get('ext')} {audio.get('format_note')} · {len(mux)} formatos con sonido incluido")
    heights = sorted(streams, reverse=True)
    out = [{"h": hh, "url": _register(streams[hh][1]["url"], streams[hh][1].get("http_headers")), "fmt": streams[hh][1].get("format_id")} for hh in heights]
    pick = next((x for x in out if x["h"] <= want), out[-1])
    th.join(1.5)
    return {
        "id": vid, "title": info.get("title"), "channel": info.get("channel") or info.get("uploader"), "channelId": info.get("channel_id"),
        "channelHandle": info.get("uploader_id"), "channelSubs": info.get("channel_follower_count"),
        "views": info.get("view_count"), "likes": info.get("like_count"), "date": info.get("upload_date"),
        "description": (info.get("description") or "")[:5000], "duration": info.get("duration"),
        "thumb": f"https://i.ytimg.com/vi/{vid}/maxresdefault.jpg",
        "chapters": [{"t": c.get("start_time", 0), "title": c.get("title", "")} for c in (info.get("chapters") or [])],
        "streams": out, "video": pick["url"], "height": pick["h"], "heights": heights, "vtype": kind, "muxed": mux,
        "audio": _register(audio["url"], audio.get("http_headers")) if audio else None, "atype": atype,
        "live": info.get("live_status") == "is_live", "sponsor": sb.get("s", []),
    }


_vch_cache = {}   # canal -> (hora, datos)


def _vch_pick(thumbs, kind):
    """Avatar (cuadrado) o banner (ancho) de entre las miniaturas que trae yt-dlp para un canal."""
    best, bs = "", -1
    for t in thumbs or []:
        u, tid = t.get("url") or "", str(t.get("id") or "")
        if not u:
            continue
        w, h = int(t.get("width") or 0), int(t.get("height") or 0)
        if kind == "avatar":
            ok = tid.startswith("avatar") or (w and h and abs(w - h) <= 2)
        else:
            ok = tid.startswith("banner") or (w and h and w >= 3 * h)
        if ok and max(w, h) >= bs:
            best, bs = u, max(w, h)
    return best


def c_vchannel(a):
    """Canal de YouTube: datos del canal + sus videos o sus listas. id = UC… o @usuario; tab = videos | playlists."""
    cid = (a.get("id") or "").strip()
    if not cid or not re.match(r"^(UC[\w-]{20,}|@[\w.\-]{2,})$", cid):
        raise UserError("No encontré ese canal.")
    tab = "playlists" if a.get("tab") == "playlists" else "videos"
    off = max(0, int(a.get("offset") or 0))
    n = 30
    key = f"{cid}|{tab}|{off}"
    hit = _vch_cache.get(key)
    if hit and time.time() - hit[0] < 600:
        return hit[1]
    base = f"https://www.youtube.com/channel/{cid}" if cid.startswith("UC") else f"https://www.youtube.com/{cid}"
    info = _ydl(f"{base}/{tab}", {"extract_flat": "in_playlist", "playlist_items": f"{off + 1}-{off + n}"})
    th = info.get("thumbnails") or []
    ch_id = info.get("channel_id") or (cid if cid.startswith("UC") else "")
    ch_name = info.get("channel") or info.get("uploader") or re.sub(r"\s*-\s*(Videos|Playlists|Listas|Vídeos)$", "", info.get("title") or "")
    out = {"id": ch_id or cid, "title": ch_name, "handle": info.get("uploader_id") or (cid if cid.startswith("@") else ""),
           "avatar": _vch_pick(th, "avatar"), "banner": _vch_pick(th, "banner"), "subs": info.get("channel_follower_count"),
           "desc": (info.get("description") or "")[:1200], "tab": tab, "offset": off, "videos": [], "playlists": []}
    ents = info.get("entries") or []
    if tab == "videos":
        for e in ents:
            c = vcard(e)
            if c:
                c["channel"] = c["channel"] or ch_name
                c["channelId"] = c["channelId"] or ch_id
                out["videos"].append(c)
    else:
        for e in ents:
            pid = e.get("id") or ""
            if not pid.startswith(("PL", "OL", "UU", "FL", "LL")) or not e.get("title"):
                continue
            tt = e.get("thumbnails") or []
            out["playlists"].append({"kind": "vplaylist", "id": pid, "title": e["title"], "thumb": (tt[-1].get("url") if tt else "") or "",
                                     "count": e.get("playlist_count") or e.get("n_entries"), "channel": ch_name, "channelId": ch_id})
    out["more"] = len(ents) >= n
    if out["title"]:
        _vch_cache[key] = (time.time(), out)
    return out


def c_vplaylist(a):
    """Videos de una lista de reproducción de YouTube."""
    pid = (a.get("id") or "").strip()
    if not re.match(r"^[\w-]{10,64}$", pid):
        raise UserError("No encontré esa lista.")
    hit = _vch_cache.get("pl|" + pid)
    if hit and time.time() - hit[0] < 600:
        return hit[1]
    info = _ydl(f"https://www.youtube.com/playlist?list={pid}", {"extract_flat": "in_playlist", "playlistend": 200})
    vids = [c for c in (vcard(e) for e in (info.get("entries") or [])) if c]
    out = {"id": pid, "title": info.get("title") or "Lista", "channel": info.get("channel") or info.get("uploader") or "",
           "channelId": info.get("channel_id") or "", "videos": vids, "count": info.get("playlist_count") or len(vids)}
    _vch_cache["pl|" + pid] = (time.time(), out)
    return out


_vprog = {}  # id -> {"pct":…, "stage":…}


def c_vfetch(a):
    """Respaldo seguro: baja el video (MP4 ≤ altura pedida) a la caché con yt-dlp y lo sirve desde ahí."""
    import yt_dlp
    vid, h = a["id"], int(a.get("height") or 720)
    if not re.fullmatch(r"[\w-]{11}", vid or ""):
        raise UserError("Video no válido.")
    out_dir = os.environ.get("ONX_VCACHE") or os.path.join(os.path.dirname(COOKIES or ".") or ".", "video_cache")
    os.makedirs(out_dir, exist_ok=True)
    _evict(out_dir, 4 * 1024 ** 3)
    for ext in ("mp4", "webm", "mkv"):
        done = os.path.join(out_dir, f"{vid}_{h}.{ext}")
        if os.path.isfile(done):
            _vprog[vid] = {"pct": 100, "stage": "Listo"}
            return {"video": _register("file:" + done, {}), "path": done}
    _vprog[vid] = {"pct": 0, "stage": "Preparando…"}

    def hook(d):
        if d.get("status") == "downloading":
            tot = d.get("total_bytes") or d.get("total_bytes_estimate") or 0
            pct = (d.get("downloaded_bytes", 0) / tot * 100) if tot else 0
            kind = "audio" if (d.get("info_dict") or {}).get("vcodec") in (None, "none") else "imagen"
            _vprog[vid] = {"pct": round(pct, 1), "stage": f"Descargando {kind}…"}
        elif d.get("status") == "finished":
            _vprog[vid] = {"pct": 100, "stage": "Uniendo…"}
    if ANDROID:
        path = _android_video(vid, h, out_dir, hook)
    else:
        o, tmp = _ydl_opts({
            "skip_download": False, "noplaylist": True, "progress_hooks": [hook],
            "format": f"bv*[height<={h}][vcodec^=avc1]+ba[ext=m4a]/bv*[height<={h}]+ba/b[height<={h}]/b",
            "merge_output_format": "mp4", "outtmpl": os.path.join(out_dir, f"{vid}_{h}.%(ext)s"),
            "retries": 3, "fragment_retries": 5, "concurrent_fragment_downloads": 6, "updatetime": False,
        })
        try:
            with yt_dlp.YoutubeDL(o) as y:
                info = y.extract_info(f"https://www.youtube.com/watch?v={vid}", download=True)
                path = (info.get("requested_downloads") or [{}])[0].get("filepath") or y.prepare_filename(info)
        except Exception as e:  # noqa: BLE001
            _vprog[vid] = {"pct": 0, "stage": "Error"}
            raise UserError(re.sub(r"\x1b\[[0-9;]*m", "", str(e))) from e
        finally:
            if tmp:
                try:
                    os.remove(tmp)
                except OSError:
                    pass
    _vprog[vid] = {"pct": 100, "stage": "Listo"}
    return {"video": _register("file:" + path, {}), "path": path}


def _evict(d, limit):
    """Mantiene la caché de videos bajo `limit` bytes (borra los más antiguos)."""
    try:
        fs = [os.path.join(d, f) for f in os.listdir(d)]
        fs = sorted((f for f in fs if os.path.isfile(f)), key=os.path.getmtime)
        total = sum(os.path.getsize(f) for f in fs)
        while fs and total > limit:
            f = fs.pop(0)
            total -= os.path.getsize(f)
            os.remove(f)
    except OSError:
        pass


def c_jslog(a):
    log("reproductor: " + str(a.get("msg", ""))[:600])
    return {}


def c_vprog(a):
    return _vprog.get(a.get("id"), {"pct": 0, "stage": ""})


def c_vstat(a):
    """Diagnóstico: último código HTTP que devolvió YouTube para un stream del proxy."""
    k = (a.get("url") or "").rstrip("/").split("/")
    return {"status": _stat.get(k[-2] if len(k) >= 2 else "", None)}


# ----------------------------------------------------------------- Android: análisis y descargas sin FFmpeg
def _android_ctx():
    from com.chaquo.python import Python
    return Python.getPlatform().getApplication()


def _mux(vpath, apath, out):
    """Une video + audio en un MP4 con MediaMuxer (Android no trae FFmpeg)."""
    from java import jclass
    Extractor = jclass("android.media.MediaExtractor")
    Muxer = jclass("android.media.MediaMuxer")
    Fmt = jclass("android.media.MediaMuxer$OutputFormat")
    Buf = jclass("java.nio.ByteBuffer")
    Info = jclass("android.media.MediaCodec$BufferInfo")
    mux = Muxer(out, Fmt.MUXER_OUTPUT_MPEG_4)
    tracks = []
    for path, kind in ((vpath, "video/"), (apath, "audio/")):
        ex = Extractor()
        ex.setDataSource(path)
        for i in range(ex.getTrackCount()):
            f = ex.getTrackFormat(i)
            if str(f.getString("mime")).startswith(kind):
                ex.selectTrack(i)
                tracks.append((ex, mux.addTrack(f)))
                break
        else:
            ex.release()
            raise UserError("No pude leer el video descargado.")
    mux.start()
    buf = Buf.allocate(2 * 1024 * 1024)
    info = Info()
    try:
        for ex, t in tracks:
            while True:
                n = ex.readSampleData(buf, 0)
                if n < 0:
                    break
                info.set(0, n, ex.getSampleTime(), ex.getSampleFlags())
                mux.writeSampleData(t, buf, info)
                ex.advance()
            ex.release()
    finally:
        mux.stop()
        mux.release()


def _android_video(vid, h, out_dir, hook):
    """Video para ver dentro de la app: baja video y audio por separado y los une."""
    import yt_dlp
    final = os.path.join(out_dir, f"{vid}_{h}.mp4")
    info = _dl_formats(f"https://www.youtube.com/watch?v={vid}", h, out_dir, f"{vid}_{h}", hook)
    vf, af = info
    try:
        if af:
            _vprog[vid] = {"pct": 100, "stage": "Uniendo…"}
            _mux(vf, af, final)
            for f in (vf, af):
                try:
                    os.remove(f)
                except OSError:
                    pass
        else:
            os.replace(vf, final)
    except Exception as e:  # noqa: BLE001
        raise UserError(f"No pude preparar el video: {e}") from e
    return final


def _dl_formats(url, h, out_dir, stem, hook, extra=None):
    """Descarga el mejor video H.264 (≤ h) y el audio M4A como archivos separados. Devuelve (video, audio|None)."""
    import yt_dlp
    sel = (f"bv*[height<={h}][vcodec^=avc1],ba[ext=m4a]/ba[ext=m4a]/ba")
    attempts = [sel, f"b[height<={h}][ext=mp4]/b[ext=mp4]/b"]
    last = None
    for fmt in attempts:
        o, tmp = _ydl_opts({
            "skip_download": False, "noplaylist": True, "progress_hooks": [hook], "format": fmt,
            "outtmpl": os.path.join(out_dir, f"{stem}.%(format_id)s.%(ext)s"),
            "retries": 3, "fragment_retries": 5, "concurrent_fragment_downloads": 4, "updatetime": False,
        })
        o.update(extra or {})
        try:
            with yt_dlp.YoutubeDL(o) as y:
                info = y.extract_info(url, download=True)
            rd = info.get("requested_downloads") or []
            vf = af = None
            for d in rd:
                fp = d.get("filepath")
                if not fp:
                    continue
                if d.get("vcodec") not in (None, "none"):
                    vf = fp
                    if d.get("acodec") not in (None, "none"):
                        af = None  # ya trae audio
                else:
                    af = fp
            if vf:
                return vf, af
            last = "YouTube no entregó un video compatible."
        except Exception as e:  # noqa: BLE001
            last = re.sub(r"\x1b\[[0-9;]*m", "", str(e))
        finally:
            if tmp:
                try:
                    os.remove(tmp)
                except OSError:
                    pass
    raise UserError(last or "No pude descargar el video.")


def c_ainfo(a):
    """Analiza un link (equivale a yt-dlp -J --flat-playlist)."""
    url = a["url"]
    v = _ydl_inproc(url, {"extract_flat": "in_playlist", "noplaylist": False}, 90)
    if v.get("_type") == "playlist":
        entries = [e for e in (v.get("entries") or []) if e]
        thumb = None
        th = v.get("thumbnails") or (entries[0].get("thumbnails") if entries else None) or []
        if th:
            thumb = th[-1].get("url")
        return {"playlist": True, "title": v.get("title"), "uploader": v.get("uploader") or v.get("channel"),
                "count": len(entries), "thumbnail": thumb, "heights": [1080, 720, 480, 360]}
    hs = sorted({f["height"] for f in (v.get("formats") or []) if f.get("vcodec") not in (None, "none") and f.get("height")}, reverse=True)
    return {"playlist": False, "title": v.get("title"), "uploader": v.get("uploader") or v.get("channel"),
            "duration": v.get("duration"), "thumbnail": v.get("thumbnail"), "views": v.get("view_count"), "heights": hs}


def _publish(src, kind, name, mime):
    """Guarda el archivo en Música/ONX o Películas/ONX (MediaStore). Devuelve la ruta final."""
    from java import jclass, jint
    ctx = _android_ctx()
    res = ctx.getContentResolver()
    audio = kind == "audio"
    coll = jclass("android.provider.MediaStore$Audio$Media" if audio else "android.provider.MediaStore$Video$Media").EXTERNAL_CONTENT_URI
    cv = jclass("android.content.ContentValues")()
    cv.put("_display_name", name)
    cv.put("mime_type", mime)
    cv.put("relative_path", "Music/ONX" if audio else "Movies/ONX")
    cv.put("is_pending", jint(1))
    uri = res.insert(coll, cv)
    if uri is None:
        raise UserError("Android no me dejó crear el archivo en Música/Películas.")
    pfd = res.openFileDescriptor(uri, "w")
    fd = pfd.detachFd()
    with os.fdopen(fd, "wb") as out, open(src, "rb") as f:
        while True:
            chunk = f.read(1024 * 1024)
            if not chunk:
                break
            out.write(chunk)
    cv2 = jclass("android.content.ContentValues")()
    cv2.put("is_pending", jint(0))
    res.update(uri, cv2, None, None)
    path = None
    try:
        from java import jarray
        cur = res.query(uri, jarray(jclass("java.lang.String"))(["_data"]), None, None, None)
        if cur is not None:
            if cur.moveToFirst():
                path = cur.getString(0)
            cur.close()
    except Exception:  # noqa: BLE001
        pass
    return str(path) if path else f"/storage/emulated/0/{'Music' if audio else 'Movies'}/ONX/{name}"


def _safe_name(s):
    s = re.sub(r'[\\/:*?"<>|]+', " ", s or "").strip(". ")
    return re.sub(r"\s+", " ", s)[:120] or "ONX"


def _tag_m4a(path, info, thumb_bytes):
    try:
        from mutagen.mp4 import MP4, MP4Cover
        t = MP4(path)
        title = info.get("track") or info.get("title") or ""
        artist = info.get("artist") or ", ".join(info.get("artists") or []) or info.get("uploader") or ""
        if title:
            t["\xa9nam"] = [title]
        if artist:
            t["\xa9ART"] = [artist]
        if info.get("album"):
            t["\xa9alb"] = [info["album"]]
        if info.get("release_year") or info.get("upload_date"):
            t["\xa9day"] = [str(info.get("release_year") or str(info.get("upload_date"))[:4])]
        if thumb_bytes:
            t["covr"] = [MP4Cover(thumb_bytes, imageformat=MP4Cover.FORMAT_JPEG)]
        t.save()
    except Exception as e:  # noqa: BLE001
        log(f"etiquetas M4A: {e}")


def _square_cover(url):
    """Descarga la carátula y la recorta al cuadrado del centro (JPG). Reintenta y, si la miniatura falla, prueba la de i.ytimg.com."""
    import io
    import requests
    try:
        from PIL import Image
    except ImportError:   # el Python de Windows no trae Pillow: se usa la imagen tal cual (JPG), sin recortar
        Image = None
    urls = [url] if url else []
    m = re.search(r"/vi(?:_webp)?/([\w-]{11})/", url or "")
    if m:
        urls += [f"https://i.ytimg.com/vi/{m.group(1)}/{n}.jpg" for n in ("maxresdefault", "hqdefault")]
    for u in urls:
        for attempt in range(2):
            try:
                if not _host_ok(u):
                    break
                r = requests.get(u, timeout=15)
                if r.status_code != 200 or len(r.content) < 2000 or len(r.content) > 12_000_000:
                    break
                if Image is None:
                    if r.content[:2] == b"\xff\xd8":
                        return r.content
                    break
                im = Image.open(io.BytesIO(r.content)).convert("RGB")
                w, h = im.size
                sq = min(w, h)
                im = im.crop(((w - sq) // 2, (h - sq) // 2, (w - sq) // 2 + sq, (h - sq) // 2 + sq))
                if sq > 800:
                    im = im.resize((800, 800))
                b = io.BytesIO()
                im.save(b, "JPEG", quality=92)
                return b.getvalue()
            except Exception as e:  # noqa: BLE001
                log(f"carátula ({attempt + 1}): {str(e)[:100]}")
    return None


def _cover_dir():
    d = os.path.join(os.path.dirname(COOKIES or ".") or ".", "covers")
    os.makedirs(d, exist_ok=True)
    return d


def _cover_key(path):
    import hashlib
    return hashlib.md5(os.path.basename(path).lower().encode("utf-8", "replace")).hexdigest()


def _cover_file(path):
    return os.path.join(_cover_dir(), _cover_key(path) + ".jpg")


def _cover_embedded(path):
    """Carátula incrustada en el archivo (M4A/MP3/FLAC/OGG) o None."""
    try:
        import mutagen
        f = mutagen.File(path)
        if f is None:
            return None
        tags = getattr(f, "tags", None)
        if f.__class__.__name__ == "MP4" and tags and tags.get("covr"):
            return bytes(tags["covr"][0])
        if tags is not None and hasattr(tags, "getall"):
            ap = tags.getall("APIC")
            if ap:
                return ap[0].data
        if getattr(f, "pictures", None):
            return f.pictures[0].data
    except Exception as e:  # noqa: BLE001
        log(f"carátula incrustada: {str(e)[:80]}")
    return None


def _cover_store(path, data):
    try:
        with open(_cover_file(path), "wb") as fh:
            fh.write(data)
        return True
    except OSError:
        return False


def c_covers(a):
    """Carátulas guardadas en el teléfono de las canciones descargadas: {ruta: enlace local}.
    Sin `fetch` solo usa lo que ya hay (rápido, sin internet). Con `fetch` baja las que faltan
    (miniatura guardada o, si no hay, la de la búsqueda en YouTube Music)."""
    out, fetched = {}, 0
    for it in (a.get("items") or [])[:60]:
        path = it.get("path") or ""
        if not path or not os.path.isfile(path):
            continue
        cf = _cover_file(path)
        if not os.path.isfile(cf) or os.path.getsize(cf) < 1000:
            data = _cover_embedded(path)
            if not data and a.get("fetch"):
                data = _square_cover(it.get("thumb") or "")
                if not data and (it.get("title") or "").strip():
                    try:
                        q = f"{it.get('artist') or ''} {it['title']}".strip()
                        for t in tracks(yt().search(q, filter="songs", limit=3))[:1]:
                            data = _square_cover(t.get("thumb") or "")
                    except Exception as e:  # noqa: BLE001
                        log(f"carátula por búsqueda: {str(e)[:80]}")
                if data:
                    fetched += 1
            if data:
                _cover_store(path, data)
        if os.path.isfile(cf) and os.path.getsize(cf) >= 1000:
            out[path] = _register("file:" + cf, {})
    return {"covers": out, "fetched": fetched}


# ---------------------------------------------------------------- Spotify (solo datos públicos de la lista)
def c_spimport(a):
    """Lee una playlist, álbum o canción pública de Spotify por su enlace (título, artistas y duración).
    No usa cuenta ni descarga nada de Spotify: después ONX busca cada tema en YouTube Music."""
    import requests
    u = (a.get("url") or "").strip()
    m = re.search(r"open\.spotify\.com/(?:intl-[a-z]+/)?(playlist|album|track)/([A-Za-z0-9]+)", u)
    if not m:
        raise UserError("Pega un enlace de Spotify de una playlist o un álbum (open.spotify.com/playlist/…).")
    kind, sid = m.groups()
    try:
        r = requests.get(f"https://open.spotify.com/embed/{kind}/{sid}", headers={"User-Agent": _YTX_UA_WEB, "Accept-Language": "es"}, timeout=15)
    except Exception as e:  # noqa: BLE001
        raise UserError("No se pudo conectar con Spotify. Revisa tu internet.") from e
    mm = re.search(r'<script id="__NEXT_DATA__" type="application/json">(.*?)</script>', r.text, re.S)
    if r.status_code != 200 or not mm:
        raise UserError("Spotify no entregó esa lista (¿es privada?). Solo funcionan listas públicas.")
    try:
        e = json.loads(mm.group(1))["props"]["pageProps"]["state"]["data"]["entity"]
    except (KeyError, ValueError) as ex:
        raise UserError("No pude leer la lista de Spotify (cambió su formato).") from ex
    tl = e.get("trackList")
    if not tl:
        tl = [{"title": e.get("title") or e.get("name"), "subtitle": e.get("subtitle") or "", "duration": e.get("duration")}] if kind == "track" else []
    items = [{"title": x.get("title") or "", "artist": re.sub(r"\s+", " ", (x.get("subtitle") or "").replace("\xa0", " ")).strip(),
              "duration": int((x.get("duration") or 0) / 1000)} for x in tl if x.get("title")]
    cover = ""
    try:
        srcs = (e.get("coverArt") or {}).get("extractedColors") and (e.get("coverArt") or {}).get("sources") or (e.get("coverArt") or {}).get("sources") or []
        cover = (srcs[-1] if srcs else {}).get("url", "")
    except Exception:  # noqa: BLE001
        cover = ""
    if not items:
        raise UserError("La lista está vacía o Spotify no la muestra.")
    return {"name": e.get("name") or e.get("title") or "Playlist de Spotify", "kind": kind, "cover": cover, "tracks": items}


def _norm_t(x):
    x = re.sub(r"\(.*?\)|\[.*?\]|feat\.?.*$|ft\.?.*$|- .*remaster.*$", " ", (x or "").lower())
    return " ".join(re.findall(r"\w+", x, flags=re.U))


def _na(x):
    """Texto en minúsculas, sin tildes ni signos, para comparar nombres."""
    import unicodedata
    x = unicodedata.normalize("NFKD", x or "").encode("ascii", "ignore").decode().lower()
    return " ".join(re.findall(r"[a-z0-9]+", x))


# palabras que delatan otra versión de la canción (cover, remix, en vivo…)
_VER_BAD = ("cover", "karaoke", "tribute", "tributo", "instrumental", "sped up", "speed up", "slowed", "nightcore", "reverb",
            "8d", "mashup", "bass boosted", "lofi", "lo fi", "remix", "live", "en vivo", "acoustic", "acustica", "acustico",
            "unplugged", "version", "demo", "radio edit", "extended", "piano", "orchestral", "reinterpretacion", "reimagined")


def _ver_flags(title):
    s = " " + _na(title) + " "
    return {w for w in _VER_BAD if f" {w} " in s}


def _artist_split(a):
    parts = re.split(r"\s*(?:,|;|&|\bx\b|\bfeat\.?|\bft\.?|\bcon\b|\bwith\b)\s*", a or "", flags=re.I)
    return [p for p in (_na(x) for x in parts) if p]


def _artist_rank(q_artist, c_artist):
    """None = no se pidió artista; 2 = coincide el principal; 1 = coincide otro; 0 = es otra persona."""
    qs = _artist_split(q_artist)
    if not qs:
        return None
    cj = " " + _na(c_artist) + " "
    toks = set(cj.split())
    hit = lambda q: f" {q} " in cj or all(w in toks for w in q.split())
    if hit(qs[0]):
        return 2
    return 1 if any(hit(q) for q in qs[1:]) else 0


def _match(title, artist, dur, album, t, maxdd=15):
    """Puntaje de un resultado de YouTube Music frente a lo que se pidió, o None si no es la misma canción:
    otro artista (cover), otra versión (remix, en vivo, karaoke…) o duración distinta."""
    tt, ct = set(_norm_t(title).split()), set(_norm_t(t.get("title")).split())
    if not tt or not ct:
        return None
    sim = len(tt & ct) / len(tt | ct)
    if sim < 0.6:
        return None
    ar = _artist_rank(artist, t.get("artist"))
    if ar == 0:
        return None
    sc = sim * 3 + (ar or 0)
    d = t.get("duration") or 0
    if dur and d:
        dd = abs(d - dur)
        if dd > maxdd:
            return None
        sc += 1.5 if dd <= 3 else 0.7 if dd <= 8 else -0.5
    qf, cf = _ver_flags(title), _ver_flags(t.get("title"))
    if cf - qf:
        return None
    if qf - cf:
        sc -= 1.5
    if album and t.get("album"):
        ta, tb = set(_norm_t(album).split()), set(_norm_t(t["album"]).split())
        if ta and tb and len(ta & tb) / len(ta | tb) >= 0.6:
            sc += 0.6
    if t.get("video"):
        sc -= 1.0
    return sc


def _need(artist):
    return 4.0 if _artist_split(artist) else 3.0


def c_spmatch(a):
    """Busca en YouTube Music la canción que corresponde a un tema de Spotify o de un CSV. Es estricta: exige el mismo artista
    y una duración parecida, y descarta covers, remixes, versiones en vivo y karaokes (mejor que falte a que suene otra)."""
    title, artist, dur = a.get("title") or "", a.get("artist") or "", int(a.get("duration") or 0)
    album = a.get("album") or ""
    first = re.split(r"[,;&]", artist)[0].strip() if artist else ""
    best, score, seen = None, -9.0, set()
    queries = []
    for q in (f"{first} {title}".strip(), f"{title} {first} {album}".strip(), title):
        if q and q not in queries:
            queries.append(q)
    for q in queries:
        try:
            res = tracks(yt().search(q, filter="songs", limit=8))
        except Exception as e:  # noqa: BLE001
            if any(k in str(e) for k in ("HTTPSConnectionPool", "Max retries", "NameResolution", "timed out")):
                raise
            res = []
        for t in res:
            if t["id"] in seen:
                continue
            seen.add(t["id"])
            sc = _match(title, artist, dur, album, t)
            if sc is not None and sc > score:
                best, score = t, sc
        if best and score >= 5.5:
            break
    if not (best and score >= _need(artist)):
        # Respaldo: sencillos que YouTube Music no pone en «Canciones» (salen como álbum, a veces con otro título entre paréntesis)
        try:
            y = yt()
            als = y.search(f"{title} {first}".strip(), filter="albums", limit=5)
            tw = set(_norm_t(title).split())
            ok = lambda al: _artist_rank(artist, artists_of(al)[0]) != 0 and bool(tw) and len(tw & set(_norm_t(al.get("title")).split())) / len(tw | set(_norm_t(al.get("title")).split())) >= 0.6
            for t in _album_songs(y, als, ok):
                if t["id"] in seen:
                    continue
                seen.add(t["id"])
                sc = _match(title, artist, dur, album, t)
                if sc is not None and sc > score:
                    best, score = t, sc
        except Exception as e:  # noqa: BLE001
            if any(k in str(e) for k in ("HTTPSConnectionPool", "Max retries", "NameResolution", "timed out")):
                raise
    return {"track": best if best and score >= _need(artist) else None, "score": round(score, 2)}


_dls = {}
_dls = {}


class _Cancelled(Exception):
    pass


def _fmt_speed(b):
    if not b:
        return ""
    for u in ("B/s", "KB/s", "MB/s", "GB/s"):
        if b < 1024 or u == "GB/s":
            return f"{b:.1f} {u}" if u != "B/s" else f"{b:.0f} {u}"
        b /= 1024


def _fmt_eta(s):
    if s is None:
        return ""
    s = int(s)
    return f"{s // 60}:{s % 60:02d}"


def _mp4_complete(path, size):
    """Recorre los bloques principales de un MP4/M4A: si alguno se sale del final del archivo, la descarga quedó cortada."""
    import struct
    try:
        with open(path, "rb") as f:
            pos = 0
            while pos < size:
                f.seek(pos)
                h = f.read(16)
                if len(h) < 8:
                    return False
                n, typ = struct.unpack(">I4s", h[:8])
                if n == 1 and len(h) >= 16:
                    n = struct.unpack(">Q", h[8:16])[0]
                elif n == 0:
                    return True          # «hasta el final del archivo»
                if n < 8 or pos + n > size:
                    return False
                pos += n
        return pos == size
    except OSError:
        return False


def _check_audio(path, expected=None):
    """Comprueba que un audio descargado existe, no está vacío, se puede leer y dura lo que debe. -> (ok, motivo)"""
    try:
        size = os.path.getsize(path)
    except (OSError, TypeError):
        return False, "el archivo no existe"
    if size < 20000:
        return False, "el archivo está vacío"
    if not str(path).lower().endswith((".m4a", ".mp4")):
        return True, ""
    if not _mp4_complete(path, size):
        return False, "el archivo está cortado"
    try:
        from mutagen.mp4 import MP4
        n = float(MP4(path).info.length or 0)
    except Exception as e:  # noqa: BLE001
        return False, "no se puede leer (" + str(e)[:50] + ")"
    if n <= 0:
        return False, "no tiene audio"
    try:
        exp = float(expected or 0)
    except (TypeError, ValueError):
        exp = 0
    if exp and abs(n - exp) > max(4.0, exp * 0.03):
        return False, f"dura {n:.0f} s y debía durar {exp:.0f} s"
    return True, ""


def _publish_checked(src, kind, name, mime):
    """Guarda en Música/Películas y comprueba que el archivo final tiene el mismo tamaño que el original (si no, reintenta una vez)."""
    want = os.path.getsize(src)
    for attempt in (1, 2):
        final = _publish(src, kind, name, mime)
        try:
            got = os.path.getsize(final)
        except OSError:
            got = -1
        if got == want:
            return final
        log(f"publicar {name}: tamaño {got} ≠ {want} (intento {attempt})")
        try:
            os.remove(final)
        except OSError:
            pass
    raise UserError("No se pudo guardar la canción completa en tu teléfono. Revisa el espacio libre y vuelve a intentarlo.")


def _dl_one(st, url, quality, tmpdir, playlist_title=""):
    import yt_dlp
    audio = quality == "audio"
    h = int(quality) if str(quality).isdigit() else 1080
    part = {"video": 0}

    def hook(d):
        if st["cancel"]:
            raise _Cancelled()
        if d.get("status") == "downloading":
            tot = d.get("total_bytes") or d.get("total_bytes_estimate") or 0
            pct = (d.get("downloaded_bytes", 0) / tot * 100) if tot else 0
            isv = (d.get("info_dict") or {}).get("vcodec") not in (None, "none")
            if audio:
                st["progress"] = pct * 0.97
            else:
                st["progress"] = pct * 0.9 if isv else 90 + pct * 0.08
            st["phase"] = "video" if isv else "audio"
            st["status"] = "downloading"
            st["speed"] = _fmt_speed(d.get("speed"))
            st["eta"] = _fmt_eta(d.get("eta"))
        elif d.get("status") == "finished":
            st["status"] = "processing"
            st["speed"] = st["eta"] = ""
    stem = "dl"
    meta = {}
    if audio:
        o, tmp = _ydl_opts({
            "skip_download": False, "noplaylist": True, "progress_hooks": [hook],
            "format": "140/ba[ext=m4a]/ba", "outtmpl": os.path.join(tmpdir, "a.%(ext)s"),
            "retries": 3, "fragment_retries": 5, "concurrent_fragment_downloads": 4, "updatetime": False,
        })
        path, why = None, ""
        try:
            for attempt in (1, 2):   # se comprueba el archivo; si quedó incompleto o dañado, se baja una vez más
                with yt_dlp.YoutubeDL(o) as y:
                    info = y.extract_info(url, download=True)
                meta = info
                path = (info.get("requested_downloads") or [{}])[0].get("filepath")
                ok, why = _check_audio(path, meta.get("duration"))
                if ok:
                    break
                log(f"descarga {url[-20:]} intento {attempt}: {why}")
                if path:
                    try:
                        os.remove(path)
                    except OSError:
                        pass
                path = None
                st["progress"] = 0
        finally:
            if tmp:
                try:
                    os.remove(tmp)
                except OSError:
                    pass
        if not path or not os.path.isfile(path):
            raise UserError(f"La descarga quedó incompleta ({why or 'sin archivo'}). Revisa tu conexión y vuelve a intentarlo.")
        st["title"] = meta.get("track") or meta.get("title") or st["title"]
        st["thumbnail"] = meta.get("thumbnail") or st["thumbnail"]
        st["status"] = "processing"
        cover = _square_cover(meta.get("thumbnail")) if meta.get("thumbnail") else None
        _tag_m4a(path, meta, cover)
        artist = meta.get("artist") or ", ".join(meta.get("artists") or [])
        base = _safe_name((artist + " - " if artist else "") + (meta.get("track") or meta.get("title") or "ONX"))
        final = _publish_checked(path, "audio", base + ".m4a", "audio/mp4")
        if cover:
            _cover_store(final, cover)   # copia local de la carátula: se ve sin internet y en la notificación
        return final, meta
    vf, af = _dl_formats(url, h, tmpdir, "v", hook)
    st["status"] = "processing"
    st["progress"] = 98
    info = _ydl_inproc(url, {"noplaylist": True}, 60) if not meta else meta
    final = os.path.join(tmpdir, "final.mp4")
    if af:
        _mux(vf, af, final)
    else:
        final = vf
    ht = info.get("height") or h
    base = _safe_name(f"{info.get('title') or 'video'} [{ht}p]")
    return _publish(final, "video", base + ".mp4", "video/mp4"), info


def _dl_run(st, a):
    import shutil
    import tempfile
    url, quality, playlist = a["url"], a.get("quality", "best"), bool(a.get("playlist"))
    tmpbase = os.path.join(os.path.dirname(COOKIES) if COOKIES else tempfile.gettempdir(), "tmp")
    os.makedirs(tmpbase, exist_ok=True)
    try:
        urls = [url]
        if playlist:
            v = _ydl_inproc(url, {"extract_flat": "in_playlist", "noplaylist": False}, 120)
            urls = []
            for e in v.get("entries") or []:
                if e and (e.get("url") or e.get("id")):
                    u = e.get("url") or ""
                    urls.append(u if u.startswith("http") else f"https://www.youtube.com/watch?v={e.get('id')}")
        errs = 0
        for i, u in enumerate(urls):
            if st["cancel"]:
                raise _Cancelled()
            tmpdir = tempfile.mkdtemp(dir=tmpbase)
            try:
                st["progress"] = 0
                path, meta = _dl_one(st, u, quality, tmpdir)
                st["file"] = path
                st["items_done"] += 1
                st["meta"] = {"title": meta.get("track") or meta.get("title") or "", "thumbnail": meta.get("thumbnail") or "",
                              "uploader": meta.get("uploader") or "", "duration": meta.get("duration") or 0}
                st["new_files"].append({"file": path, **st["meta"]})
            except _Cancelled:
                raise
            except Exception as e:  # noqa: BLE001
                errs += 1
                log(f"descarga {u}: {traceback.format_exc()[-1200:]}")
                if not playlist:
                    raise
                st["error"] = re.sub(r"\x1b\[[0-9;]*m", "", str(e))
            finally:
                shutil.rmtree(tmpdir, ignore_errors=True)
        if st["items_done"] == 0 and errs:
            raise UserError(st.get("error") or "No pude descargar nada.")
        st["status"] = "done"
        st["progress"] = 100
    except _Cancelled:
        st["status"] = "cancelled"
    except UserError as e:
        st["status"], st["error"] = "error", str(e)
    except Exception as e:  # noqa: BLE001
        log(f"descarga: {traceback.format_exc()[-1500:]}")
        text = re.sub(r"\x1b\[[0-9;]*m", "", str(e)) or e.__class__.__name__
        st["status"], st["error"] = "error", text
    finally:
        st["speed"] = st["eta"] = ""


def c_dl_start(a):
    st = {"status": "downloading", "phase": "", "progress": 0, "speed": "", "eta": "", "title": "", "thumbnail": "",
          "file": None, "items_done": 0, "error": None, "cancel": False, "new_files": [], "sent": 0}
    _dls[a["id"]] = st
    threading.Thread(target=_dl_run, args=(st, a), daemon=True).start()
    return {}


def c_dl_status(a):
    st = _dls.get(a["id"])
    if not st:
        raise UserError("Descarga desconocida")
    new = st["new_files"][st["sent"]:]
    st["sent"] = len(st["new_files"])
    out = {k: v for k, v in st.items() if k not in ("cancel", "new_files", "sent", "meta")}
    out["new_files"] = new
    return out


def c_dl_cancel(a):
    st = _dls.get(a["id"])
    if st:
        st["cancel"] = True
    return {}


COMMANDS = {
    "apre": c_apre, "aplay": c_aplay, "vpre": c_vpre, "fetch": c_fetch, "ainfo": c_ainfo, "dl_start": c_dl_start, "dl_status": c_dl_status, "dl_cancel": c_dl_cancel, "songof": c_songof, "trackinfo": c_trackinfo, "sharecreate": c_sharecreate, "shareget": c_shareget, "savepng": c_savepng, "trackinfos": c_trackinfos, "songfix": c_songfix, "vfetch": c_vfetch, "vprog": c_vprog, "jslog": c_jslog, "vstat": c_vstat, "vsearch": c_vsearch, "vrelated": c_vrelated, "vhome": c_vhome, "vinfo": c_vinfo, "vchannel": c_vchannel, "vplaylist": c_vplaylist,
    "status": c_status, "search": c_search, "artist": c_artist, "album": c_album, "playlist": c_playlist,
    "appupd": c_appupd, "winupd": c_winupd, "winupd_state": c_winupd_state, "check": c_check, "covers": c_covers, "spimport": c_spimport, "spmatch": c_spmatch, "liked": c_liked, "library": c_library, "libextra": c_libextra, "accounts": c_accounts, "setaccount": c_setaccount, "radio": c_radio, "lyrics": c_lyrics, "rate": c_rate,
}


# ----------------------------------------------------------------- modo de prueba (sin internet)
def fake(cmd, a):
    time.sleep(0.25)
    cols = ["#ff2a55", "#7b2ff7", "#ff8a5c", "#1db9a0", "#e0b400", "#3a7bff"]
    audio = os.environ.get("ONX_FAKE_AUDIO")
    def t(i, title, artist="Artista Demo", album="Álbum Demo", dur=200):
        return {"id": f"{audio}?v={i}" if audio else f"vid{i:03d}", "title": title, "artist": artist, "artistId": "UCdemo", "album": album, "albumId": "MPREdemo",
                "duration": dur + i * 7, "thumb": "", "explicit": i % 5 == 0, "liked": i % 3 == 0, "color": cols[i % len(cols)]}
    names = ["Neón en la ciudad", "Medianoche", "Ruta 68", "Cristal", "Eco", "Satélite", "Marea alta", "Polvo de estrellas",
             "Viento sur", "Aurora", "Kilómetro cero", "Luz de freno"]
    songs = [t(i, n) for i, n in enumerate(names)]
    if cmd == "status":
        return {"auth": True}
    if cmd == "search":
        return {"top": dict(songs[0], kind="song"), "songs": songs[:8],
                "artists": [{"kind": "artist", "id": "UCdemo", "title": "Artista Demo", "sub": "1,2 M suscriptores", "thumb": ""},
                            {"kind": "artist", "id": "UCdemo2", "title": "La Banda", "sub": "Artista", "thumb": ""}],
                "albums": [{"kind": "album", "id": f"MPRE{i}", "title": f"Álbum {i + 1}", "sub": f"Álbum · Artista Demo · 202{i}", "thumb": ""} for i in range(5)],
                "playlists": [{"kind": "playlist", "id": f"PL{i}", "title": f"Lo mejor de {i + 2}000s", "sub": "YouTube Music · 50", "thumb": ""} for i in range(4)]}
    if cmd == "artist":
        return {"name": "Artista Demo", "thumb": "", "description": "Artista de prueba.", "subscribers": "1,2 M", "songs": songs[:5],
                "albums": [{"kind": "album", "id": f"MPRE{i}", "title": f"Álbum {i + 1}", "sub": f"Álbum · 20{10 + i}", "thumb": ""} for i in range(10)],
                "singles": [{"kind": "album", "id": f"MPRS{i}", "title": f"Sencillo {i + 1}", "sub": "Sencillo", "thumb": ""} for i in range(3)], "related": [], "radioId": None, "songsPlaylist": None}
    if cmd in ("album", "playlist", "liked"):
        title = {"album": "Álbum Demo", "playlist": "Playlist Demo", "liked": "Me gusta"}[cmd]
        return {"kind": "album" if cmd == "album" else "playlist", "title": title, "thumb": "", "artist": "Artista Demo",
                "sub": f"{'Álbum' if cmd == 'album' else 'Playlist'} · Artista Demo · 2024", "playlistId": "PLdemo", "tracks": songs}
    if cmd == "library":
        return {"playlists": [{"kind": "playlist", "id": f"PLlib{i}", "title": n, "sub": "Tú", "thumb": ""} for i, n in enumerate(["Para entrenar", "Chill", "Viaje en auto"])]}
    if cmd == "radio":
        return {"tracks": songs[4:12], "lyrics": "MPLYdemo"}
    if cmd == "lyrics":
        lines = ["Las luces de la ciudad", "se encienden al pasar", "y tú cantando al ritmo", "de un sueño sin final", "",
                 "Neón en la ciudad", "brillando sin parar", "corremos por la noche", "nadie nos va a alcanzar"]
        return {"lines": [{"t": 4 + i * 3.2, "text": l} for i, l in enumerate(lines)], "text": "", "synced": True, "source": "Fuente: Demo"}
    if cmd == "rate":
        return {"liked": bool(a.get("like"))}
    if cmd == "fetch":
        return c_fetch(a)
    vtitles = ["Cómo hacer pan casero en 10 minutos", "Viaje por la Patagonia en 4K", "Top 10 jugadas del año", "Review: el nuevo teléfono",
               "Lo-fi para estudiar 📚", "Documental: el océano profundo", "Aprende Rust desde cero", "Concierto en vivo completo",
               "Receta de empanadas chilenas", "Los mejores goles 2026", "Tutorial de Photoshop", "Música para relajarse 3 horas"]
    vids = [{"kind": "video", "id": f"v{i:010d}", "title": t, "channel": ["Canal Demo", "ONX TV", "Viajero", "Gamer Pro"][i % 4],
             "channelId": "UCx", "duration": 180 + i * 97, "views": 12000 * (i + 1) ** 2, "thumb": "", "live": False} for i, t in enumerate(vtitles)]
    if cmd in ("vhome", "vsearch", "vrelated"):
        return {"videos": vids if cmd != "vrelated" else vids[3:], "source": "Basado en lo que viste"}
    if cmd == "vprog":
        return c_vprog(a)
    if cmd == "songof":
        return {"id": a["id"]}
    if cmd == "jslog":
        return c_jslog(a)
    if cmd == "vfetch":
        for i in range(5):
            _vprog[a["id"]] = {"pct": i * 25, "stage": "Descargando imagen…"}; time.sleep(0.4)
        _vprog[a["id"]] = {"pct": 100, "stage": "Listo"}
        return {"video": _register(os.environ.get("ONX_FAKE_VFILE", ""), {})}
    if cmd == "vinfo" and os.environ.get("ONX_FAKE_HLS"):
        return {"id": a["id"], "title": "Video HLS de prueba", "channel": "Viajero", "views": 1000, "duration": 20, "chapters": [], "description": "",
                "video": _register(os.environ["ONX_FAKE_HLS"], {}), "audio": None, "vtype": "hls", "atype": "file", "height": 360, "heights": [360], "sponsor": []}
    if cmd == "vinfo" and os.environ.get("ONX_FAKE_Q"):
        base = os.environ["ONX_FAKE_Q"]
        out = [{"h": hh, "url": _register(f"{base}{'&' if '?' in base else '?'}h={hh}", {})} for hh in (1080, 720, 480, 360)]
        want = int(a.get("height") or 720)
        pick = next((x for x in out if x["h"] <= want), out[-1])
        return {"id": a["id"], "title": "Video de prueba con calidades", "channel": "Viajero", "views": 1000, "duration": 20, "chapters": [], "description": "",
                "streams": out, "video": pick["url"], "height": pick["h"], "heights": [1080, 720, 480, 360], "vtype": "file",
                "muxed": [{"h": 360, "url": _register(os.environ.get("ONX_FAKE_MUX", ""), {}), "type": "file"}] if os.environ.get("ONX_FAKE_MUX") else [],
                "audio": _register(os.environ.get("ONX_FAKE_AUDIO", ""), {}), "atype": "file", "sponsor": []}
    if cmd == "vinfo":
        v = os.environ.get("ONX_FAKE_VIDEO", ""); au = os.environ.get("ONX_FAKE_AUDIO", "")
        return {"id": a["id"], "title": "Viaje por la Patagonia en 4K", "channel": "Viajero", "channelId": "UCx", "views": 1834000, "likes": 52000,
                "date": "20260315", "description": "Un recorrido por los paisajes más impresionantes del sur.\n\n00:00 Intro\n00:05 Torres del Paine",
                "duration": 20, "thumb": "", "chapters": [{"t": 0, "title": "Intro"}, {"t": 5, "title": "Torres del Paine"}],
                "video": _register(v, {}) if v else "", "audio": _register(au, {}) if au else None, "height": 720, "heights": [1080, 720, 480, 360],
                "sponsor": [{"start": 8, "end": 11, "category": "sponsor"}]}
    raise UserError("Comando desconocido")


_NET_WORDS = ("Connection aborted", "RemoteDisconnected", "Connection reset", "ConnectionError", "HTTPSConnectionPool", "Max retries",
              "NameResolution", "timed out", "Read timed out", "ConnectTimeout", "ReadTimeout", "Temporary failure", "EOF occurred")
_NO_RETRY = {"dl_start", "dl_cancel", "rate", "fetch", "vfetch", "aplay", "jslog", "vprog", "vstat", "status", "dl_status"}


def _is_net_err(text):
    return any(w in text for w in _NET_WORDS)


def _run_retry(cmd, fn, args):
    """Si se corta la conexión (típico: YouTube cierra una conexión reutilizada) se repite solo, hasta 2 veces."""
    for n in range(3):
        try:
            return fn(args)
        except UserError:
            raise
        except Exception as e:  # noqa: BLE001
            if cmd in _NO_RETRY or n == 2 or not _is_net_err(str(e) or e.__class__.__name__):
                raise
            log(f"{cmd}: conexión cortada, reintento {n + 1}: {str(e)[:120]}")
            try:
                if _yt is not None:
                    _yt._session.close()  # descarta las conexiones viejas
            except Exception:  # noqa: BLE001
                pass
            time.sleep(0.4 * (n + 1))


def handle(msg):
    rid = msg.get("id")
    cmd = msg.get("cmd")
    args = msg.get("args") or {}
    t0 = time.time()
    try:
        if FAKE:
            data = fake(cmd, args)
        else:
            fn = COMMANDS.get(cmd)
            if not fn:
                raise UserError(f"Comando desconocido: {cmd}")
            data = _run_retry(cmd, fn, args)
        send({"id": rid, "ok": True, "data": data})
        if cmd not in ("vprog", "vstat", "status"):
            log(f"{cmd} ok {time.time() - t0:.1f}s")
    except UserError as e:
        log(f"{cmd} error {time.time() - t0:.1f}s: {e}")
        send({"id": rid, "ok": False, "error": str(e)})
    except Exception as e:  # noqa: BLE001
        text = str(e) or e.__class__.__name__
        if _is_net_err(text):
            text = "Se cortó la conexión con YouTube. Toca «Reintentar»; si sigue pasando, revisa tu internet."
        elif "401" in text or "403" in text:
            text = "YouTube Music rechazó la sesión. Renueva la sesión en Ajustes."
            global _yt_auth, _yt_retry
            if COOKIES and _yt_auth:
                _yt_auth, _yt_retry = False, 0   # se vuelve a comprobar en la próxima llamada
        log(f"{cmd} EXCEPCIÓN {time.time() - t0:.1f}s: {traceback.format_exc()[-1500:]}")
        send({"id": rid, "ok": False, "error": text, "trace": traceback.format_exc()[-1500:]})


def main():
    _start_proxy()
    try:
        import yt_dlp.version as _v
        log(f"--- motor iniciado · yt-dlp interno {_v.__version__} · deno {'sí' if __import__('shutil').which('deno') else 'NO'} · yt-dlp programa {'sí' if __import__('shutil').which('yt-dlp') else 'NO'}")
    except Exception as e:  # noqa: BLE001
        log(f"--- motor iniciado · yt-dlp interno NO disponible: {e}")
    send({"id": 0, "ok": True, "data": {"ready": True, "fake": FAKE}})
    if not FAKE:
        threading.Thread(target=_warm, daemon=True).start()
        threading.Thread(target=lambda: (yt(), None), daemon=True).start()
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            msg = json.loads(line)
        except ValueError:
            continue
        # Cada petición en su hilo: una búsqueda lenta no bloquea a las demás
        threading.Thread(target=handle, args=(msg,), daemon=True).start()


def serve(port_file=None):
    """Modo Android: el motor corre dentro de la app y habla por HTTP local (127.0.0.1, puerto al azar + clave)."""
    import http.server
    import secrets
    token = secrets.token_hex(16)

    class H(http.server.BaseHTTPRequestHandler):
        def log_message(self, *a):
            pass

        def do_POST(self):
            import hmac
            if not hmac.compare_digest(self.headers.get("X-ONX-Token") or "", token) or self.path != "/cmd":
                self.send_response(403)
                self.end_headers()
                return
            try:
                n = int(self.headers.get("Content-Length") or 0)
                if n < 0 or n > 2_000_000:
                    raise ValueError("tamano")
                msg = json.loads(self.rfile.read(n) or b"{}")
            except ValueError:
                self.send_response(400)
                self.end_headers()
                return
            _tl.sink = out = []
            try:
                handle(msg)
                payload = out[-1] if out else {"id": msg.get("id"), "ok": False, "error": "Sin respuesta"}
                body = json.dumps(payload, ensure_ascii=False, default=str).encode("utf-8")
            except BaseException as e:  # noqa: BLE001
                log(f"serve EXCEPCIÓN: {traceback.format_exc()[-1500:]}")
                body = json.dumps({"id": msg.get("id"), "ok": False, "error": f"Error del motor: {e}"}).encode("utf-8")
            finally:
                _tl.sink = None
            self.send_response(200)
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

    class S(http.server.ThreadingHTTPServer):
        daemon_threads = True

    srv = S(("127.0.0.1", 0), H)
    info = {"port": srv.server_address[1], "token": token}
    if port_file:
        tmp = port_file + ".tmp"
        with open(tmp, "w") as f:
            json.dump(info, f)
        os.replace(tmp, port_file)
    _start_proxy()
    if not FAKE:
        threading.Thread(target=_warm, daemon=True).start()
        threading.Thread(target=lambda: (yt(), None), daemon=True).start()
    log(f"--- motor Android iniciado en puerto {info['port']}")
    srv.serve_forever()


def start_android(files_dir):
    """Lo llama Kotlin (Chaquopy) al abrir la app. files_dir = carpeta privada de la app."""
    files_dir = os.path.join(files_dir, ".onx")
    os.makedirs(files_dir, exist_ok=True)
    os.environ.setdefault("ONX_LOG", os.path.join(files_dir, "engine.log"))
    threading.Thread(target=serve, args=(os.path.join(files_dir, "engine.json"),), daemon=True).start()


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "serve":
        serve(sys.argv[2] if len(sys.argv) > 2 else None)
    else:
        main()
