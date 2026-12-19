//! Inicio de sesión guiado:
//! 1) cierra cualquier navegador viejo que use el perfil de ONX,
//! 2) abre Chrome/Edge/Brave (o Firefox en Linux, sin DevTools: lee cookies.sqlite del perfil) con un perfil aparte y DevTools activado (puerto elegido por el navegador),
//! 3) el usuario inicia sesión; ONX detecta la sesión (o el usuario pulsa «Ya inicié sesión»),
//! 4) guarda las cookies y cierra el navegador.

use crate::util;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const LOGIN_URL: &str = "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fwww.youtube.com%2F";

/// Señales que manda la interfaz mientras el login está en curso.
#[derive(Default)]
pub struct Control {
    pub capture_now: AtomicBool,
    pub cancel: AtomicBool,
}

pub fn find_browser() -> Option<(String, PathBuf)> {
    let mut c: Vec<(&str, PathBuf)> = vec![];
    #[cfg(windows)]
    {
        for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Some(b) = std::env::var_os(var) {
                let b = PathBuf::from(b);
                c.push(("Chrome", b.join(r"Google\Chrome\Application\chrome.exe")));
                c.push(("Edge", b.join(r"Microsoft\Edge\Application\msedge.exe")));
                c.push(("Brave", b.join(r"BraveSoftware\Brave-Browser\Application\brave.exe")));
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        c.push(("Chrome", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome".into()));
        c.push(("Edge", "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge".into()));
        c.push(("Brave", "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser".into()));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        for n in ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser", "microsoft-edge", "brave-browser"] {
            for d in ["/usr/bin", "/usr/local/bin", "/snap/bin"] {
                c.push((n, Path::new(d).join(n)));
            }
        }
        for d in ["/usr/bin", "/usr/local/bin", "/snap/bin", "/usr/lib/firefox", "/usr/lib64/firefox", "/opt/firefox"] {
            c.push(("firefox", Path::new(d).join("firefox")));
        }
        // ONX_BROWSER=firefox (o chromium, brave...) fuerza cuál usar si hay varios instalados
        if let Ok(want) = std::env::var("ONX_BROWSER") {
            let want = want.to_lowercase();
            c.sort_by_key(|(n, _)| !n.contains(want.as_str()));
        }
    }
    c.into_iter().find(|(_, p)| p.is_file()).map(|(n, p)| (n.to_string(), p))
}

pub fn is_firefox(name: &str) -> bool {
    name == "firefox"
}

/// Carpeta del perfil según el navegador. Firefox de Ubuntu es un snap y no puede leer carpetas ocultas
/// del home (~/.onx), así que su perfil va en ~/snap/firefox/common.
fn profile_for(name: &str) -> PathBuf {
    if !is_firefox(name) {
        return util::profile_dir();
    }
    #[cfg(unix)]
    {
        if Path::new("/snap/firefox").exists() {
            if let Some(h) = std::env::var_os("HOME") {
                return PathBuf::from(h).join("snap/firefox/common/onx_profile");
            }
        }
    }
    util::app_dir().join("firefox_profile")
}

fn profile_running(profile: &Path) -> bool {
    #[cfg(unix)]
    {
        return std::process::Command::new("pgrep")
            .args(["-f", &format!("--profile {}", profile.display())])
            .output()
            .map(|o| !o.stdout.is_empty())
            .unwrap_or(false);
    }
    #[allow(unreachable_code)]
    {
        let _ = profile;
        false
    }
}

/// Cierra Firefox "con amabilidad" (guarda las cookies) y, si no responde, a la fuerza.
fn stop_firefox(profile: &Path) {
    #[cfg(unix)]
    {
        let pat = format!("--profile {}", profile.display());
        let _ = std::process::Command::new("pkill").args(["-TERM", "-f", &pat]).output();
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(10) && profile_running(profile) {
            std::thread::sleep(Duration::from_millis(250));
        }
        let _ = std::process::Command::new("pkill").args(["-KILL", "-f", &pat]).output();
        std::thread::sleep(Duration::from_millis(300));
    }
    for f in ["lock", ".parentlock"] {
        let _ = std::fs::remove_file(profile.join(f));
    }
}

/// Preferencias para que Firefox no muestre bienvenida ni avisos en el perfil de ONX.
fn firefox_prefs(profile: &Path) {
    let _ = std::fs::create_dir_all(profile);
    let prefs = r#"user_pref("browser.shell.checkDefaultBrowser", false);
user_pref("browser.aboutwelcome.enabled", false);
user_pref("browser.startup.homepage_override.mstone", "ignore");
user_pref("datareporting.policy.dataSubmissionPolicyBypassNotification", true);
user_pref("toolkit.telemetry.reportingpolicy.firstRun", false);
user_pref("browser.tabs.warnOnClose", false);
user_pref("network.cookie.lifetimePolicy", 0);
user_pref("privacy.clearOnShutdown.cookies", false);
user_pref("privacy.sanitize.sanitizeOnShutdown", false);
"#;
    let _ = std::fs::write(profile.join("user.js"), prefs);
}

/// Lee las cookies de YouTube/Google de cookies.sqlite del perfil (Firefox las guarda sin cifrar).
/// Se copia la base (y su -wal) antes de abrirla, porque Firefox puede estar usándola.
fn read_firefox_cookies(profile: &Path) -> Result<Vec<Value>, String> {
    const SCRIPT: &str = r#"
import sqlite3, shutil, sys, os, json, tempfile
prof = sys.argv[1]
src = os.path.join(prof, "cookies.sqlite")
if not os.path.isfile(src):
    print("[]"); sys.exit(0)
d = tempfile.mkdtemp(prefix="onxck")
try:
    for suf in ("", "-wal", "-shm"):
        if os.path.exists(src + suf):
            shutil.copy2(src + suf, os.path.join(d, "cookies.sqlite" + suf))
    con = sqlite3.connect(os.path.join(d, "cookies.sqlite"))
    rows = con.execute("SELECT host,name,value,path,isSecure,expiry FROM moz_cookies WHERE host LIKE '%youtube.com' OR host LIKE '%google.com'").fetchall()
    con.close()
finally:
    shutil.rmtree(d, ignore_errors=True)
out = []
for h, n, v, p, sec, e in rows:
    e = int(e or 0)
    if e > 100000000000: e //= 1000
    out.append({"domain": h, "name": n, "value": v, "path": p, "secure": bool(sec), "expires": e})
print(json.dumps(out))
"#;
    let (py, _) = crate::music::python();
    let out = util::command(&py.to_string_lossy())
        .args(["-c", SCRIPT])
        .arg(profile)
        .output()
        .map_err(|e| format!("No pude ejecutar Python para leer las cookies de Firefox: {e}"))?;
    if !out.status.success() {
        return Err("No pude leer las cookies de Firefox.".into());
    }
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    Ok(v.as_array().cloned().unwrap_or_default())
}

/// Firefox: abre el perfil sin ventana por el inicio de sesión "pasivo" (renueva/crea las cookies de YouTube),
/// espera a que aparezcan, lo cierra bien y lee las cookies del disco.
fn capture_firefox(path: &Path, profile: &Path) -> Result<Vec<Value>, String> {
    firefox_prefs(profile);
    stop_firefox(profile);
    let passive = "https://accounts.google.com/ServiceLogin?service=youtube&passive=true&continue=https%3A%2F%2Fwww.youtube.com%2F";
    let mut child = util::command(&path.to_string_lossy())
        .args(["--headless", "--no-remote", "--new-instance", "--profile"])
        .arg(profile)
        .arg(passive)
        .spawn()
        .map_err(|e| format!("No pude abrir Firefox: {e}"))?;
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(1500));
        if let Ok(c) = read_firefox_cookies(profile) {
            if youtube_ready(&c) {
                std::thread::sleep(Duration::from_millis(2500)); // que terminen de crearse todas
                break;
            }
        }
    }
    stop_firefox(profile);
    let _ = child.kill();
    let _ = child.wait();
    read_firefox_cookies(profile)
}

