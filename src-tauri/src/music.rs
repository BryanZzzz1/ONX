//! Música: puente con el motor de YouTube Music (Python + ytmusicapi) y caché de audio para streaming.

use crate::util::{self, Config, Tool};
use crate::ytdlp;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::Duration;

const ENGINE: &str = include_str!("music.py");
const CACHE_LIMIT: u64 = u64::MAX; // sin límite: se guarda todo lo que el usuario escucha (modo sin conexión)

type Pending = Arc<Mutex<HashMap<u64, mpsc::Sender<Value>>>>;
type Flight = Arc<(Mutex<Option<Result<String, String>>>, Condvar)>;

struct Proc {
    child: Child,
    stdin: ChildStdin,
}

#[derive(Default)]
pub struct Music {
    proc_: Mutex<Option<Proc>>,
    next: AtomicU64,
    pending: Pending,
    inflight: Mutex<HashMap<String, Flight>>,
}

/// Python a usar: el incluido con la app (bin\python) o, en desarrollo, el del sistema.
pub(crate) fn python() -> (PathBuf, Option<PathBuf>) {
    if let Some(d) = util::exe_dir() {
        let exe = d.join("bin").join("python").join(if cfg!(windows) { "python.exe" } else { "bin/python3" });
        if exe.is_file() {
            return (exe, Some(d.join("bin").join("music")));
        }
    }
    let p = std::env::var_os("ONX_PYTHON").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(if cfg!(windows) { "python" } else { "python3" }));
    (p, None)
}

pub fn cache_dir() -> PathBuf {
    let d = util::app_dir().join("music_cache");
    let _ = std::fs::create_dir_all(&d);
    d
}

impl Music {
    fn spawn(&self) -> Result<Proc, String> {
        let script = util::app_dir().join("music_engine.py");
        std::fs::write(&script, ENGINE).map_err(|e| e.to_string())?;
        let (py, site) = python();
        let mut cmd = util::command(&py.to_string_lossy());
        cmd.args(["-u", "-s", "-X", "utf8"]).arg(&script)
            .env("PYTHONIOENCODING", "utf-8")
            .env("ONX_COOKIES", util::cookies_path())
            .env("ONX_VCACHE", util::app_dir().join("video_cache"))
            .env("ONX_LOG", util::app_dir().join("engine.log"))
            .env("PATH", util::bundled_path_env()) // deno incluido (yt-dlp lo usa con YouTube)
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        if let Some(site) = site {
            // Python incluido: aislarlo de cualquier Python instalado en el sistema
            // Windows: python.exe está en la raíz del Python incluido. Linux/macOS: está en <raíz>/bin/python3.
            let home = if cfg!(windows) { py.parent() } else { py.parent().and_then(|b| b.parent()) };
            cmd.env("PYTHONPATH", site).env("PYTHONHOME", home.unwrap_or(Path::new(".")))
                .env_remove("PYTHONSTARTUP").env("PYTHONNOUSERSITE", "1");
        }
        let mut child = cmd.spawn().map_err(|e| format!("No pude iniciar el motor de música: {e}"))?;
        let stdin = child.stdin.take().ok_or("sin stdin")?;
        let stdout = child.stdout.take().ok_or("sin stdout")?;
        let pending = self.pending.clone();
        std::thread::spawn(move || {
            let mut r = BufReader::new(stdout);
            let mut buf = Vec::new();
            while r.read_until(b'\n', &mut buf).map(|n| n > 0).unwrap_or(false) {
                if let Ok(v) = serde_json::from_slice::<Value>(&buf) {
                    if let Some(id) = v["id"].as_u64() {
                        if let Some(tx) = pending.lock().unwrap().remove(&id) {
                            let _ = tx.send(v);
                        }
                    }
                }
                buf.clear();
            }
            // El motor terminó: avisar a todos los que esperaban
            for (_, tx) in pending.lock().unwrap().drain() {
                let _ = tx.send(json!({"ok": false, "error": "El motor de música se cerró. Reintenta."}));
            }
        });
        Ok(Proc { child, stdin })
    }

    /// Llama al motor (bloqueante, con tiempo límite de 60 s).
    pub fn call(&self, cmd: &str, args: Value) -> Result<Value, String> {
        self.call_t(cmd, args, 60)
    }

    pub fn call_t(&self, cmd: &str, args: Value, secs: u64) -> Result<Value, String> {
        #[cfg(target_os = "android")]
        return self.call_android(cmd, args, secs);
        #[cfg(not(target_os = "android"))]
        self.call_desktop(cmd, args, secs)
    }

