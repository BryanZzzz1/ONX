//! Rutas, configuración, detección de herramientas y utilidades varias.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

fn home() -> PathBuf {
    std::env::var_os("ONX_HOME") // Android: carpeta privada de la app
        .or_else(|| std::env::var_os("USERPROFILE"))
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Carpeta de datos de la app. Si existe la de versiones anteriores (YVD o YT Downloader),
/// se mueve aquí para conservar la sesión, la biblioteca y los ajustes.
pub fn app_dir() -> PathBuf {
    let d = home().join(".onx");
    if !d.exists() {
        for old in [".yvd", ".yt_downloader"] {
            let o = home().join(old);
            if o.is_dir() && std::fs::rename(&o, &d).is_ok() {
                break;
            }
        }
    }
    let _ = std::fs::create_dir_all(&d);
    // Carpeta de la sesión y los ajustes: solo para el dueño (en Linux/macOS)
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700));
    }
    d
}

pub fn cookies_path() -> PathBuf {
    app_dir().join("cookies.txt")
}
pub fn profile_dir() -> PathBuf {
    app_dir().join("browser_profile")
}
fn config_path() -> PathBuf {
    app_dir().join("config.json")
}
fn library_path() -> PathBuf {
    app_dir().join("library.json")
}

pub fn default_folder() -> PathBuf {
    home().join("Downloads").join("ONX")
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub folder: String,
    /// "session" | "none" | "browser:<nombre>" | "file:<ruta>"
    pub cookies: String,
    pub container: String,
    /// "simple" | "advanced"
    pub mode: String,
    /// "aurora" | "midnight"
    pub theme: String,
    /// Al cerrar la ventana: "playing" (bandeja si suena música) | "always" | "never"
    pub tray: String,
    /// Colores de la paleta personalizada: {acc1, acc2, bA, bB, bC} en hexadecimal
    pub custom_theme: serde_json::Value,
    /// Animación del fondo: "intense" | "normal" | "soft" | "off"
    pub anim: String,
    /// Ya se mostró la bienvenida inicial
    pub onboarded: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            folder: default_folder().to_string_lossy().into_owned(),
            cookies: if cookies_path().is_file() { "session".into() } else { "none".into() },
            container: "mp4".into(),
            mode: "advanced".into(),
            theme: "midnight".into(),
            tray: "playing".into(),
            custom_theme: serde_json::json!({"acc1": "#ff2a55", "acc2": "#7b2ff7", "bA": "#ff2a55", "bB": "#5a22b8", "bC": "#00d4ff"}),
            anim: "intense".into(),
            onboarded: false,
        }
    }
}

impl Config {
    pub fn load() -> Self {
        std::fs::read_to_string(config_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) {
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(config_path(), s);
        }
    }
    /// Argumentos de cookies para yt-dlp según la configuración.
    pub fn cookie_args(&self) -> Vec<String> {
        let c = self.cookies.as_str();
        if c == "session" {
            let p = cookies_path();
            if p.is_file() {
                return vec!["--cookies".into(), p.to_string_lossy().into_owned()];
            }
        } else if let Some(b) = c.strip_prefix("browser:") {
            return vec!["--cookies-from-browser".into(), b.into()];
        } else if let Some(f) = c.strip_prefix("file:") {
            return vec!["--cookies".into(), f.into()];
        }
        vec![]
    }
}

// ---------------- Biblioteca (metadatos de lo descargado) ----------------
#[derive(Serialize, Deserialize, Clone)]
pub struct LibEntry {
    pub file: String,
    pub title: String,
    pub thumbnail: String,
    pub uploader: String,
    pub duration: f64,
    pub added: u64,
    /// Nombre de la playlist de la que vino (vacío si fue un video suelto)
    #[serde(default)]
    pub playlist: String,
}

