//! Servidor HTTP local (solo 127.0.0.1) que sirve la interfaz, la API y los videos
//! para el reproductor (con soporte de Range para poder adelantar en archivos grandes).

use crate::util::{self, Config, Tool};
use crate::{login, music, ytdlp};
use serde_json::{json, Value};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

const INDEX: &str = include_str!("../../ui/index.html");
const MINI: &str = include_str!("../../ui/mini.html");
const HLSJS: &str = include_str!("../../ui/hls.min.js");

pub struct App {
    pub token: String,
    pub host: String,
    pub cfg: Mutex<Config>,
    pub tool: Mutex<Option<Tool>>,
    pub jobs: ytdlp::Shared,
    pub login: Mutex<Value>,
    pub login_ctl: Mutex<Arc<login::Control>>,
    /// Detección de herramientas (se calcula una vez al iniciar, no en cada consulta).
    pub tools: Mutex<Value>,
    pub updating: Mutex<Value>,
    pub music: music::Music,
    /// Renovación silenciosa de la sesión de YouTube en curso (Windows).
    pub refreshing: std::sync::atomic::AtomicBool,
    /// Pedido de renovar ya (lo manda la interfaz cuando YouTube rechaza la sesión).
    pub refresh_now: std::sync::atomic::AtomicBool,
}

fn detect_tools(app: &App) {
    #[cfg(target_os = "android")]
    {
        // Android: yt-dlp, FFmpeg (MediaMuxer) y QuickJS vienen dentro de la app
        *app.tools.lock().unwrap() = json!({"ytdlp": "incluido", "bundled": true, "ffmpeg": true, "deno": true, "browser": "WebView", "ready": true});
        *app.tool.lock().unwrap() = Some(Tool { program: String::new(), prefix: vec![], version: "incluido".into(), bundled: true });
        return;
    }
    #[cfg(not(target_os = "android"))]
    {
        let tool = util::find_ytdlp();
        *app.tools.lock().unwrap() = json!({
            "ytdlp": tool.as_ref().map(|t| t.version.clone()),
            "bundled": tool.as_ref().map(|t| t.bundled).unwrap_or(false),
            "ffmpeg": util::find_ffmpeg().is_some(),
            "deno": util::find_deno().is_some(),
            "browser": login::find_browser().map(|b| b.0),
            "ready": true,
        });
        *app.tool.lock().unwrap() = tool;
    }
}

/// Mantiene viva la sesión de YouTube en Windows: al abrir ONX, cada rato y cuando YouTube la rechaza, la renueva sola
/// desde el perfil del navegador de ONX (sin ventanas), para que no haya que «recargar la sesión» a mano.
#[cfg(not(target_os = "android"))]
fn session_keeper(app: Arc<App>) {
    use std::sync::atomic::Ordering::Relaxed;
    const MAX_AGE: u64 = 50 * 60;   // las cookies exportadas duran pocas horas: se renuevan antes de que mueran
    let mut fail_until = 0u64;
    std::thread::sleep(std::time::Duration::from_millis(800));
    loop {
        let wait = (|| -> u64 {
            let cp = util::cookies_path();
            let Ok(meta) = std::fs::metadata(&cp) else { return 120 };   // sin sesión: no hay nada que renovar
            if app.login.lock().unwrap()["state"] == "running" { return 30; }   // el usuario está iniciando sesión
            let age = meta.modified().ok().and_then(|m| m.elapsed().ok()).map(|d| d.as_secs()).unwrap_or(u64::MAX);
            let forced = app.refresh_now.load(Relaxed);
            let now = util::now();
            if !forced && now < fail_until { return 120; }
            // el motor de música avisa si YouTube ya no reconoce las cookies
            let dead = !forced && age > 120 && app.music.call_t("status", json!({}), 20).map(|v| v["cookies"] == true && v["auth"] == false && v["net"] != true).unwrap_or(false);
            if !(forced || dead || age > MAX_AGE) { return 120; }
            app.refresh_now.store(false, Relaxed);
            app.refreshing.store(true, Relaxed);
            let res = login::refresh_silent();
            app.refreshing.store(false, Relaxed);
            match res {
                Ok(_) => {
                    fail_until = 0;
                    let mut cfg = app.cfg.lock().unwrap();
                    if cfg.cookies != "session" { cfg.cookies = "session".into(); cfg.save(); }
                }
                Err(e) => { fail_until = now + 1800; eprintln!("sesión: no se pudo renovar sola: {e}"); }
            }
            120
        })();
        for _ in 0..wait {
            if app.refresh_now.load(Relaxed) { break; }
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    }
}

pub fn random_token() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut s = String::new();
    for i in 0..2u64 {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(i ^ util::now() ^ std::process::id() as u64);
        s.push_str(&format!("{:016x}", h.finish()));
    }
    s
}

/// Dónde se deja la actualización descargada: junto al programa (solo en Windows y si esa carpeta admite escritura).
fn winupd_dest() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let exe = std::env::current_exe().ok()?;
        let dir = exe.parent()?;
        let probe = dir.join(".onx-write-test");
        std::fs::write(&probe, b"x").ok()?;
        let _ = std::fs::remove_file(&probe);
        return Some(dir.join("ONX.exe.new"));
    }
    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
    {
        // Linux: se descarga a la carpeta de datos del usuario (siempre escribible); al aplicar se copia sobre el programa
        let d = util::app_dir().join("update");
        std::fs::create_dir_all(&d).ok()?;
        return Some(d.join("onx.new"));
    }
    #[allow(unreachable_code)]
    None
}

