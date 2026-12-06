//! ONX sobre Tauri 2.
//!
//! La interfaz (`ui/index.html`) la sigue sirviendo el servidor local de `server.rs`; la ventana de Tauri
//! solo apunta a él. La interfaz habla con la ventana por un único comando, `ipc`, con los mismos mensajes
//! de texto de siempre (`drag`, `min`, `max`, `close`, `mode:*`, `np:*`, `fs:*`, `mini:*`, …).

mod login;
mod music;
mod server;
#[cfg(windows)]
mod taskbar;
#[cfg(windows)]
mod tray;
mod util;
mod ytdlp;

use std::sync::{Arc, Mutex};
use tauri::webview::PageLoadEvent;
use tauri::window::Color;
use tauri::{
    AppHandle, LogicalSize, Manager, PhysicalPosition, Size, Theme, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

/// Tamaños de cada modo.
const SIMPLE: (f64, f64) = (880.0, 640.0);
const ADVANCED: (f64, f64) = (1240.0, 800.0);
const ADVANCED_MIN: (f64, f64) = (980.0, 660.0);
const MINI: (f64, f64) = (380.0, 108.0);

/// Argumentos de WebView2. HardwareMediaKeyHandling: teclas multimedia + panel multimedia de Windows
/// (con portada). autoplay: la música puede arrancar desde la bandeja o el mini reproductor sin un clic.
#[cfg(windows)]
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --enable-features=HardwareMediaKeyHandling --autoplay-policy=no-user-gesture-required";

/// Estado de la ventana que antes vivía en el bucle de eventos.
struct Shell {
    app: Arc<server::App>,
    url: String,
    ui: Mutex<UiState>,
}

struct UiState {
    shown: bool,
    advanced: bool,
    playing: bool,
    told_tray: bool,
    tray_ok: bool,
    last_np: String,
}

/// Centra usando el tamaño pedido (la ventana puede no tener tamaño real todavía).
fn center(window: &WebviewWindow, size: (f64, f64)) {
    let monitor = window.current_monitor().ok().flatten().or_else(|| window.primary_monitor().ok().flatten());
    if let Some(m) = monitor {
        let sf = m.scale_factor();
        let (w, h) = ((size.0 * sf) as i32, (size.1 * sf) as i32);
        let ms = m.size();
        let mp = m.position();
        let x = mp.x + (ms.width as i32 - w) / 2;
        let y = mp.y + (ms.height as i32 - h) / 2;
        let _ = window.set_position(PhysicalPosition::new(x.max(mp.x), y.max(mp.y)));
    }
}

/// Aplica el modo: el simple es de tamaño fijo y no se puede maximizar.
/// Ojo: no se usa `set_resizable(false)` porque en Windows cambia el marco de una ventana
/// sin bordes y aparece un borde oscuro; el tamaño se fija con mínimo = máximo.
fn apply_mode(window: &WebviewWindow, advanced: bool, recenter: bool) {
    if advanced {
        let _ = window.set_max_size(None::<Size>);
        let _ = window.set_min_size(Some(LogicalSize::new(ADVANCED_MIN.0, ADVANCED_MIN.1)));
        let _ = window.set_size(LogicalSize::new(ADVANCED.0, ADVANCED.1));
        let _ = window.set_maximizable(true);
    } else {
        if window.is_maximized().unwrap_or(false) {
            let _ = window.unmaximize();
        }
        let s = LogicalSize::new(SIMPLE.0, SIMPLE.1);
        let _ = window.set_min_size(Some(s));
        let _ = window.set_max_size(Some(s));
        let _ = window.set_size(s);
        let _ = window.set_maximizable(false);
    }
    if recenter {
        center(window, if advanced { ADVANCED } else { SIMPLE });
    }
}

/// Windows 11: esquinas redondeadas nativas y borde fino del color de la app.
#[cfg(windows)]
fn round_corners(window: &WebviewWindow) {
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    };
    let Ok(hwnd) = window.hwnd() else { return };
    let pref = DWMWCP_ROUND;
    let border: u32 = 0x002E_2228; // COLORREF 0x00BBGGRR -> rgb(40,34,46)
    unsafe {
        DwmSetWindowAttribute(
            hwnd.0 as _,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &pref as *const _ as *const core::ffi::c_void,
            std::mem::size_of_val(&pref) as u32,
        );
        DwmSetWindowAttribute(hwnd.0 as _, DWMWA_BORDER_COLOR as u32, &border as *const _ as *const core::ffi::c_void, 4);
    }
}
#[cfg(not(windows))]
fn round_corners(_: &WebviewWindow) {}

fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
}