fn capture(name: &str, path: &Path, profile: &Path) -> Result<Vec<Value>, String> {
    if is_firefox(name) {
        capture_firefox(path, profile)
    } else {
        capture_headless(path, profile)
    }
}

/// Cierra navegadores que estén usando el perfil de ONX (de intentos anteriores).
/// Si quedaba uno abierto, el nuevo se "fusionaba" con él y no había conexión de control.
fn kill_profile_browsers(profile: &Path) {
    let prof = profile.to_string_lossy().to_string();
    #[cfg(windows)]
    {
        let pat = prof.replace('\'', "''").replace('[', "`[").replace(']', "`]");
        let script = format!(
            "Get-CimInstance Win32_Process -Filter \"Name='chrome.exe' OR Name='msedge.exe' OR Name='brave.exe'\" | \
             Where-Object {{ $_.CommandLine -like '*{pat}*' }} | ForEach-Object {{ Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }}"
        );
        let _ = util::command("powershell")
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &script])
            .output();
    }
    #[cfg(unix)]
    {
        let _ = std::process::Command::new("pkill").arg("-f").arg(format!("user-data-dir={prof}")).output();
    }
    std::thread::sleep(Duration::from_millis(400));
    // Restos de bloqueo de una sesión que se cerró mal
    for f in ["SingletonLock", "SingletonSocket", "SingletonCookie", "lockfile", "DevToolsActivePort"] {
        let _ = std::fs::remove_file(profile.join(f));
    }
}