/// Cambia ONX.exe por el descargado (Windows permite renombrar un programa en marcha) y lo vuelve a abrir cuando este se cierre.
#[cfg(windows)]
fn winupd_apply(app: &Arc<App>) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let new = exe.with_file_name("ONX.exe.new");
    let ok = std::fs::metadata(&new).map(|m| m.len() > 2_000_000).unwrap_or(false);
    if !ok {
        return Err("No hay una actualización descargada.".into());
    }
    let path = exe.to_string_lossy().into_owned();
    if path.chars().any(|c| matches!(c, '"' | '&' | '%' | '^' | '|' | '<' | '>')) {
        return Err("La ruta de instalación tiene caracteres que impiden actualizar sola; instala la versión nueva manualmente.".into());
    }
    let old = exe.with_file_name("ONX.exe.old");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old).map_err(|e| format!("No se pudo preparar la actualización: {e}"))?;
    if let Err(e) = std::fs::rename(&new, &exe) {
        let _ = std::fs::rename(&old, &exe);
        return Err(format!("No se pudo aplicar la actualización: {e}"));
    }
    // Se cierra todo lo de esta sesión y, pasados unos segundos (para que el puerto quede libre), se abre la versión nueva
    crate::tray::remove();
    app.music.shutdown();
    let pids: Vec<u32> = app.jobs.lock().unwrap().list.iter().filter_map(|j| j.pid).collect();
    for pid in pids {
        util::kill_tree(pid);
    }
    let mut c = std::process::Command::new("cmd");
    c.creation_flags(0x0800_0000)
        .raw_arg(format!("/C ping -n 4 127.0.0.1 >nul & start \"\" \"{}\"", path));
    c.spawn().map_err(|e| format!("No se pudo reiniciar ONX: {e}"))?;
    Ok(())
}

/// Huella SHA-256 de la actualización que el motor verificó al descargarla (solo en memoria: el archivo de la carpeta del usuario no es de fiar).
static UPD_SHA: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// Linux: copia el `onx` descargado sobre el programa instalado (con pkexec si la carpeta es del sistema, como /opt/onx
/// del .deb) y lo vuelve a abrir cuando este se cierre.
#[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
fn winupd_apply(app: &Arc<App>) -> Result<(), String> {
    use std::process::Command;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let new = util::app_dir().join("update").join("onx.new");
    let ok = std::fs::metadata(&new).map(|m| m.len() > 2_000_000).unwrap_or(false);
    if !ok {
        return Err("No hay una actualización descargada.".into());
    }
    let sha = UPD_SHA.lock().unwrap().clone();
    if sha.len() != 64 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("Vuelve a descargar la actualización: no se pudo comprobar su huella.".into());
    }
    let dir = exe.parent().ok_or("Ruta de instalación no válida.")?;
    let probe = dir.join(".onx-write-test");
    let writable = std::fs::write(&probe, b"x").is_ok();
    let _ = std::fs::remove_file(&probe);
    // $1 = nuevo, $2 = programa instalado. Copia al lado y renombra (se puede sustituir un programa en marcha).
    // $3 = huella. Se comprueba sobre la copia ya hecha (no sobre el archivo del usuario), así nadie puede cambiarlo entre la comprobación y la instalación.
    let script = r#"cp -f "$1" "$2.new" && echo "$3  $2.new" | sha256sum -c - >/dev/null && chmod 755 "$2.new" && mv -f "$2.new" "$2" || { rm -f "$2.new"; exit 1; }"#;
    let st = if writable {
        Command::new("sh").args(["-c", script, "sh"]).arg(&new).arg(&exe).arg(&sha).status()
    } else {
        Command::new("pkexec").args(["sh", "-c", script, "sh"]).arg(&new).arg(&exe).arg(&sha).status()
    }
    .map_err(|e| format!("No se pudo aplicar la actualización: {e}"))?;
    if !st.success() {
        return Err(if writable { "No se pudo copiar la actualización.".into() } else { "No se autorizó la actualización (hace falta la contraseña de administrador).".into() });
    }
    let _ = std::fs::remove_file(&new);
    app.music.shutdown();
    let pids: Vec<u32> = app.jobs.lock().unwrap().list.iter().filter_map(|j| j.pid).collect();
    for pid in pids {
        util::kill_tree(pid);
    }
    // Pasados unos segundos (el puerto local debe quedar libre) se abre la versión nueva
    let _ = Command::new("sh").args(["-c", r#"sleep 3; exec "$0""#]).arg(&exe)
        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("No se pudo reiniciar ONX: {e}"))?;
    Ok(())
}

#[cfg(not(any(windows, all(unix, not(target_os = "macos"), not(target_os = "android")))))]
fn winupd_apply(_app: &Arc<App>) -> Result<(), String> {
    Err("No disponible en este sistema.".into())
}

pub fn start() -> (Arc<App>, String) {
    // Puerto fijo: el origen (http://127.0.0.1:puerto) no cambia entre sesiones, así se conservan el historial, las
    // búsquedas y los ajustes guardados en la página (localStorage) y «Entrar con Google» sabe adónde volver.
    // Si el puerto está ocupado (otra instancia), se usa uno libre.
    if let Some(d) = util::exe_dir() { let _ = std::fs::remove_file(d.join("ONX.exe.old")); }
    let server = Server::http("127.0.0.1:47831").or_else(|_| Server::http("127.0.0.1:0")).expect("no se pudo abrir el servidor local");
    let port = server.server_addr().to_ip().map(|a| a.port()).unwrap_or(0);
    let app = Arc::new(App {
        token: random_token(),
        host: format!("127.0.0.1:{port}"),
        cfg: Mutex::new(Config::load()),
        tool: Mutex::new(None),
        jobs: Default::default(),
        login: Mutex::new(json!({"state": "idle"})),
        login_ctl: Mutex::new(Arc::new(login::Control::default())),
        tools: Mutex::new(json!({"ready": false})),
        updating: Mutex::new(json!({"state": "idle"})),
        music: Default::default(),
        refreshing: Default::default(),
        refresh_now: Default::default(),
    });
    #[cfg(not(target_os = "android"))]
    {
        let a = app.clone();
        std::thread::spawn(move || session_keeper(a));
    }
    // Detectar yt-dlp en segundo plano (puede tardar un poco con python -m)
    {
        let app = app.clone();
        std::thread::spawn(move || {
            detect_tools(&app);
            app.music.warm(); // precalienta el motor de música
        });
    }
    let url = format!("http://127.0.0.1:{port}/?t={}", app.token);
    let a = app.clone();
    std::thread::spawn(move || {
        for req in server.incoming_requests() {
            let a = a.clone();
            std::thread::spawn(move || handle(&a, req));
        }
    });
    (app, url)
}