fn show_main(app: &AppHandle) {
    if let Some(w) = main_window(app) {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Primera vez que la interfaz pinta: se muestra la ventana (sin parpadeo).
fn first_show(app: &AppHandle) {
    let shell = app.state::<Shell>();
    let mut ui = shell.ui.lock().unwrap();
    if !ui.shown {
        ui.shown = true;
        if let Some(w) = main_window(app) {
            let _ = w.show();
            let _ = w.set_focus();
        }
    }
}

/// Orden para el reproductor de la ventana principal (toggle, next, prev, like, seek:x).
fn send_cmd(app: &AppHandle, c: &str) {
    let arg = serde_json::to_string(c).unwrap_or_default();
    if let Some(w) = main_window(app) {
        let _ = w.eval(format!("window.__cmd && window.__cmd({arg})"));
    }
}

/// Al cerrar, detener descargas en curso para no dejar procesos huérfanos.
fn shutdown(app: &server::App) {
    #[cfg(windows)]
    tray::remove();
    app.music.shutdown();
    let pids: Vec<u32> = app.jobs.lock().unwrap().list.iter().filter_map(|j| j.pid).collect();
    for pid in pids {
        util::kill_tree(pid);
    }
}

fn quit(app: &AppHandle) {
    shutdown(&app.state::<Shell>().app);
    app.exit(0);
}

/// Cerrar: con música sonando (o si así está configurado) se esconde en la bandeja.
fn on_close(app: &AppHandle) {
    let shell = app.state::<Shell>();
    let mode = shell.app.cfg.lock().unwrap().tray.clone();
    let hide = {
        let ui = shell.ui.lock().unwrap();
        ui.tray_ok && (mode == "always" || (mode == "playing" && ui.playing))
    };
    if hide {
        if let Some(w) = main_window(app) {
            let _ = w.hide();
        }
        let first = {
            let mut ui = shell.ui.lock().unwrap();
            !std::mem::replace(&mut ui.told_tray, true)
        };
        #[cfg(windows)]
        if first {
            tray::notify("ONX sigue en la bandeja", "La música continúa. Haz clic en el ícono de ONX junto al reloj para volver.");
        }
        #[cfg(not(windows))]
        let _ = first;
    } else {
        quit(app);
    }
}

fn set_mode(app: &AppHandle, adv: bool) {
    let Some(window) = main_window(app) else { return };
    let shell = app.state::<Shell>();
    {
        let mut ui = shell.ui.lock().unwrap();
        if adv == ui.advanced {
            return;
        }
        ui.advanced = adv;
    }
    let was_max = window.is_maximized().unwrap_or(false);
    apply_mode(&window, adv, true);
    if was_max {
        // Tras salir de maximizado, el sistema restaura el tamaño viejo: se reaplica.
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(180));
            if let Some(w) = main_window(&app) {
                if app.state::<Shell>().ui.lock().unwrap().advanced == adv {
                    apply_mode(&w, adv, true);
                }
            }
        });
    }
}

fn now_playing(app: &AppHandle, js: String) {
    let shell = app.state::<Shell>();
    let v: serde_json::Value = serde_json::from_str(&js).unwrap_or_default();
    let playing = v["playing"].as_bool().unwrap_or(false);
    shell.ui.lock().unwrap().playing = playing;
    #[cfg(windows)]
    {
        let has = v["title"].is_string();
        let tip = if has {
            format!("{} {} — {}", if playing { "▶" } else { "⏸" }, v["title"].as_str().unwrap_or(""), v["artist"].as_str().unwrap_or(""))
        } else {
            "ONX".to_string()
        };
        tray::set_state(&tip, playing, has);
        let preview = if has {
            format!("{} — {}", v["title"].as_str().unwrap_or(""), v["artist"].as_str().unwrap_or(""))
        } else {
            String::new()
        };
        taskbar::set_state(playing, has, &preview);
    }
    if let Some(mini) = app.get_webview_window("mini") {
        let _ = mini.eval(format!("window.__np && window.__np({js})"));
    }
    shell.ui.lock().unwrap().last_np = js;
}

fn mini_toggle(app: &AppHandle) {
    if let Some(m) = app.get_webview_window("mini") {
        let _ = m.close();
    } else {
        open_mini(app);
    }
}