/// El navegador escribe aquí el puerto y la ruta del WebSocket de control.
fn read_devtools_port(profile: &Path) -> Option<String> {
    let s = std::fs::read_to_string(profile.join("DevToolsActivePort")).ok()?;
    let mut lines = s.lines();
    let port: u16 = lines.next()?.trim().parse().ok()?;
    let path = lines.next()?.trim().to_string();
    Some(format!("ws://127.0.0.1:{port}{path}"))
}

pub fn cdp(ws_url: &str, method: &str, params: Value) -> Result<Value, String> {
    let (mut ws, _) = tungstenite::connect(ws_url).map_err(|e| e.to_string())?;
    if let tungstenite::stream::MaybeTlsStream::Plain(s) = ws.get_ref() {
        let _ = s.set_read_timeout(Some(Duration::from_secs(6)));
    }
    let msg = json!({"id": 1, "method": method, "params": params}).to_string();
    ws.send(tungstenite::Message::text(msg)).map_err(|e| e.to_string())?;
    loop {
        match ws.read() {
            Ok(tungstenite::Message::Text(t)) => {
                let v: Value = serde_json::from_str(t.as_str()).unwrap_or(Value::Null);
                if v["id"] == 1 {
                    let _ = ws.close(None);
                    if let Some(err) = v.get("error") {
                        return Err(err.to_string());
                    }
                    return Ok(v["result"].clone());
                }
            }
            Ok(_) => {}
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// El dominio de la cookie es `dom` o uno de sus subdominios (no basta con que termine igual: «evilgoogle.com» no es google.com).
fn dom_ok(d: &str, dom: &str) -> bool {
    let d = d.trim_start_matches('.');
    d == dom || (d.len() > dom.len() && d.ends_with(dom) && d.as_bytes()[d.len() - dom.len() - 1] == b'.')
}

/// Escribe un archivo con los datos de la sesión: solo lo lee el dueño (0600 en Linux/macOS).
fn write_private(path: &Path, data: &str) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path)?;
        return f.write_all(data.as_bytes());
    }
    #[allow(unreachable_code)]
    std::fs::write(path, data)
}