/// Selectores de archivos del escritorio. En Android (todavía) no hay: la interfaz móvil oculta estos botones.
#[cfg(not(target_os = "android"))]
fn pick_folder_dialog(start: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().set_directory(start).pick_folder()
}
#[cfg(target_os = "android")]
fn pick_folder_dialog(_start: &str) -> Option<PathBuf> {
    None
}
#[cfg(not(target_os = "android"))]
fn pick_cookies_dialog() -> Option<PathBuf> {
    rfd::FileDialog::new().add_filter("cookies.txt", &["txt"]).pick_file()
}
#[cfg(target_os = "android")]
fn pick_cookies_dialog() -> Option<PathBuf> {
    None
}
fn header(k: &str, v: &str) -> Header {
    Header::from_bytes(k.as_bytes(), v.as_bytes()).unwrap()
}

fn send_json(req: Request, code: u16, v: Value) {
    let r = Response::from_string(v.to_string())
        .with_status_code(code)
        .with_header(header("Content-Type", "application/json; charset=utf-8"))
        .with_header(header("Cache-Control", "no-store"));
    let _ = req.respond(r);
}

fn query(url: &str) -> std::collections::HashMap<String, String> {
    url.split_once('?')
        .map(|(_, q)| form_urlencoded::parse(q.as_bytes()).into_owned().collect())
        .unwrap_or_default()
}

fn hdr(req: &Request, name: &str) -> Option<String> {
    req.headers().iter().find(|h| h.field.to_string().eq_ignore_ascii_case(name)).map(|h| h.value.as_str().to_string())
}

/// Regreso de «Entrar con Google» en Windows: la página recibe los datos en el # de la dirección y los deja aquí hasta que la app los recoja.
static AUTH_FRAG: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
/// Cuándo se abrió el inicio de sesión de Google desde la app. Sin un inicio pendiente (3 minutos) no se acepta ningún dato en /auth-got:
/// así una página cualquiera no puede dejar aquí una sesión ajena.
static AUTH_PENDING: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

const AUTH_CB: &str = "<!doctype html><meta charset=utf-8><title>ONX</title><body style=\"font-family:system-ui;background:#0c0b11;color:#fff;display:grid;place-items:center;height:100vh;margin:0\"><div id=m>Un momento…</div><script>var h=location.hash.slice(1);if(h){location.replace('/auth-got?f='+encodeURIComponent(h))}else{document.getElementById('m').textContent='No se pudo entrar. Cierra esta pestaña e inténtalo otra vez desde ONX.'}</script>";