/// Crea la ventana del mini reproductor (siempre encima, abajo a la derecha).
fn open_mini(app: &AppHandle) {
    let shell = app.state::<Shell>();
    let url = shell.url.replacen("/?t=", "/mini?t=", 1);
    let Ok(parsed) = url.parse() else { return };
    #[allow(unused_mut)]
    let mut b = WebviewWindowBuilder::new(app, "mini", WebviewUrl::External(parsed))
        .title("ONX · mini reproductor")
        .decorations(false)
        .always_on_top(true)
        .inner_size(MINI.0, MINI.1)
        .min_inner_size(MINI.0, MINI.1)
        .max_inner_size(MINI.0, MINI.1)
        .theme(Some(Theme::Dark))
        .background_color(Color(20, 17, 26, 255))
        .shadow(true)
        // Nace oculta: si no, se ve un instante en la posición por defecto antes de moverse a su esquina.
        .visible(false)
        .data_directory(util::app_dir().join("webview"))
        .on_page_load(|webview, payload| {
            if let PageLoadEvent::Finished = payload.event() {
                show_mini(webview.app_handle());
            }
        });
    #[cfg(windows)]
    {
        b = b.skip_taskbar(true).additional_browser_args(BROWSER_ARGS);
    }
    let Ok(w) = b.build() else { return };
    round_corners(&w);
    if let Some(m) = w.current_monitor().ok().flatten().or_else(|| w.primary_monitor().ok().flatten()) {
        let sf = m.scale_factor();
        let (ms, mp) = (m.size(), m.position());
        let x = mp.x + ms.width as i32 - ((MINI.0 + 24.0) * sf) as i32;
        let y = mp.y + ms.height as i32 - ((MINI.1 + 72.0) * sf) as i32;
        let _ = w.set_position(PhysicalPosition::new(x, y));
    }
    // Si por algún motivo no llega el aviso de carga, mostrarla igual.
    let h = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(1500));
        show_mini(&h);
    });
}

/// Muestra el mini reproductor ya colocado y pintado.
fn show_mini(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("mini") {
        if !w.is_visible().unwrap_or(true) {
            let _ = w.show();
        }
    }
}

fn parse_direction(s: &str) -> Option<tauri_runtime::ResizeDirection> {
    use tauri_runtime::ResizeDirection;
    Some(match s {
        "n" => ResizeDirection::North,
        "s" => ResizeDirection::South,
        "e" => ResizeDirection::East,
        "w" => ResizeDirection::West,
        "ne" => ResizeDirection::NorthEast,
        "nw" => ResizeDirection::NorthWest,
        "se" => ResizeDirection::SouthEast,
        "sw" => ResizeDirection::SouthWest,
        _ => return None,
    })
}

/// Mensajes de la ventana principal.
fn handle_main(app: &AppHandle, window: &WebviewWindow, msg: &str) {
    match msg {
        "drag" => {
            let _ = window.start_dragging();
        }
        "min" => {
            let _ = window.minimize();
        }
        "max" => {
            if app.state::<Shell>().ui.lock().unwrap().advanced {
                if window.is_maximized().unwrap_or(false) {
                    let _ = window.unmaximize();
                } else {
                    let _ = window.maximize();
                }
            }
        }
        "close" => on_close(app),
        "ready" => first_show(app),
        "mode:advanced" => set_mode(app, true),
        "mode:simple" => set_mode(app, false),
        "mini:toggle" => mini_toggle(app),
        // Video a pantalla completa: la ventana cubre todo el monitor (también la barra de tareas).
        "fs:1" => {
            let _ = window.set_fullscreen(true);
        }
        "fs:0" => {
            let _ = window.set_fullscreen(false);
        }
        r if r.starts_with("np:") => now_playing(app, r[3..].to_string()),
        r if r.starts_with("cmd:") => send_cmd(app, &r[4..]),
        r if r.starts_with("resize:") => {
            let adv = app.state::<Shell>().ui.lock().unwrap().advanced;
            if adv && !window.is_maximized().unwrap_or(false) {
                if let Some(d) = parse_direction(&r[7..]) {
                    if let Some(w) = app.get_window("main") {
                        let _ = w.start_resize_dragging(d);
                    }
                }
            }
        }
        _ => {}
    }
}

/// Mensajes de la ventana del mini reproductor.
fn handle_mini(app: &AppHandle, window: &WebviewWindow, msg: &str) {
    match msg {
        "drag" => {
            let _ = window.start_dragging();
        }
        "close" => {
            let _ = window.close();
        }
        "ready" => {
            let last = app.state::<Shell>().ui.lock().unwrap().last_np.clone();
            let _ = window.eval(format!("window.__np && window.__np({last})"));
        }
        "show" => show_main(app),
        r if r.starts_with("cmd:") => send_cmd(app, &r[4..]),
        _ => {}
    }
}