fn has(cookies: &[Value], domain: &str, names: &[&str]) -> bool {
    cookies.iter().any(|c| {
        dom_ok(c["domain"].as_str().unwrap_or(""), domain) && names.contains(&c["name"].as_str().unwrap_or(""))
    })
}
/// Sesión de YouTube lista (lo que yt-dlp necesita).
/// Hace falta SAPISID de youtube.com: con eso funcionan yt-dlp *y* YouTube Music.
/// (LOGIN_INFO solo no basta: puede quedar de una sesión vieja y YouTube Music pediría iniciar sesión.)
pub fn youtube_ready(c: &[Value]) -> bool {
    has(c, "youtube.com", &["SAPISID", "__Secure-3PAPISID"])
}
/// Sesión de Google iniciada (puede faltar pasar por youtube.com).
fn google_ready(c: &[Value]) -> bool {
    has(c, "google.com", &["SAPISID", "__Secure-3PAPISID", "SID"])
}

/// Guarda cookies de YouTube/Google en formato Netscape (el que lee yt-dlp).
pub fn save_netscape(cookies: &[Value], path: &Path) -> std::io::Result<usize> {
    let far = util::now() + 180 * 86400;
    let mut out = String::from("# Netscape HTTP Cookie File\n# Generado por ONX\n\n");
    let mut n = 0;
    for c in cookies {
        let d = c["domain"].as_str().unwrap_or("");
        if !(dom_ok(d, "youtube.com") || dom_ok(d, "google.com")) {
            continue;
        }
        // Una cookie con tabulaciones o saltos de línea rompería el formato y podría colar líneas de otros dominios
        let bad = |s: &str| s.contains(['\t', '\r', '\n']);
        if bad(d) || bad(c["name"].as_str().unwrap_or("")) || bad(c["value"].as_str().unwrap_or("")) || bad(c["path"].as_str().unwrap_or("")) {
            continue;
        }
        let exp = c["expires"].as_f64().unwrap_or(-1.0);
        let exp = if exp > 0.0 { exp as u64 } else { far };
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            d,
            if d.starts_with('.') { "TRUE" } else { "FALSE" },
            c["path"].as_str().unwrap_or("/"),
            if c["secure"].as_bool().unwrap_or(false) { "TRUE" } else { "FALSE" },
            exp,
            c["name"].as_str().unwrap_or(""),
            c["value"].as_str().unwrap_or("")
        ));
        n += 1;
    }
    // Se escribe en un archivo aparte y se cambia de nombre: así el motor nunca lee un archivo a medias
    let tmp = path.with_extension("tmp");
    write_private(&tmp, &out)?;
    if std::fs::rename(&tmp, path).is_err() {
        write_private(path, &out)?;
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(n)
}

fn get_cookies(ws: &str) -> Result<Vec<Value>, String> {
    cdp(ws, "Storage.getCookies", json!({})).map(|v| v["cookies"].as_array().cloned().unwrap_or_default())
}

