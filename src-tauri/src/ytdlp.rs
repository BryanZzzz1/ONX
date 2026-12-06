//! Todo lo que habla con yt-dlp: análisis de links y cola de descargas.

use crate::util::{self, Config, LibEntry, Tool};
use serde::Serialize;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read};
use std::process::Stdio;
use std::sync::{Arc, Mutex};

#[derive(Serialize, Clone, Default)]
pub struct Job {
    pub id: u64,
    pub url: String,
    pub title: String,
    pub thumbnail: String,
    pub quality: String,
    /// queued | downloading | processing | done | error | cancelled
    pub status: String,
    pub phase: String,
    pub progress: f64,
    pub speed: String,
    pub eta: String,
    pub items_done: u32,
    pub file: Option<String>,
    pub error: Option<String>,
    #[serde(skip)]
    pub pid: Option<u32>,
}

#[derive(Default)]
pub struct Jobs {
    pub list: Vec<Job>,
    pub next: u64,
}

pub type Shared = Arc<Mutex<Jobs>>;

pub fn base_cmd(tool: &Tool, cfg: &Config) -> std::process::Command {
    let mut c = util::command(&tool.program);
    c.args(&tool.prefix)
        .args(["--no-warnings", "--newline", "--color", "never", "--encoding", "utf-8"])
        .args(cfg.cookie_args())
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1")
        .env("PATH", util::bundled_path_env()); // deno y ffmpeg incluidos primero
    if let Some(ff) = util::find_ffmpeg() {
        c.arg("--ffmpeg-location").arg(ff);
    }
    c
}

/// Analiza un link: título, miniatura, resoluciones disponibles, si es playlist...
pub fn analyze(tool: &Tool, cfg: &Config, url: &str) -> Result<Value, String> {
    let out = base_cmd(tool, cfg)
        .args(["-J", "--flat-playlist", "--", url])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(util::friendly_error(&String::from_utf8_lossy(&out.stderr)));
    }
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|e| format!("Respuesta inválida de yt-dlp: {e}"))?;
    if v["_type"] == "playlist" {
        let entries = v["entries"].as_array().map(|a| a.len()).unwrap_or(0);
        let thumb = v["thumbnails"].as_array().and_then(|t| t.last()).map(|t| t["url"].clone())
            .or_else(|| v["entries"][0]["thumbnails"].as_array().and_then(|t| t.last()).map(|t| t["url"].clone()))
            .unwrap_or(Value::Null);
        return Ok(json!({
            "playlist": true, "title": v["title"], "uploader": v["uploader"].as_str().or(v["channel"].as_str()),
            "count": entries, "thumbnail": thumb, "heights": [2160, 1440, 1080, 720, 480, 360]
        }));
    }
    let mut heights: Vec<u64> = v["formats"]
        .as_array()
        .map(|f| {
            f.iter()
                .filter(|x| x["vcodec"].as_str().map(|c| c != "none").unwrap_or(false))
                .filter_map(|x| x["height"].as_u64())
                .collect()
        })
        .unwrap_or_default();
    heights.sort_unstable_by(|a, b| b.cmp(a));
    heights.dedup();
    Ok(json!({
        "playlist": false, "title": v["title"], "uploader": v["uploader"].as_str().or(v["channel"].as_str()),
        "duration": v["duration"], "thumbnail": v["thumbnail"], "views": v["view_count"], "heights": heights
    }))
}