fn handle(app: &Arc<App>, mut req: Request) {
    // Protección: solo aceptamos el Host exacto (evita DNS rebinding) y exigimos token.
    if hdr(&req, "Host").as_deref() != Some(app.host.as_str()) {
        return send_json(req, 403, json!({"error": "host"}));
    }
    let url = req.url().to_string();
    let path = url.split('?').next().unwrap_or("/").to_string();
    let q = query(&url);
    // Páginas públicas del regreso de Google (sin token: las abre el navegador del usuario)
    if *req.method() == Method::Get && path == "/auth-cb" {
        let _ = req.respond(Response::from_string(AUTH_CB).with_header(header("Content-Type", "text/html; charset=utf-8")).with_header(header("Cache-Control", "no-store")));
        return;
    }
    if *req.method() == Method::Get && path == "/auth-got" {
        // Esta dirección la abre /auth-cb (misma página): un navegador moderno lo marca same-origin. Una visita desde otro sitio se descarta.
        let site_ok = matches!(hdr(&req, "Sec-Fetch-Site").as_deref(), None | Some("same-origin") | Some("none"));
        let pending = AUTH_PENDING.lock().unwrap().map(|t| t.elapsed().as_secs() < 180).unwrap_or(false);
        if let (true, true, Some(f)) = (site_ok, pending, q.get("f")) {
            if f.len() < 8192 && f.contains("access_token=") {
                *AUTH_FRAG.lock().unwrap() = f.clone();
                *AUTH_PENDING.lock().unwrap() = None;
            }
        }
        let _ = req.respond(Response::from_string("<!doctype html><meta charset=utf-8><title>ONX</title><body style=\"font-family:system-ui;background:#0c0b11;color:#fff;display:grid;place-items:center;height:100vh;margin:0;text-align:center\"><div><h2>Listo</h2><p>Ya puedes cerrar esta pestaña y volver a ONX.</p></div>").with_header(header("Content-Type", "text/html; charset=utf-8")).with_header(header("Cache-Control", "no-store")));
        return;
    }
    let token_ok = hdr(&req, "X-Token").as_deref() == Some(app.token.as_str())
        || q.get("t").map(|t| t == &app.token).unwrap_or(false);
    if !token_ok {
        return send_json(req, 403, json!({"error": "token"}));
    }

    let mut body = String::new();
    if *req.method() == Method::Post {
        let _ = req.as_reader().take(8 << 20).read_to_string(&mut body);
    }
    let b: Value = serde_json::from_str(&body).unwrap_or(Value::Null);

    match (req.method().clone(), path.as_str()) {
        (Method::Get, "/") => {
            let cfg = app.cfg.lock().unwrap().clone();
            let theme = json!({"theme": cfg.theme, "custom": cfg.custom_theme, "anim": cfg.anim}).to_string();
            let html = INDEX.replace("__TOKEN__", &app.token).replace("__MODE__", "advanced").replace("__THEMECFG__", &theme);
            let _ = req.respond(Response::from_string(html).with_header(header("Content-Type", "text/html; charset=utf-8")).with_header(header("Cache-Control", "no-store")));
        }
        (Method::Get, "/hls.js") => {
            let _ = req.respond(Response::from_string(HLSJS).with_header(header("Content-Type", "text/javascript; charset=utf-8")).with_header(header("Cache-Control", "max-age=86400")));
        }
        (Method::Get, "/mini") => {
            let cfg = app.cfg.lock().unwrap().clone();
            let theme = json!({"theme": cfg.theme, "custom": cfg.custom_theme, "anim": cfg.anim}).to_string();
            let html = MINI.replace("__TOKEN__", &app.token).replace("__THEMECFG__", &theme);
            let _ = req.respond(Response::from_string(html).with_header(header("Content-Type", "text/html; charset=utf-8")));
        }
        (Method::Get, "/api/collections") => {
            let v: Value = std::fs::read_to_string(util::app_dir().join("collections.json"))
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or_else(|| json!({"playlists": [], "likes": {"items": [], "cats": ["Para entrenar", "Chill", "Para estudiar"]}}));
            send_json(req, 200, v);
        }
        (Method::Post, "/api/collections") => {
            // Playlists propias y Me gusta con categorías (lo maneja la interfaz; aquí solo se guarda)
            if b.is_object() && b["playlists"].is_array() && b["likes"].is_object() {
                let tmp = util::app_dir().join("collections.tmp");
                let ok = std::fs::write(&tmp, b.to_string()).and_then(|_| std::fs::rename(&tmp, util::app_dir().join("collections.json"))).is_ok();
                send_json(req, 200, json!({"ok": ok}));
            } else {
                send_json(req, 400, json!({"error": "formato inválido"}));
            }
        }
        (Method::Get, "/api/music/cache") => {
            let size: u64 = std::fs::read_dir(music::cache_dir()).map(|rd| rd.flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum()).unwrap_or(0);
            send_json(req, 200, json!({"size": size}));
        }
        (Method::Get, "/api/music/cached") => {
            // Canciones guardadas (para el modo sin conexión): nombres sin la marca de calidad
            let mut ids: Vec<String> = Vec::new();
            if let Ok(rd) = std::fs::read_dir(music::cache_dir()) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.extension().map(|x| matches!(x.to_string_lossy().as_ref(), "part" | "ytdl" | "tmp")).unwrap_or(true) { continue; }
                    let st = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                    let id = st.strip_suffix("-lo").or_else(|| st.strip_suffix("-hi")).unwrap_or(&st).to_string();
                    if id.len() == 11 { ids.push(id); }
                }
            }
            send_json(req, 200, json!({"ids": ids}));
        }
        (Method::Post, "/api/music/cache_clear") => {
            if let Ok(rd) = std::fs::read_dir(music::cache_dir()) {
                for e in rd.flatten() {
                    let _ = std::fs::remove_file(e.path());
                }
            }
            send_json(req, 200, json!({}));
        }
        (Method::Get, "/api/state") => {
            let jobs = app.jobs.lock().unwrap().list.clone();
            let cfg = app.cfg.lock().unwrap().clone();
            send_json(req, 200, json!({
                "jobs": jobs, "config": cfg,
                "session": util::cookies_path().is_file(),
                "session_ts": std::fs::metadata(util::cookies_path()).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0),
                "refreshing": app.refreshing.load(std::sync::atomic::Ordering::Relaxed),
                "login": app.login.lock().unwrap().clone(),
                "tools": app.tools.lock().unwrap().clone(),
                "updating": app.updating.lock().unwrap().clone(),
            }));
        }
        (Method::Post, "/api/analyze") => {
            let Some(tool) = app.tool.lock().unwrap().clone() else {
                return send_json(req, 400, json!({"error": no_ytdlp()}));
            };
            let cfg = app.cfg.lock().unwrap().clone();
            #[cfg(target_os = "android")]
            let res = app.music.call_t("ainfo", json!({"url": b["url"].as_str().unwrap_or("").trim()}), 120);
            #[cfg(not(target_os = "android"))]
            let res = ytdlp::analyze(&tool, &cfg, b["url"].as_str().unwrap_or("").trim());
            match res {
                Ok(v) => send_json(req, 200, v),
                Err(e) => send_json(req, 400, json!({"error": e})),
            }
        }
        (Method::Post, "/api/download") => {
            let Some(tool) = app.tool.lock().unwrap().clone() else {
                return send_json(req, 400, json!({"error": no_ytdlp()}));
            };
            #[allow(unused_variables)]
            let cfg = app.cfg.lock().unwrap().clone();
            let url = b["url"].as_str().unwrap_or("").trim().to_string();
            if url.is_empty() {
                return send_json(req, 400, json!({"error": "Falta el link."}));
            }
            #[cfg(target_os = "android")]
            let id = {
                let (quality, playlist, meta) = (b["quality"].as_str().unwrap_or("best").to_string(), b["playlist"].as_bool().unwrap_or(false), b["meta"].clone());
                let id = ytdlp::new_job(&app.jobs, &url, &quality, &meta);
                let a = app.clone();
                std::thread::spawn(move || android_job(a, id, url, quality, playlist));
                id
            };
            #[cfg(not(target_os = "android"))]
            let id = ytdlp::start(
                &app.jobs, tool, cfg, url,
                b["quality"].as_str().unwrap_or("best").to_string(),
                b["playlist"].as_bool().unwrap_or(false),
                b["meta"].clone(),
            );
            send_json(req, 200, json!({"id": id}));
        }
        (Method::Post, "/api/cancel") => {
            #[cfg(target_os = "android")]
            { let _ = app.music.call_t("dl_cancel", json!({"id": b["id"].as_u64().unwrap_or(0)}), 10); }
            ytdlp::cancel(&app.jobs, b["id"].as_u64().unwrap_or(0));
            send_json(req, 200, json!({}));
        }
        (Method::Post, "/api/clear") => {
            app.jobs.lock().unwrap().list.retain(|j| matches!(j.status.as_str(), "queued" | "downloading" | "processing"));
            send_json(req, 200, json!({}));
        }
        (Method::Post, "/api/config") => {
            let mut cfg = app.cfg.lock().unwrap();
            // La carpeta de descargas solo cambia con el selector nativo (/api/pick_folder): así una página no puede ampliar lo que se lee, borra o abre.
            if let Some(c) = b["cookies"].as_str() { cfg.cookies = c.to_string(); }
            if let Some(m) = b["mode"].as_str() {
                if ["simple", "advanced"].contains(&m) { cfg.mode = m.to_string(); }
            }
            if let Some(t) = b["tray"].as_str() {
                if ["playing", "always", "never"].contains(&t) { cfg.tray = t.to_string(); }
            }
            if let Some(t) = b["theme"].as_str() {
                if !t.is_empty() && t.len() <= 16 && t.chars().all(|c| c.is_ascii_lowercase()) { cfg.theme = t.to_string(); }
            }
            if let Some(c) = b["custom"].as_object() {
                let hex = |v: &Value| v.as_str().map(|s| s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())).unwrap_or(false);
                if ["acc1", "acc2", "bA", "bB", "bC"].iter().all(|k| c.get(*k).map(hex).unwrap_or(false)) {
                    cfg.custom_theme = json!(c);
                }
            }
            if let Some(a) = b["anim"].as_str() {
                if ["intense", "normal", "soft", "off"].contains(&a) { cfg.anim = a.to_string(); }
            }
            if let Some(o) = b["onboarded"].as_bool() { cfg.onboarded = o; }
            if let Some(c) = b["container"].as_str() {
                if ["mp4", "webm", "mkv"].contains(&c) { cfg.container = c.to_string(); }
            }
            cfg.save();
            send_json(req, 200, json!(cfg.clone()));
        }
        (Method::Post, "/api/pick_folder") => {
            let start = app.cfg.lock().unwrap().folder.clone();
            let picked = pick_folder_dialog(&start);
            if let Some(p) = &picked {
                let mut cfg = app.cfg.lock().unwrap();
                cfg.folder = p.to_string_lossy().into_owned();
                cfg.save();
            }
            send_json(req, 200, json!({"folder": picked.map(|p| p.to_string_lossy().into_owned())}));
        }
        (Method::Post, "/api/pick_cookies") => {
            let picked = pick_cookies_dialog();
            if let Some(p) = &picked {
                let mut cfg = app.cfg.lock().unwrap();
                cfg.cookies = format!("file:{}", p.display());
                cfg.save();
            }
            send_json(req, 200, json!({"ok": picked.is_some()}));
        }
        (Method::Post, "/api/login") => {
            {
                let mut l = app.login.lock().unwrap();
                if l["state"] == "running" {
                    return send_json(req, 200, json!({}));
                }
                *l = json!({"state": "running", "step": "opening", "msg": "Preparando el navegador…"});
            }
            let ctl = Arc::new(login::Control::default());
            *app.login_ctl.lock().unwrap() = ctl.clone();
            let a = app.clone();
            std::thread::spawn(move || {
                let a2 = a.clone();
                let res = login::run(&ctl, move |step, m| {
                    *a2.login.lock().unwrap() = json!({"state": "running", "step": step, "msg": m});
                });
                *a.login.lock().unwrap() = match res {
                    Ok(n) => {
                        let mut cfg = a.cfg.lock().unwrap();
                        cfg.cookies = "session".into();
                        cfg.save();
                        json!({"state": "ok", "msg": format!("Sesión guardada ({n} cookies). Navegador cerrado.")})
                    }
                    Err(e) if e == "Cancelado." => json!({"state": "idle"}),
                    Err(e) => json!({"state": "error", "msg": e}),
                };
            });
            send_json(req, 200, json!({}));
        }
        (Method::Post, "/api/session/refresh") => {
            // La interfaz pide renovar la sesión ya (YouTube la rechazó)
            app.refresh_now.store(true, std::sync::atomic::Ordering::Relaxed);
            send_json(req, 200, json!({}));
        }
        (Method::Post, "/api/login_done") => {
            // Android: la ventana de inicio de sesión ya guardó cookies.txt
            let ok = b["ok"].as_bool().unwrap_or(false) && util::cookies_path().is_file();
            *app.login.lock().unwrap() = if ok {
                let mut cfg = app.cfg.lock().unwrap();
                cfg.cookies = "session".into();
                cfg.save();
                json!({"state": "ok", "msg": format!("Sesión guardada ({} cookies).", b["n"].as_u64().unwrap_or(0))})
            } else {
                json!({"state": "idle"})
            };
            send_json(req, 200, json!({}));
        }
        (Method::Post, "/api/login_ack") => {
            let mut l = app.login.lock().unwrap();
            if l["state"] != "running" {
                *l = json!({"state": "idle"});
            }
            send_json(req, 200, json!({}));
        }
        (Method::Post, "/api/login_capture") => {
            app.login_ctl.lock().unwrap().capture_now.store(true, std::sync::atomic::Ordering::Relaxed);
            send_json(req, 200, json!({}));
        }
        (Method::Post, "/api/login_cancel") => {
            app.login_ctl.lock().unwrap().cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            send_json(req, 200, json!({}));
        }
        (Method::Post, "/api/update_ytdlp") => {
            let Some(tool) = app.tool.lock().unwrap().clone() else {
                return send_json(req, 400, json!({"error": no_ytdlp()}));
            };
            let busy = app.jobs.lock().unwrap().list.iter().any(|j| j.pid.is_some());
            if busy {
                return send_json(req, 400, json!({"error": "Espera a que terminen las descargas en curso."}));
            }
            {
                let mut u = app.updating.lock().unwrap();
                if u["state"] == "running" { return send_json(req, 200, json!({})); }
                *u = json!({"state": "running"});
            }
            let a = app.clone();
            std::thread::spawn(move || {
                let res = util::update_ytdlp(&tool);
                detect_tools(&a); // relee la versión
                *a.updating.lock().unwrap() = match res {
                    Ok(m) => json!({"state": "ok", "msg": m}),
                    Err(e) => json!({"state": "error", "msg": e}),
                };
            });
            send_json(req, 200, json!({}));
        }
        (Method::Post, "/api/music") => {
            let cmd = b["cmd"].as_str().unwrap_or("").to_string();
            let secs = if cmd == "vfetch" { 900 } else if cmd == "vinfo" || cmd == "vchannel" || cmd == "vplaylist" || cmd == "trackinfos" { 90 } else if cmd == "check" { 150 } else { 0 };
            let r = if secs > 0 { app.music.call_t(&cmd, b["args"].clone(), secs) } else { app.music.call(&cmd, b["args"].clone()) };
            match r {
                Ok(v) => send_json(req, 200, v),
                Err(e) => send_json(req, 400, json!({"error": e})),
            }
        }
        (Method::Post, "/api/music/quick") => match app.music.quick(b["id"].as_str().unwrap_or(""), b["q"].as_str().unwrap_or("normal"), b["only"].as_bool().unwrap_or(false), &b) {
            Ok(v) => send_json(req, 200, v),
            Err(e) => send_json(req, 400, json!({"error": e})),
        },
        (Method::Post, "/api/music/prepare") => {
            let Some(tool) = app.tool.lock().unwrap().clone() else {
                return send_json(req, 400, json!({"error": no_ytdlp()}));
            };
            let cfg = app.cfg.lock().unwrap().clone();
            match app.music.prepare(&tool, &cfg, b["id"].as_str().unwrap_or(""), b["q"].as_str().unwrap_or("normal")) {
                Ok(p) => send_json(req, 200, json!({"path": p})),
                Err(e) => send_json(req, 400, json!({"error": e})),
            }
        }
        (Method::Post, "/api/logout") => {
            let _ = std::fs::remove_file(util::cookies_path());
            let _ = std::fs::remove_file(util::cookies_path().with_file_name("ytaccount.json"));
            app.cfg.lock().unwrap().cookies = "none".into();
            app.cfg.lock().unwrap().save();
            *app.login.lock().unwrap() = json!({"state": "idle"});
            send_json(req, 200, json!({}));
        }
        (Method::Get, "/api/library") => {
            let folder = app.cfg.lock().unwrap().folder.clone();
            send_json(req, 200, library(Path::new(&folder)));
        }
        (Method::Post, "/api/reveal") | (Method::Post, "/api/open") => {
            let folder = app.cfg.lock().unwrap().folder.clone();
            let p = b["path"].as_str().map(PathBuf::from).unwrap_or_else(|| PathBuf::from(&folder));
            if p.as_os_str().is_empty() || !allowed(&p, &folder) {
                let _ = std::fs::create_dir_all(&folder);
                util::reveal(Path::new(&folder), false);
            } else {
                let media = p.extension().and_then(|x| x.to_str()).map(|x| MEDIA_EXT.contains(&x.to_lowercase().as_str())).unwrap_or(false);
                // Un archivo que no es de audio o video solo se muestra en su carpeta: nunca se ejecuta desde aquí.
                util::reveal(&p, p.is_file() && (path == "/api/reveal" || !media));
            }
            send_json(req, 200, json!({}));
        }
        (Method::Post, "/api/save_png") => {
            // Imagen de un marcador: se guarda en la carpeta de descargas (subcarpeta «Marcadores») y se muestra en el explorador
            let folder = app.cfg.lock().unwrap().folder.clone();
            let dir = Path::new(&folder).join("Marcadores");
            let args = json!({"name": b["name"], "b64": b["b64"], "dir": dir.to_string_lossy()});
            match app.music.call_t("savepng", args, 30) {
                Ok(v) => {
                    if let Some(p) = v["path"].as_str() { util::reveal(Path::new(p), true); }
                    send_json(req, 200, json!({"path": v["path"]}))
                }
                Err(e) => send_json(req, 400, json!({"error": e})),
            }
        }
        (Method::Post, "/api/open_log") => {
            let f = util::app_dir().join("engine.log");
            if !f.exists() {
                let _ = std::fs::write(&f, "");
            }
            util::reveal(&f, true);
            send_json(req, 200, json!({"ok": true}));
        }
        (Method::Post, "/api/auth_poll") => {
            let f = std::mem::take(&mut *AUTH_FRAG.lock().unwrap());
            send_json(req, 200, json!({"frag": f}));
        }
        (Method::Post, "/api/open_auth") => {
            // Solo el inicio de sesión de Google de la cuenta ONX (Supabase) y con regreso a esta misma app
            let u = b["url"].as_str().unwrap_or("");
            let ok = u.starts_with("https://ahmcphmioflpseixrrap.supabase.co/auth/v1/authorize?provider=google&redirect_to=") && u.len() < 400 && !u.contains(' ');
            if ok {
                *AUTH_PENDING.lock().unwrap() = Some(std::time::Instant::now());
                AUTH_FRAG.lock().unwrap().clear();
                util::open_web(u);
            }
            send_json(req, 200, json!({"ok": ok}));
        }
        (Method::Get, "/api/winupd/info") => {
            let ok = !cfg!(target_os = "android") && winupd_dest().is_some();
            let os = if cfg!(windows) { "windows" } else { "linux" };
            send_json(req, 200, json!({"supported": ok, "version": env!("CARGO_PKG_VERSION"), "os": os}));
        }
        (Method::Post, "/api/winupd/prepare") => {
            // La descarga y la verificación las hace el motor; aquí solo se decide dónde queda (junto al programa)
            let r = match winupd_dest() {
                Some(d) => app.music.call_t("winupd", json!({"url": b["url"], "sha_url": b["sha_url"], "dest": d.to_string_lossy()}), 900),
                None => Err("Esta instalación no se puede actualizar sola.".into()),
            };
            match r {
                Ok(v) => {
                    if let Some(s) = v["sha"].as_str() { *UPD_SHA.lock().unwrap() = s.to_string(); }
                    send_json(req, 200, json!({"ok": v["ok"]}));
                }
                Err(e) => send_json(req, 400, json!({"error": e})),
            }
        }
        (Method::Post, "/api/winupd/apply") => match winupd_apply(app) {
            Ok(()) => {
                send_json(req, 200, json!({"ok": true}));
                std::thread::sleep(std::time::Duration::from_millis(250));
                std::process::exit(0);
            }
            Err(e) => send_json(req, 400, json!({"error": e})),
        },
        (Method::Post, "/api/open_url") => {
            let u = b["url"].as_str().unwrap_or("");
            let ok = (u == "https://exportify.app/" || u == "https://github.com/BryanZzzz1/OID/releases/latest" || u.starts_with("https://www.youtube.com/watch?v=")) && u.len() <= 64 && u.chars().all(|c| c.is_ascii_alphanumeric() || ":/.?=_-".contains(c));
            if ok {
                util::open_web(u);
            }
            send_json(req, 200, json!({"ok": ok}));
        }
        (Method::Post, "/api/delete") => {
            let folder = app.cfg.lock().unwrap().folder.clone();
            let p = PathBuf::from(b["path"].as_str().unwrap_or(""));
            let ok = allowed(&p, &folder) && p.is_file() && std::fs::remove_file(&p).is_ok();
            send_json(req, 200, json!({"ok": ok}));
        }
        (Method::Get, "/media") => {
            let folder = app.cfg.lock().unwrap().folder.clone();
            let p = PathBuf::from(q.get("p").cloned().unwrap_or_default());
            if !allowed(&p, &folder) || !p.is_file() {
                return send_json(req, 404, json!({"error": "no encontrado"}));
            }
            serve_file(req, &p);
        }
        _ => send_json(req, 404, json!({"error": "ruta"})),
    }
}