pub fn library_load() -> Vec<LibEntry> {
    std::fs::read_to_string(library_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn library_add(e: LibEntry) {
    let mut v = library_load();
    v.retain(|x| x.file != e.file);
    v.push(e);
    if let Ok(s) = serde_json::to_string(&v) {
        let _ = std::fs::write(library_path(), s);
    }
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// ---------------- Procesos sin ventana de consola ----------------
pub fn command(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

pub fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

/// Carpetas con las herramientas incluidas en el instalador (yt-dlp, ffmpeg, deno).
pub fn bundled_dirs() -> Vec<PathBuf> {
    let Some(d) = exe_dir() else { return vec![] };
    let bin = d.join("bin");
    vec![bin.join("yt-dlp"), bin.join("ffmpeg"), bin.join("deno"), bin, d]
}

/// PATH con las herramientas incluidas primero (así yt-dlp encuentra deno y ffmpeg).
pub fn bundled_path_env() -> std::ffi::OsString {
    let mut dirs: Vec<PathBuf> = bundled_dirs().into_iter().filter(|d| d.is_dir()).collect();
    if let Some(p) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&p));
    }
    std::env::join_paths(dirs).unwrap_or_default()
}

fn which(name: &str) -> Option<PathBuf> {
    let exts: Vec<String> = if cfg!(windows) {
        vec![".exe".into(), ".cmd".into(), ".bat".into(), String::new()]
    } else {
        vec![String::new()]
    };
    let mut dirs: Vec<PathBuf> = bundled_dirs();
    if let Some(p) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&p));
    }
    for d in dirs {
        for e in &exts {
            let p = d.join(format!("{name}{e}"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Cómo invocar yt-dlp: (programa, argumentos previos).
#[derive(Clone, Serialize)]
pub struct Tool {
    pub program: String,
    pub prefix: Vec<String>,
    pub version: String,
    /// true = es el yt-dlp incluido con la app (se puede actualizar desde Ajustes)
    pub bundled: bool,
}

/// yt-dlp incluido (versión en carpeta: arranca mucho más rápido que el .exe de un solo archivo).
pub fn bundled_ytdlp() -> Option<PathBuf> {
    let name = if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" };
    let p = exe_dir()?.join("bin").join("yt-dlp").join(name);
    p.is_file().then_some(p)
}

pub fn find_ytdlp() -> Option<Tool> {
    // 1) El incluido con la app: no hace falta probar nada más.
    if let Some(p) = bundled_ytdlp() {
        let version = command(&p.to_string_lossy())
            .arg("--version")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
        if let Some(version) = version {
            return Some(Tool { program: p.to_string_lossy().into_owned(), prefix: vec![], version, bundled: true });
        }
    }
    let mut cands: Vec<(String, Vec<String>)> = vec![];
    if let Some(p) = which("yt-dlp") {
        cands.push((p.to_string_lossy().into_owned(), vec![]));
    }
    // Instalaciones de pip en Windows que no quedaron en el PATH
    if cfg!(windows) {
        for base in ["LOCALAPPDATA", "APPDATA"] {
            if let Some(b) = std::env::var_os(base) {
                for sub in ["Programs\\Python", "Python"] {
                    if let Ok(rd) = std::fs::read_dir(PathBuf::from(&b).join(sub)) {
                        for d in rd.flatten() {
                            let p = d.path().join("Scripts").join("yt-dlp.exe");
                            if p.is_file() {
                                cands.push((p.to_string_lossy().into_owned(), vec![]));
                            }
                        }
                    }
                }
            }
        }
    }
    for py in ["py", "python", "python3"] {
        cands.push((py.into(), vec!["-m".into(), "yt_dlp".into()]));
    }
    for (prog, prefix) in cands {
        if let Ok(out) = command(&prog).args(&prefix).arg("--version").output() {
            if out.status.success() {
                let version = String::from_utf8_lossy(&out.stdout).trim().to_string();
                return Some(Tool { program: prog, prefix, version, bundled: false });
            }
        }
    }
    None
}

/// Actualiza yt-dlp. El incluido se reemplaza descargando la última versión oficial
/// (con curl.exe y tar.exe que trae Windows); uno instalado con pip se actualiza con pip.
pub fn update_ytdlp(tool: &Tool) -> Result<String, String> {
    if tool.bundled {
        let bin = exe_dir().ok_or("sin carpeta")?.join("bin");
        let tmp = std::env::temp_dir().join("onx_update");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
        let zip = tmp.join("yt-dlp_win.zip");
        let url = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_win.zip";
        let out = command("curl").args(["-L", "--fail", "--silent", "--show-error", "-o"]).arg(&zip).arg(url)
            .output().map_err(|e| format!("No pude ejecutar curl: {e}"))?;
        if !out.status.success() {
            return Err(format!("Falló la descarga: {}", String::from_utf8_lossy(&out.stderr)));
        }
        let new = bin.join("yt-dlp.new");
        let _ = std::fs::remove_dir_all(&new);
        std::fs::create_dir_all(&new).map_err(|e| e.to_string())?;
        let out = command("tar").arg("-xf").arg(&zip).arg("-C").arg(&new)
            .output().map_err(|e| format!("No pude ejecutar tar: {e}"))?;
        let exe = new.join(if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" });
        if !out.status.success() || !exe.is_file() {
            let _ = std::fs::remove_dir_all(&new);
            return Err(format!("El archivo descargado no es válido. {}", String::from_utf8_lossy(&out.stderr)));
        }
        let cur = bin.join("yt-dlp");
        let old = bin.join("yt-dlp.old");
        let _ = std::fs::remove_dir_all(&old);
        if cur.exists() {
            std::fs::rename(&cur, &old).map_err(|e| format!("No pude reemplazar yt-dlp (¿hay una descarga en curso?): {e}"))?;
        }
        if let Err(e) = std::fs::rename(&new, &cur) {
            let _ = std::fs::rename(&old, &cur); // revertir
            return Err(e.to_string());
        }
        let _ = std::fs::remove_dir_all(&old);
        let _ = std::fs::remove_dir_all(&tmp);
        // También el yt-dlp del motor de música (Python incluido + pip)
        let py = bin.join("python").join("python.exe");
        let site = bin.join("music");
        if py.is_file() && site.is_dir() {
            let _ = command(&py.to_string_lossy())
                .args(["-m", "pip", "install", "--upgrade", "--no-input", "--disable-pip-version-check", "--target"])
                .arg(&site)
                .arg("yt-dlp[default]")
                .env("PYTHONHOME", bin.join("python"))
                .output();
        }
        return Ok("yt-dlp actualizado (descargas y música). Reinicia ONX para usar la versión nueva en la música.".into());
    }
    let mut c = if tool.prefix.first().map(|s| s == "-m").unwrap_or(false) {
        let mut c = command(&tool.program);
        c.args(["-m", "pip", "install", "-U", "yt-dlp"]);
        c
    } else {
        let mut c = command(&tool.program);
        c.arg("-U");
        c
    };
    let out = c.output().map_err(|e| e.to_string())?;
    let text = strip_ansi(&String::from_utf8_lossy(&out.stdout)) + &strip_ansi(&String::from_utf8_lossy(&out.stderr));
    if out.status.success() {
        Ok("yt-dlp actualizado.".into())
    } else {
        Err(text.lines().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n"))
    }
}

pub fn find_ffmpeg() -> Option<PathBuf> {
    which("ffmpeg")
}
pub fn find_deno() -> Option<PathBuf> {
    which("deno")
}

/// Traduce errores típicos de yt-dlp a algo entendible.
pub fn friendly_error(raw: &str) -> String {
    let msg = strip_ansi(raw).trim().to_string();
    let low = msg.to_lowercase();
    let tip = if (low.contains("confirm you") && low.contains("bot")) || low.contains("429") {
        "YouTube está pidiendo confirmar que no eres un bot. Ve a Ajustes → «Iniciar sesión», entra con tu cuenta y reintenta. Si ya lo hiciste, repítelo para renovar la sesión. El bloqueo 429 es temporal: esperar un rato también ayuda."
    } else if low.contains("cookie") && (low.contains("could not") || low.contains("decrypt") || low.contains("failed")) {
        "No se pudieron leer las cookies. Usa «Iniciar sesión» en Ajustes en vez de leerlas del navegador."
    } else if low.contains("ffmpeg") {
        "Problema con ffmpeg. Reinstala la app para restaurar las herramientas incluidas."
    } else if low.contains("unsupported url") || low.contains("is not a valid url") {
        "Ese link no parece válido."
    } else if low.contains("private video") || low.contains("unavailable") {
        "El video es privado o no está disponible."
    } else if low.contains("javascript") || low.contains("js runtime") || low.contains("deno") {
        "Problema con el motor JavaScript (Deno). Actualiza yt-dlp en Ajustes; si sigue, reinstala la app."
    } else {
        "Si sigue fallando, actualiza yt-dlp en Ajustes → Herramientas → «Actualizar yt-dlp»."
    };
    // Nos quedamos con las líneas de ERROR si las hay
    let errs: Vec<&str> = msg.lines().filter(|l| l.contains("ERROR")).collect();
    let body = if errs.is_empty() {
        msg.lines().rev().take(3).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n")
    } else {
        errs.join("\n")
    };
    format!("{body}\n\n💡 {tip}")
}

pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\u{1b}' {
            if it.peek() == Some(&'[') {
                it.next();
                for d in it.by_ref() {
                    if d.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Abre la carpeta y selecciona el archivo, o abre la ruta con la app por defecto.
/// Abre una dirección web en el navegador predeterminado (sin pasar por un intérprete de comandos).
pub fn open_web(url: &str) {
    #[cfg(windows)]
    {
        let _ = Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(url).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

pub fn reveal(path: &Path, select: bool) {
    #[cfg(windows)]
    {
        let mut c = Command::new("explorer");
        if select {
            c.arg(format!("/select,{}", path.display()));
        } else {
            c.arg(path);
        }
        let _ = c.spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let mut c = Command::new("open");
        if select {
            c.arg("-R");
        }
        let _ = c.arg(path).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let target = if select { path.parent().unwrap_or(path) } else { path };
        let _ = Command::new("xdg-open").arg(target).spawn();
    }
}

pub fn kill_tree(pid: u32) {
    #[cfg(windows)]
    {
        let _ = command("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).output();
    }
    #[cfg(unix)]
    {
        let _ = Command::new("kill").arg(pid.to_string()).output();
    }
}