/// Selector de formato de yt-dlp. `quality`: "best" | "audio" | "<alto>"
fn format_args(quality: &str, container: &str) -> Vec<String> {
    if quality == "audio" {
        return vec![
            "-f", "ba/b", "-x", "--audio-format", "mp3", "--audio-quality", "0",
            // Etiquetas: título, artista, álbum, año… (yt-dlp usa track/artist/album de YouTube Music)
            "--embed-metadata",
            // Carátula incrustada, convertida a JPG y recortada al cuadrado del centro (como un disco)
            // (se convierte a PNG porque si ya viniera en JPG yt-dlp se saltaría la conversión y el recorte)
            "--embed-thumbnail", "--convert-thumbnails", "png",
            "--ppa", "ThumbnailsConvertor+FFmpeg_o:-vf crop=\"'if(gt(ih,iw),iw,ih)':'if(gt(iw,ih),ih,iw)'\"",
        ]
        .into_iter().map(String::from).collect();
    }
    let h = quality.parse::<u32>().map(|h| format!("[height<={h}]")).unwrap_or_default();
    // MP4: en 4K YouTube ofrece AV1 dentro de mp4; en ≤1080p, a igual resolución se prefiere H.264
    // (máxima compatibilidad). Si no hay mp4 en esa calidad, cae a lo mejor y se guarda en mkv.
    let fmt = match container {
        "mp4" => format!("bv*{h}[ext=mp4]+ba[ext=m4a]/bv*{h}+ba/b{h}/b"),
        "webm" => format!("bv*{h}[ext=webm]+ba[ext=webm]/bv*{h}+ba/b{h}/b"),
        _ => format!("bv*{h}+ba/b{h}/b"),
    };
    let merge = match container {
        "mp4" => "mp4/mkv",
        "webm" => "webm/mkv",
        _ => "mkv",
    };
    // Orden: primero resolución (la más alta permitida), luego fps, luego códec.
    let res = quality.parse::<u32>().map(|h| format!("res:{h}")).unwrap_or_else(|_| "res".into());
    let sort = match container {
        "mp4" => format!("{res},fps,vcodec:h264,acodec:aac"),
        _ => format!("{res},fps"),
    };
    vec!["-f".into(), fmt, "--merge-output-format".into(), merge.into(), "-S".into(), sort]
}

/// Crea el trabajo en la lista (lo usa Android; en escritorio lo hace `start`).
#[allow(dead_code)]
pub fn new_job(jobs: &Shared, url: &str, quality: &str, meta: &Value) -> u64 {
    let mut j = jobs.lock().unwrap();
    j.next += 1;
    let id = j.next;
    j.list.push(Job {
        id,
        url: url.to_string(),
        title: meta["title"].as_str().unwrap_or(url).to_string(),
        thumbnail: meta["thumbnail"].as_str().unwrap_or("").to_string(),
        quality: quality.to_string(),
        status: "queued".into(),
        ..Default::default()
    });
    id
}

pub fn start(jobs: &Shared, tool: Tool, cfg: Config, url: String, quality: String, playlist: bool, meta: Value) -> u64 {
    let id = {
        let mut j = jobs.lock().unwrap();
        j.next += 1;
        let id = j.next;
        j.list.push(Job {
            id,
            url: url.clone(),
            title: meta["title"].as_str().unwrap_or(&url).to_string(),
            thumbnail: meta["thumbnail"].as_str().unwrap_or("").to_string(),
            quality: quality.clone(),
            status: "queued".into(),
            ..Default::default()
        });
        id
    };
    let jobs = jobs.clone();
    std::thread::spawn(move || run_job(jobs, id, tool, cfg, url, quality, playlist));
    id
}

fn update(jobs: &Shared, id: u64, f: impl FnOnce(&mut Job)) {
    if let Some(j) = jobs.lock().unwrap().list.iter_mut().find(|j| j.id == id) {
        f(j);
    }
}

fn human_speed(b: f64) -> String {
    if b <= 0.0 { return String::new(); }
    let units = ["B/s", "KB/s", "MB/s", "GB/s"];
    let mut v = b;
    let mut i = 0;
    while v >= 1024.0 && i < 3 { v /= 1024.0; i += 1; }
    format!("{v:.1} {}", units[i])
}