    /// Android: el motor corre dentro de la app (Python/Chaquopy) y responde por HTTP local.
    #[cfg(target_os = "android")]
    fn call_android(&self, cmd: &str, args: Value, secs: u64) -> Result<Value, String> {
        use std::io::Read;
        use std::net::{SocketAddr, TcpStream};
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let body = json!({"id": id, "cmd": cmd, "args": args}).to_string();
        // El motor tarda unos segundos en arrancar: esperar a que escriba engine.json
        let info_path = util::app_dir().join("engine.json");
        let mut info = None;
        for _ in 0..200 {
            if let Some(v) = std::fs::read_to_string(&info_path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
                info = Some(v);
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let info = info.ok_or("El motor de música no arrancó. Reinicia la app.")?;
        let port = info["port"].as_u64().unwrap_or(0) as u16;
        let token = info["token"].as_str().unwrap_or("");
        let addr: SocketAddr = ([127, 0, 0, 1], port).into();
        let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(5)).map_err(|_| "El motor de música no responde. Reinicia la app.".to_string())?;
        let _ = s.set_read_timeout(Some(Duration::from_secs(secs)));
        let req = format!("POST /cmd HTTP/1.1\r\nHost: 127.0.0.1\r\nX-ONX-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
        s.write_all(req.as_bytes()).and_then(|_| s.write_all(body.as_bytes())).map_err(|e| e.to_string())?;
        let mut buf = Vec::new();
        s.read_to_end(&mut buf).map_err(|_| "YouTube Music tardó demasiado en responder.".to_string())?;
        let at = buf.windows(4).position(|w| w == b"\r\n\r\n").ok_or_else(|| format!("Respuesta inválida del motor (sin cabecera, {} bytes)", buf.len()))?;
        let v: Value = serde_json::from_slice(&buf[at + 4..]).map_err(|_| format!("Respuesta inválida del motor: {}", String::from_utf8_lossy(&buf[..buf.len().min(200)])))?;
        if v["ok"] == true { Ok(v["data"].clone()) } else { Err(v["error"].as_str().unwrap_or("Error desconocido").to_string()) }
    }

    #[cfg(not(target_os = "android"))]
    fn call_desktop(&self, cmd: &str, args: Value, secs: u64) -> Result<Value, String> {
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let (tx, rx) = mpsc::channel();
        self.pending.lock().unwrap().insert(id, tx);
        {
            let mut g = self.proc_.lock().unwrap();
            let alive = g.as_mut().map(|p| matches!(p.child.try_wait(), Ok(None))).unwrap_or(false);
            if !alive {
                *g = Some(self.spawn().inspect_err(|_| {
                    self.pending.lock().unwrap().remove(&id);
                })?);
            }
            let line = json!({"id": id, "cmd": cmd, "args": args}).to_string() + "\n";
            let p = g.as_mut().unwrap();
            if p.stdin.write_all(line.as_bytes()).and_then(|_| p.stdin.flush()).is_err() {
                let _ = p.child.kill();
                *g = None;
                self.pending.lock().unwrap().remove(&id);
                return Err("El motor de música no respondió. Reintenta.".into());
            }
        }
        match rx.recv_timeout(Duration::from_secs(secs)) {
            Ok(v) if v["ok"] == true => Ok(v["data"].clone()),
            Ok(v) => Err(v["error"].as_str().unwrap_or("Error desconocido").to_string()),
            Err(_) => {
                self.pending.lock().unwrap().remove(&id);
                Err("YouTube Music tardó demasiado en responder.".into())
            }
        }
    }

    /// Arranca el motor en segundo plano para que la primera búsqueda/canción sea rápida.
    pub fn warm(&self) {
        let _ = self.call_t("status", json!({}), 30);
    }

    pub fn shutdown(&self) {
        if let Some(mut p) = self.proc_.lock().unwrap().take() {
            let _ = p.child.kill();
        }
    }

    /// Arranque rápido (Android): si la canción ya está en caché devuelve la ruta; si no, un enlace directo
    /// por el proxy del motor mientras la descarga la llena en segundo plano.
    pub fn quick(&self, id: &str, q: &str, only: bool, hint: &Value) -> Result<Value, String> {
        if !(id.len() == 11 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')) {
            return Err("Identificador de canción inválido.".into());
        }
        let dir = cache_dir();
        let fresh = hint["fresh"].as_bool().unwrap_or(false);
        if let Some(p) = cached_q(&dir, id, q) {
            if fresh {
                let _ = std::fs::remove_file(&p);   // reintento tras un fallo: se descarta lo guardado (puede estar dañado)
            } else {
                touch(&p);
                return Ok(json!({"path": p.to_string_lossy()}));
            }
        }
        if only {
            return Err("Esta canción no está guardada en este equipo para escucharla sin conexión. Apaga el modo sin conexión para bajarla.".into());
        }
        let out = dir.join(format!("{}.%(ext)s", qkey(id, q))).to_string_lossy().into_owned();
        let v = self.call_t("aplay", json!({"id": id, "out": out, "q": q, "title": hint["title"], "artist": hint["artist"], "duration": hint["duration"], "fresh": fresh}), 60)?;
        Ok(json!({"url": v["url"], "itag": v["itag"], "id": v["id"]}))
    }

    /// Deja el audio de una canción en la caché y devuelve la ruta (dedupe de pedidos simultáneos).
    pub fn prepare(&self, tool: &Tool, cfg: &Config, id: &str, q: &str) -> Result<String, String> {
        let (key, url) = if id.starts_with("http://") || id.starts_with("https://") {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            id.hash(&mut h);
            (format!("url{:x}", h.finish()), id.to_string())
        } else if id.len() == 11 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            (qkey(id, q), format!("https://music.youtube.com/watch?v={id}"))
        } else {
            return Err("Identificador de canción inválido.".into());
        };
        let dir = cache_dir();
        if let Some(p) = if key.len() >= 11 && !key.starts_with("url") { cached_q(&dir, id, q) } else { cached(&dir, &key) } {
            touch(&p);
            return Ok(p.to_string_lossy().into_owned());
        }
        // ¿Ya se está preparando? Esperar ese mismo resultado.
        let (flight, leader) = {
            let mut m = self.inflight.lock().unwrap();
            match m.get(&key) {
                Some(f) => (f.clone(), false),
                None => {
                    let f: Flight = Arc::new((Mutex::new(None), Condvar::new()));
                    m.insert(key.clone(), f.clone());
                    (f, true)
                }
            }
        };
        if !leader {
            let (lock, cv) = &*flight;
            let mut g = lock.lock().unwrap();
            while g.is_none() {
                g = cv.wait(g).unwrap();
            }
            return g.clone().unwrap();
        }
        // 1º: yt-dlp dentro del motor (ya cargado = mucho más rápido). 2º: programa yt-dlp.
        let out = dir.join(format!("{key}.%(ext)s")).to_string_lossy().into_owned();
        let res = match self.call_t("fetch", json!({"url": url, "out": out, "q": q}), 180) {
            Ok(v) if v["path"].as_str().map(|p| Path::new(p).is_file()).unwrap_or(false) => Ok(v["path"].as_str().unwrap().to_string()),
            other => {
                // Si el programa yt-dlp no existe (Android) o también falla, se muestra el motivo real del motor
                let first = other.err();
                fetch(tool, cfg, &dir, &key, &url).map_err(|e| match first { Some(f) if !f.is_empty() => f, _ => e })
            }
        };
        {
            let (lock, cv) = &*flight;
            *lock.lock().unwrap() = Some(res.clone());
            cv.notify_all();
        }
        self.inflight.lock().unwrap().remove(&key);
        if res.is_ok() {
            evict(&dir);
        }
        res
    }
}

/// Nombre en la caché: la calidad «normal» conserva el nombre de siempre.
fn qkey(id: &str, q: &str) -> String {
    match q { "low" => format!("{id}-lo"), "high" => format!("{id}-hi"), _ => id.to_string() }
}

/// Busca la canción en la caché con la calidad pedida o mejor (no se vuelve a bajar lo que ya hay).
fn cached_q(dir: &Path, id: &str, q: &str) -> Option<PathBuf> {
    let order: &[&str] = match q { "low" => &["low", "normal", "high"], "high" => &["high"], _ => &["normal", "high"] };
    order.iter().find_map(|k| cached(dir, &qkey(id, k)))
}

fn cached(dir: &Path, key: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| {
        let ok = p.file_stem().map(|s| s.to_string_lossy() == key).unwrap_or(false)
            && p.extension().map(|e| !matches!(e.to_string_lossy().as_ref(), "part" | "ytdl" | "tmp")).unwrap_or(false);
        if !ok {
            return false;
        }
        // Un archivo vacío o diminuto es una descarga que se cortó: no vale, se borra para que se vuelva a bajar
        if std::fs::metadata(p).map(|m| m.len() < 4096).unwrap_or(true) {
            let _ = std::fs::remove_file(p);
            return false;
        }
        true
    })
}