fn no_ytdlp() -> String {
    "No encontré yt-dlp. Reinstala la app (el instalador lo incluye) o instálalo con:  pip install -U yt-dlp".into()
}

/// Solo se permite tocar archivos dentro de la carpeta de descargas o los registrados en la biblioteca.
/// Android: lanza la descarga en el motor Python y refleja su progreso en la lista de descargas.
#[cfg(target_os = "android")]
/// Cola de descargas de Android: una a la vez, en el orden en que se pidieron.
#[cfg(target_os = "android")]
static DL_QUEUE: (std::sync::Mutex<(u64, u64)>, std::sync::Condvar) = (std::sync::Mutex::new((0, 0)), std::sync::Condvar::new());

#[cfg(target_os = "android")]
fn android_job(app: Arc<App>, id: u64, url: String, quality: String, playlist: bool) {
    let ticket = { let mut g = DL_QUEUE.0.lock().unwrap(); let t = g.0; g.0 += 1; t };
    {
        let mut g = DL_QUEUE.0.lock().unwrap();
        while g.1 != ticket { g = DL_QUEUE.1.wait(g).unwrap(); }
    }
    let cancelled = app.jobs.lock().unwrap().list.iter().any(|j| j.id == id && j.status == "cancelled");
    if !cancelled { android_job_run(app, id, url, quality, playlist); }
    let mut g = DL_QUEUE.0.lock().unwrap();
    g.1 += 1;
    DL_QUEUE.1.notify_all();
}