fn human_eta(s: f64) -> String {
    if s <= 0.0 { return String::new(); }
    let s = s as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

fn run_job(jobs: Shared, id: u64, tool: Tool, cfg: Config, url: String, quality: String, playlist: bool) {
    let folder = std::path::PathBuf::from(&cfg.folder);
    let _ = std::fs::create_dir_all(&folder);
    // Música: "Artista - Canción" cuando YouTube Music trae esos datos; si no, el título.
    let name = if quality == "audio" { "%(artist&{} - |)s%(track,title)s.%(ext)s" } else { "%(title)s%(height& [{}p]| [video])s.%(ext)s" };
    // Plantilla relativa + carpetas home/temp: cada descarga usa su propia carpeta temporal,
    // así dos descargas del mismo video no chocan entre sí.
    let tmpl = format!("%(playlist_title&{{}}/|)s{name}");
    let tmp = util::app_dir().join("tmp").join(format!("job-{id}-{}", util::now()));

    let mut cmd = base_cmd(&tool, &cfg);
    cmd.args(format_args(&quality, &cfg.container))
        .arg("-P").arg(format!("home:{}", folder.display()))
        .arg("-P").arg(format!("temp:{}", tmp.display()))
        .arg("-o").arg(&tmpl)
        .args(["--windows-filenames", "--no-simulate", "--no-mtime"])
        .arg(if playlist { "--yes-playlist" } else { "--no-playlist" })
        .args(if playlist { vec!["--ignore-errors"] } else { vec![] })
        .args(["--progress", "--progress-template",
               "download:@@P%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s|%(info.vcodec)s|%(progress.status)s"])
        .args(["--print", "before_dl:@@M%(.{title,thumbnail,duration,uploader,id,playlist_title})j"])
        .args(["--print", "after_move:@@F%(filepath)s"])
        .arg("--").arg(&url)
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            update(&jobs, id, |j| { j.status = "error".into(); j.error = Some(e.to_string()); });
            return;
        }
    };
    update(&jobs, id, |j| { j.status = "downloading".into(); j.pid = Some(child.id()); });

    let mut stderr = child.stderr.take().unwrap();
    let err_thread = std::thread::spawn(move || {
        let mut s = Vec::new();
        let _ = stderr.read_to_end(&mut s);
        String::from_utf8_lossy(&s).into_owned()
    });

    let mut meta = Value::Null;
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut buf = Vec::new();
    while reader.read_until(b'\n', &mut buf).map(|n| n > 0).unwrap_or(false) {
        let line = String::from_utf8_lossy(&buf).trim_end().to_string();
        buf.clear();
        if let Some(p) = line.strip_prefix("@@P") {
            let f: Vec<&str> = p.split('|').collect();
            let num = |i: usize| f.get(i).and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0);
            let total = if num(1) > 0.0 { num(1) } else { num(2) };
            let pct = if total > 0.0 { (num(0) / total * 100.0).min(100.0) } else { 0.0 };
            let is_audio = f.get(5).map(|v| *v == "none").unwrap_or(false);
            let finished = f.get(6).map(|v| *v == "finished").unwrap_or(false);
            update(&jobs, id, |j| {
                // "finished" = terminó una parte; si no viene otra, sigue la unión/conversión.
                j.status = if finished { "processing".into() } else { "downloading".into() };
                j.phase = if is_audio { "audio".into() } else { "video".into() };
                j.progress = pct;
                j.speed = human_speed(num(3));
                j.eta = human_eta(num(4));
            });
        } else if let Some(m) = line.strip_prefix("@@M") {
            meta = serde_json::from_str(m).unwrap_or(Value::Null);
            update(&jobs, id, |j| {
                if let Some(t) = meta["title"].as_str() { j.title = t.to_string(); }
                if let Some(t) = meta["thumbnail"].as_str() { j.thumbnail = t.to_string(); }
                j.progress = 0.0;
            });
        } else if let Some(file) = line.strip_prefix("@@F") {
            util::library_add(LibEntry {
                file: file.to_string(),
                title: meta["title"].as_str().unwrap_or("").to_string(),
                thumbnail: meta["thumbnail"].as_str().unwrap_or("").to_string(),
                uploader: meta["uploader"].as_str().unwrap_or("").to_string(),
                duration: meta["duration"].as_f64().unwrap_or(0.0),
                added: util::now(),
                playlist: meta["playlist_title"].as_str().unwrap_or("").to_string(),
            });
            update(&jobs, id, |j| { j.file = Some(file.to_string()); j.items_done += 1; });
        } else if line.starts_with("[Merger]") || line.starts_with("[ExtractAudio]")
            || line.starts_with("[VideoConvertor]") || line.starts_with("[FixupM") {
            update(&jobs, id, |j| { j.status = "processing".into(); j.progress = 100.0; j.speed.clear(); j.eta.clear(); });
        }
    }
    let ok = child.wait().map(|s| s.success()).unwrap_or(false);
    let _ = std::fs::remove_dir_all(&tmp);
    let err = err_thread.join().unwrap_or_default();
    update(&jobs, id, |j| {
        j.pid = None;
        j.speed.clear();
        j.eta.clear();
        if j.status == "cancelled" {
            return;
        }
        if ok || (playlist && j.items_done > 0) {
            j.status = "done".into();
            j.progress = 100.0;
        } else {
            j.status = "error".into();
            j.error = Some(util::friendly_error(&err));
        }
    });
}

pub fn cancel(jobs: &Shared, id: u64) {
    let pid = {
        let mut g = jobs.lock().unwrap();
        g.list.iter_mut().find(|j| j.id == id).and_then(|j| {
            j.status = "cancelled".into();
            j.pid
        })
    };
    if let Some(pid) = pid {
        util::kill_tree(pid);
    }
}