/// Único comando de Tauri: la interfaz manda aquí los mismos mensajes de texto que antes iban
/// por `window.ipc.postMessage`.
// sync a propósito: en Windows, crear ventanas (mini reproductor) desde un comando síncrono bloquea Tauri.
#[tauri::command]
async fn ipc(window: WebviewWindow, msg: String) {
    if cfg!(debug_assertions) && std::env::var_os("ONX_DEBUG_IPC").is_some() {
        eprintln!("[ipc] {} <- {}", window.label(), msg);
    }
    let app = window.app_handle().clone();
    if window.label() == "mini" {
        handle_mini(&app, &window, &msg);
    } else {
        handle_main(&app, &window, &msg);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let (app, url) = server::start();

    // Modo de prueba: solo servidor (para depurar la interfaz en un navegador).
    if std::env::args().any(|a| a == "--server-only") {
        println!("{url}");
        loop {
            std::thread::park();
        }
    }

    let advanced = app.cfg.lock().unwrap().mode == "advanced";
    let shell = Shell {
        app: app.clone(),
        url: url.clone(),
        ui: Mutex::new(UiState {
            shown: cfg!(target_os = "linux"),
            advanced,
            playing: false,
            told_tray: false,
            tray_ok: false,
            last_np: String::from("{\"none\":true}"),
        }),
    };

    let result = tauri::Builder::default()
        .manage(shell)
        .invoke_handler(tauri::generate_handler![ipc])
        .setup(move |tauri_app| {
            let handle = tauri_app.handle().clone();
            let size = if advanced { ADVANCED } else { SIMPLE };
            let parsed = url.parse().expect("URL local no válida");

            #[allow(unused_mut)]
            let mut b = WebviewWindowBuilder::new(&handle, "main", WebviewUrl::External(parsed))
                .title("ONX")
                .decorations(false) // sin barra de Windows: los botones están en la interfaz
                // Windows: se muestra cuando la interfaz ya pintó la pantalla de carga (sin parpadeo).
                // Linux (WebKitGTK) necesita la ventana visible para dibujar.
                .visible(cfg!(target_os = "linux"))
                .inner_size(size.0, size.1)
                .theme(Some(Theme::Dark))
                .background_color(Color(12, 11, 17, 255))
                .shadow(true)
                .data_directory(util::app_dir().join("webview"))
                // Deja que la página reciba los links arrastrados.
                .disable_drag_drop_handler()
                .on_page_load(|webview, payload| {
                    if let PageLoadEvent::Finished = payload.event() {
                        first_show(webview.app_handle());
                    }
                });
            #[cfg(windows)]
            {
                b = b.additional_browser_args(BROWSER_ARGS);
            }
            #[cfg(debug_assertions)]
            {
                b = b.devtools(true);
            }
            let window = match b.build() {
                Ok(w) => w,
                Err(e) => {
                    rfd::MessageDialog::new()
                        .set_level(rfd::MessageLevel::Error)
                        .set_title("ONX")
                        .set_description(format!(
                            "No se pudo crear la ventana.\n\nInstala «Microsoft Edge WebView2 Runtime»:\nhttps://go.microsoft.com/fwlink/p/?LinkId=2124703\n\nDetalle: {e}"
                        ))
                        .show();
                    std::process::exit(1);
                }
            };
            apply_mode(&window, advanced, true);
            round_corners(&window);

            // Si por algún motivo no llega el aviso de carga, mostrar igual.
            let h = handle.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(2500));
                first_show(&h);
            });

            // Ícono en la bandeja (Windows)
            #[cfg(windows)]
            {
                let h = handle.clone();
                let ok = tray::init(move |a| match a {
                    tray::TrayAction::Show => show_main(&h),
                    tray::TrayAction::Toggle => send_cmd(&h, "toggle"),
                    tray::TrayAction::Next => send_cmd(&h, "next"),
                    tray::TrayAction::Prev => send_cmd(&h, "prev"),
                    tray::TrayAction::Mini => mini_toggle(&h),
                    tray::TrayAction::Quit => quit(&h),
                });
                handle.state::<Shell>().ui.lock().unwrap().tray_ok = ok;

                // Botones anterior / play-pausa / siguiente en la vista previa de la barra de tareas
                if let Ok(hwnd) = window.hwnd() {
                    let h = handle.clone();
                    taskbar::init(hwnd.0 as isize, move |a| {
                        send_cmd(
                            &h,
                            match a {
                                taskbar::ThumbAction::Prev => "prev",
                                taskbar::ThumbAction::Toggle => "toggle",
                                taskbar::ThumbAction::Next => "next",
                            },
                        )
                    });
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::Resized(_) if window.label() == "main" => {
                if let Some(w) = window.app_handle().get_webview_window("main") {
                    let _ = w.eval(format!("window.__winState && window.__winState({})", w.is_maximized().unwrap_or(false)));
                }
            }
            // La ventana principal no se cierra sola: decide `on_close` (bandeja o salir).
            WindowEvent::CloseRequested { api, .. } if window.label() == "main" => {
                api.prevent_close();
                on_close(window.app_handle());
            }
            _ => {}
        })
        .run(tauri::generate_context!());

    if let Err(e) = result {
        eprintln!("ONX: error de Tauri: {e}");
    }
}