fn android_job_run(app: Arc<App>, id: u64, url: String, quality: String, playlist: bool) {
    let set = |f: &dyn Fn(&mut ytdlp::Job)| { if let Some(j) = app.jobs.lock().unwrap().list.iter_mut().find(|j| j.id == id) { f(j) } };
    if let Err(e) = app.music.call_t("dl_start", json!({"id": id, "url": url, "quality": quality, "playlist": playlist}), 30) {
        set(&|j| { j.status = "error".into(); j.error = Some(e.clone()); });
        return;
    }
    loop {
        std::thread::sleep(std::time::Duration::from_millis(700));
        let cancelled = app.jobs.lock().unwrap().list.iter().any(|j| j.id == id && j.status == "cancelled");
        if cancelled { return; }
        let Ok(v) = app.music.call_t("dl_status", json!({"id": id}), 20) else { continue };
        for f in v["new_files"].as_array().cloned().unwrap_or_default() {
            util::library_add(util::LibEntry {
                file: f["file"].as_str().unwrap_or("").to_string(),
                title: f["title"].as_str().unwrap_or("").to_string(),
                thumbnail: f["thumbnail"].as_str().unwrap_or("").to_string(),
                uploader: f["uploader"].as_str().unwrap_or("").to_string(),
                duration: f["duration"].as_f64().unwrap_or(0.0),
                added: util::now(),
                playlist: String::new(),
            });
        }
        let status = v["status"].as_str().unwrap_or("downloading").to_string();
        set(&|j| {
            j.status = status.clone();
            if let Some(x) = v["phase"].as_str() { j.phase = x.into(); }
            j.progress = v["progress"].as_f64().unwrap_or(0.0);
            j.speed = v["speed"].as_str().unwrap_or("").into();
            j.eta = v["eta"].as_str().unwrap_or("").into();
            if let Some(t) = v["title"].as_str().filter(|t| !t.is_empty()) { j.title = t.into(); }
            if let Some(t) = v["thumbnail"].as_str().filter(|t| !t.is_empty()) { j.thumbnail = t.into(); }
            j.items_done = v["items_done"].as_u64().unwrap_or(0) as u32;
            if let Some(f) = v["file"].as_str() { j.file = Some(f.into()); }
            if status == "error" { j.error = Some(v["error"].as_str().unwrap_or("Error desconocido").into()); }
        });
        if matches!(status.as_str(), "done" | "error" | "cancelled") { return; }
    }
}