fn touch(p: &Path) {
    if let Ok(f) = std::fs::File::options().append(true).open(p) {
        let _ = f.set_modified(std::time::SystemTime::now());
    }
}

fn fetch(tool: &Tool, cfg: &Config, dir: &Path, key: &str, url: &str) -> Result<String, String> {
    let out = ytdlp::base_cmd(tool, cfg)
        .args(["-f", "140/bestaudio[ext=m4a]/bestaudio/best", "--no-playlist", "--no-progress", "--no-mtime"])
        .arg("-o").arg(dir.join(format!("{key}.%(ext)s")))
        .args(["--print", "after_move:filepath", "--no-simulate"])
        .arg("--").arg(url)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    let path = String::from_utf8_lossy(&out.stdout).lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("").to_string();
    if out.status.success() && Path::new(&path).is_file() {
        Ok(path)
    } else if let Some(p) = cached(dir, key) {
        Ok(p.to_string_lossy().into_owned())
    } else {
        Err(util::friendly_error(&String::from_utf8_lossy(&out.stderr)))
    }
}

/// Mantiene la caché bajo el límite borrando lo escuchado hace más tiempo.
fn evict(dir: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            m.is_file().then(|| (m.modified().unwrap_or(std::time::UNIX_EPOCH), m.len(), e.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    files.sort_by_key(|f| f.0);
    for (_, len, p) in files {
        if total <= CACHE_LIMIT {
            break;
        }
        if std::fs::remove_file(&p).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}