/// Cierra el navegador "con amabilidad" (como al cerrar la ventana) para que guarde las cookies en disco.
fn close_gracefully(child: &mut std::process::Child, profile: &Path) {
    if profile.to_string_lossy().contains("onx_profile") || profile.to_string_lossy().contains("firefox_profile") {
        stop_firefox(profile);
        let _ = child.kill();
        return;
    }
    #[cfg(windows)]
    {
        let _ = util::command("taskkill").args(["/PID", &child.id().to_string(), "/T"]).output();
    }
    #[cfg(unix)]
    {
        let _ = std::process::Command::new("kill").args(["-TERM", &child.id().to_string()]).output();
    }
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(10) {
        if let Ok(Some(_)) = child.try_wait() {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let _ = child.kill();
    kill_profile_browsers(profile);
}

/// Abre el perfil en segundo plano (sin ventana) con DevTools y espera la conexión.
fn launch_headless(path: &Path, profile: &Path, url: &str, ua: Option<&str>) -> Result<(std::process::Child, String), String> {
    kill_profile_browsers(profile);
    let mut cmd = util::command(&path.to_string_lossy());
    cmd.arg(format!("--user-data-dir={}", profile.display()))
        .args(["--headless=new", "--remote-debugging-port=0", "--no-first-run", "--no-default-browser-check", "--mute-audio"]);
    if let Some(ua) = ua {
        cmd.arg(format!("--user-agent={ua}"));
    }
    let mut child = cmd.arg(url).spawn().map_err(|e| e.to_string())?;
    let t0 = Instant::now();
    loop {
        if let Some(ws) = read_devtools_port(profile) {
            if get_cookies(&ws).is_ok() {
                return Ok((child, ws));
            }
        }
        if t0.elapsed() > Duration::from_secs(25) {
            let _ = child.kill();
            kill_profile_browsers(profile);
            return Err("El navegador no respondió al leer la sesión.".into());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn close_headless(mut child: std::process::Child, ws: &str, profile: &Path) {
    let _ = cdp(ws, "Browser.close", json!({}));
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(5) {
        if let Ok(Some(_)) = child.try_wait() {
            break;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    let _ = child.kill();
    kill_profile_browsers(profile);
}

/// Lee la sesión guardada en el perfil sin mostrar ventanas.
/// Visita un inicio de sesión "pasivo" que solo redirige a YouTube si ya hay sesión de Google
/// (así se crean las cookies de YouTube aunque se haya cerrado la ventana antes de llegar).
fn capture_headless(path: &Path, profile: &Path) -> Result<Vec<Value>, String> {
    // 1) Averiguar el user-agent real y quitarle "Headless" (algunas páginas lo miran).
    let ua = {
        let (child, ws) = launch_headless(path, profile, "about:blank", None)?;
        let ua = cdp(&ws, "Browser.getVersion", json!({}))
            .ok()
            .and_then(|v| v["userAgent"].as_str().map(|s| s.replace("HeadlessChrome", "Chrome").replace("Headless", "")));
        close_headless(child, &ws, profile);
        ua
    };
    // 2) Abrir YouTube pasando por el login pasivo y esperar a que aparezcan sus cookies.
    let passive = "https://accounts.google.com/ServiceLogin?service=youtube&passive=true&continue=https%3A%2F%2Fwww.youtube.com%2F";
    let (child, ws) = launch_headless(path, profile, passive, ua.as_deref())?;
    let t0 = Instant::now();
    let mut cookies = vec![];
    while t0.elapsed() < Duration::from_secs(25) {
        std::thread::sleep(Duration::from_millis(800));
        if let Ok(c) = get_cookies(&ws) {
            cookies = c;
            if youtube_ready(&cookies) {
                std::thread::sleep(Duration::from_millis(1500)); // que terminen de crearse todas
                if let Ok(c) = get_cookies(&ws) {
                    if !c.is_empty() {
                        cookies = c;
                    }
                }
                break;
            }
        }
    }
    close_headless(child, &ws, profile);
    Ok(cookies)
}

/// Flujo completo (bloqueante). `status(paso, mensaje)`; pasos: opening, waiting, capturing.
///
/// Importante: Google bloquea el inicio de sesión ("este navegador no es seguro") si el navegador
/// tiene DevTools remoto activado. Por eso la ventana donde inicias sesión es un navegador normal,
/// sin ningún control; las cookies se leen después, en segundo plano, cuando ya no hace falta iniciar sesión.
pub fn run(ctl: &Control, status: impl Fn(&str, &str)) -> Result<usize, String> {
    let (name, path) = find_browser().ok_or("No encontré Chrome, Edge, Brave ni Firefox instalados.")?;
    let ff = is_firefox(&name);
    let profile = profile_for(&name);
    let _ = std::fs::create_dir_all(&profile);

    // 0) ¿El perfil ya tiene sesión? Entonces se captura directo, sin abrir ventanas.
    status("opening", "Revisando si ya tienes una sesión guardada…");
    if let Ok(c) = capture(&name, &path, &profile) {
        if youtube_ready(&c) {
            status("capturing", "Sesión encontrada. Guardando cookies…");
            return save_netscape(&c, &util::cookies_path()).map_err(|e| e.to_string());
        }
    }
    if ctl.cancel.load(Ordering::Relaxed) {
        return Err("Cancelado.".into());
    }

    // 1) Navegador normal (sin DevTools) para que inicies sesión tú.
    status("opening", &format!("Abriendo {name}…"));
    kill_profile_browsers(&profile);
    let mut child = if ff {
        firefox_prefs(&profile);
        stop_firefox(&profile);
        std::process::Command::new(&path)
            .args(["--no-remote", "--new-instance", "--profile"])
            .arg(&profile)
            .arg(LOGIN_URL)
            .spawn()
    } else {
        std::process::Command::new(&path)
            .arg(format!("--user-data-dir={}", profile.display()))
            .args(["--no-first-run", "--no-default-browser-check", "--new-window", LOGIN_URL])
            .spawn()
    }
    .map_err(|e| format!("No pude abrir {name}: {e}"))?;
    status(
        "waiting",
        &format!("Inicia sesión con tu cuenta en la ventana de {name}. Cuando veas YouTube con tu cuenta, cierra esa ventana o pulsa «Ya inicié sesión»."),
    );

    let start = Instant::now();
    loop {
        if ctl.cancel.load(Ordering::Relaxed) {
            close_gracefully(&mut child, &profile);
            return Err("Cancelado.".into());
        }
        if ctl.capture_now.swap(false, Ordering::Relaxed) {
            status("capturing", &format!("Cerrando {name} y guardando la sesión…"));
            close_gracefully(&mut child, &profile);
            break;
        }
        if let Ok(Some(_)) = child.try_wait() {
            // Firefox (sobre todo el snap) puede lanzar un proceso intermedio que termina antes que la ventana
            if !(ff && profile_running(&profile)) {
                break; // el usuario cerró la ventana
            }
        }
        if start.elapsed() > Duration::from_secs(20 * 60) {
            close_gracefully(&mut child, &profile);
            return Err("Pasaron 20 minutos sin terminar el inicio de sesión.".into());
        }
        std::thread::sleep(Duration::from_millis(400));
    }
    kill_profile_browsers(&profile); // por si quedó algún proceso hijo

    // 2) Leer las cookies en segundo plano.
    status("capturing", "Capturando cookies…");
    let cookies = capture(&name, &path, &profile)?;
    if !youtube_ready(&cookies) {
        return Err(if google_ready(&cookies) {
            "Entraste a Google pero YouTube no confirmó la sesión. Reintenta y espera a ver YouTube con tu cuenta antes de cerrar.".into()
        } else {
            "No encontré una sesión iniciada. Reintenta y termina de entrar con tu cuenta antes de cerrar la ventana.".into()
        });
    }
    save_netscape(&cookies, &util::cookies_path()).map_err(|e| e.to_string())
}

/// Archivo que avisa al motor de música que la sesión se está renovando (espera a que termine antes de usar las cookies).
pub fn refresh_lock() -> PathBuf {
    util::app_dir().join("session_refresh.lock")
}

/// Renueva las cookies SIN ventanas, desde el perfil del navegador de ONX donde ya iniciaste sesión.
/// Google acorta la vida de las cookies exportadas (a las pocas horas dejan de servir); el perfil, en cambio,
/// conserva la sesión: al abrirlo unos segundos en segundo plano el navegador las renueva y aquí se vuelven a guardar.
pub fn refresh_silent() -> Result<usize, String> {
    let (name, path) = find_browser().ok_or("No encontré Chrome, Edge, Brave ni Firefox instalados.")?;
    let profile = profile_for(&name);
    if !profile.is_dir() {
        return Err("Todavía no hay una sesión iniciada en este equipo.".into());
    }
    let _ = std::fs::write(refresh_lock(), util::now().to_string());
    let res = (|| {
        let c = capture(&name, &path, &profile)?;
        if !youtube_ready(&c) {
            return Err("El perfil ya no tiene la sesión iniciada: hay que volver a entrar con tu cuenta.".to_string());
        }
        save_netscape(&c, &util::cookies_path()).map_err(|e| e.to_string())
    })();
    let _ = std::fs::remove_file(refresh_lock());
    res
}