fn allowed(p: &Path, folder: &str) -> bool {
    let Ok(cp) = p.canonicalize() else { return false };
    if let Ok(cd) = music::cache_dir().canonicalize() {
        if cp.starts_with(&cd) {
            return true;
        }
    }
    if let Ok(cf) = Path::new(folder).canonicalize() {
        if cp.starts_with(&cf) {
            return true;
        }
    }
    util::library_load().iter().any(|e| Path::new(&e.file).canonicalize().map(|x| x == cp).unwrap_or(false))
}

const MEDIA_EXT: &[&str] = &["mp4", "webm", "mkv", "mov", "m4v", "mp3", "m4a", "opus", "ogg", "wav", "flac"];

fn mime(p: &Path) -> &'static str {
    match p.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()).as_deref() {
        Some("mp4") | Some("m4v") | Some("mov") => "video/mp4",
        // Chromium/WebView2 abre muchos .mkv (VP9/AV1/Opus) si se presentan como webm
        Some("webm") | Some("mkv") => "video/webm",
        Some("mp3") => "audio/mpeg",
        Some("m4a") => "audio/mp4",
        Some("opus") | Some("ogg") => "audio/ogg",
        Some("wav") => "audio/wav",
        Some("flac") => "audio/flac",
        _ => "application/octet-stream",
    }
}

fn library(folder: &Path) -> Value {
    let meta = util::library_load();
    let mut files: Vec<PathBuf> = vec![];
    fn walk(d: &Path, depth: u8, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() && depth > 0 {
                walk(&p, depth - 1, out);
            } else if p.extension().and_then(|x| x.to_str()).map(|x| MEDIA_EXT.contains(&x.to_lowercase().as_str())).unwrap_or(false) {
                out.push(p);
            }
        }
    }
    walk(folder, 2, &mut files);
    for e in &meta {
        let p = PathBuf::from(&e.file);
        if p.is_file() && !files.contains(&p) {
            files.push(p);
        }
    }
    let mut items: Vec<Value> = files
        .into_iter()
        .filter(|p| std::fs::metadata(p).map(|m| m.len() > 0).unwrap_or(false)) // archivos vacíos (descargas cortadas) no cuentan
        .map(|p| {
            let md = std::fs::metadata(&p).ok();
            let size = md.as_ref().map(|m| m.len()).unwrap_or(0);
            let mtime = md.and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
            let ps = p.to_string_lossy().into_owned();
            let m = meta.iter().find(|e| e.file == ps);
            let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
            let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            // Playlist: la registrada al descargar o, si no hay, la subcarpeta donde está el archivo.
            let playlist = m.map(|m| m.playlist.clone()).filter(|x| !x.is_empty()).unwrap_or_else(|| {
                match (p.parent().and_then(|d| d.canonicalize().ok()), folder.canonicalize().ok()) {
                    (Some(pd), Some(fd)) if pd != fd && pd.starts_with(&fd) => {
                        pd.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
                    }
                    _ => String::new(),
                }
            });
            let is_audio = ["mp3", "m4a", "opus", "ogg", "wav", "flac"].contains(&ext.as_str());
            json!({
                "path": ps, "size": size, "mtime": mtime, "ext": ext,
                "audio": is_audio,
                "title": m.map(|m| m.title.clone()).filter(|t| !t.is_empty()).unwrap_or(name),
                "thumbnail": m.map(|m| m.thumbnail.clone()).unwrap_or_default(),
                "uploader": m.map(|m| m.uploader.clone()).unwrap_or_default(),
                "duration": m.map(|m| m.duration).unwrap_or(0.0),
                "playlist": playlist,
            })
        })
        .collect();
    items.sort_by(|a, b| b["mtime"].as_u64().cmp(&a["mtime"].as_u64()));
    json!(items)
}

/// Sirve un archivo con soporte de `Range` (necesario para adelantar en el reproductor).
fn serve_file(req: Request, p: &Path) {
    let Ok(mut f) = File::open(p) else { return send_json(req, 500, json!({})) };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let range = hdr(&req, "Range").and_then(|r| {
        let r = r.strip_prefix("bytes=")?;
        let (a, b) = r.split_once('-')?;
        let (start, end) = if a.is_empty() {
            let n: u64 = b.parse().ok()?;
            (len.saturating_sub(n), len.saturating_sub(1))
        } else {
            let s: u64 = a.parse().ok()?;
            let e: u64 = if b.is_empty() { len.saturating_sub(1) } else { b.parse::<u64>().ok()?.min(len.saturating_sub(1)) };
            (s, e)
        };
        (start <= end && start < len).then_some((start, end))
    });
    let ct = header("Content-Type", mime(p));
    let ar = header("Accept-Ranges", "bytes");
    match range {
        Some((s, e)) => {
            let n = e - s + 1;
            if f.seek(SeekFrom::Start(s)).is_err() {
                return send_json(req, 500, json!({}));
            }
            let r = Response::new(
                StatusCode(206),
                vec![ct, ar, header("Content-Range", &format!("bytes {s}-{e}/{len}"))],
                f.take(n), Some(n as usize), None,
            );
            let _ = req.respond(r);
        }
        None => {
            let r = Response::new(StatusCode(200), vec![ct, ar], f, Some(len as usize), None);
            let _ = req.respond(r);
        }
    }
}
