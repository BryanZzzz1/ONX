// En Windows (release) no mostrar ventana de consola.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod login;
mod music;
mod server;
#[cfg(windows)]
mod taskbar;
#[cfg(windows)]
mod tray;
mod util;
mod ytdlp;

use tao::dpi::{LogicalSize, PhysicalPosition};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::{Fullscreen, Icon, ResizeDirection, Theme, Window, WindowBuilder};
use wry::{PageLoadEvent, WebContext, WebViewBuilder};

/// Tamaños de cada modo.
const SIMPLE: (f64, f64) = (880.0, 640.0);
const ADVANCED: (f64, f64) = (1240.0, 800.0);
const ADVANCED_MIN: (f64, f64) = (980.0, 660.0);

/// Órdenes que la interfaz manda a la ventana (vía `window.ipc.postMessage`).
#[derive(Debug)]
enum UserEvent {
    Show,
    Drag,
    Minimize,
    ToggleMaximize,
    Close,
    Mode(bool), // true = avanzado
    Fullscreen(bool),
    /// Reaplica el tamaño del modo (tras salir de maximizado, el sistema restaura el tamaño viejo).
    ReapplyMode(bool),
    Resize(ResizeDirection),
    /// Estado de la música (JSON) enviado por la interfaz principal
    NowPlaying(String),
    /// Orden para el reproductor de la ventana principal (toggle, next, prev, like, seek:x)
    Cmd(String),
    MiniToggle,
    MiniDrag,
    MiniClose,
    MiniReady,
    ShowMain,
    #[cfg_attr(not(windows), allow(dead_code))]
    Quit,
}

fn icon() -> Option<Icon> {
    Icon::from_rgba(include_bytes!("../assets/icon64.rgba").to_vec(), 64, 64).ok()
}

/// Centra usando el tamaño pedido (la ventana puede no tener tamaño real todavía).
fn center(window: &Window, size: (f64, f64)) {
    if let Some(m) = window.current_monitor().or_else(|| window.primary_monitor()) {
        let sf = m.scale_factor();
        let (w, h) = ((size.0 * sf) as i32, (size.1 * sf) as i32);
        let ms = m.size();
        let mp = m.position();
        let x = mp.x + (ms.width as i32 - w) / 2;
        let y = mp.y + (ms.height as i32 - h) / 2;
        window.set_outer_position(PhysicalPosition::new(x.max(mp.x), y.max(mp.y)));
    }
}

/// Aplica el modo: el simple es de tamaño fijo y no se puede maximizar.
/// Ojo: no se usa `set_resizable(false)` porque en Windows cambia el marco de una ventana
/// sin bordes y aparece un borde oscuro; el tamaño se fija con mínimo = máximo.
fn apply_mode(window: &Window, advanced: bool, recenter: bool) {
    if advanced {
        window.set_max_inner_size(None::<LogicalSize<f64>>);
        window.set_min_inner_size(Some(LogicalSize::new(ADVANCED_MIN.0, ADVANCED_MIN.1)));
        window.set_inner_size(LogicalSize::new(ADVANCED.0, ADVANCED.1));
        window.set_maximizable(true);
    } else {
        if window.is_maximized() {
            window.set_maximized(false);
        }
        let s = LogicalSize::new(SIMPLE.0, SIMPLE.1);
        window.set_min_inner_size(Some(s));
        window.set_max_inner_size(Some(s));
        window.set_inner_size(s);
        window.set_maximizable(false);
    }
    if recenter {
        center(window, if advanced { ADVANCED } else { SIMPLE });
    }
}

/// Windows 11: esquinas redondeadas nativas y borde fino del color de la app.
#[cfg(windows)]
fn round_corners(window: &Window) {
    use tao::platform::windows::WindowExtWindows;
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    };
    let pref = DWMWCP_ROUND;
    let border: u32 = 0x002E_2228; // COLORREF 0x00BBGGRR -> rgb(40,34,46)
    unsafe {
        DwmSetWindowAttribute(
            window.hwnd() as _,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &pref as *const _ as *const core::ffi::c_void,
            std::mem::size_of_val(&pref) as u32,
        );
        DwmSetWindowAttribute(
            window.hwnd() as _,
            DWMWA_BORDER_COLOR as u32,
            &border as *const _ as *const core::ffi::c_void,
            4,
        );
    }
}
#[cfg(not(windows))]
fn round_corners(_: &Window) {}

fn parse_ipc(msg: &str) -> Option<UserEvent> {
    Some(match msg {
        "drag" => UserEvent::Drag,
        "min" => UserEvent::Minimize,
        "max" => UserEvent::ToggleMaximize,
        "close" => UserEvent::Close,
        "ready" => UserEvent::Show,
        "mode:advanced" => UserEvent::Mode(true),
        "mode:simple" => UserEvent::Mode(false),
        "mini:toggle" => UserEvent::MiniToggle,
        "fs:1" => UserEvent::Fullscreen(true),
        "fs:0" => UserEvent::Fullscreen(false),
        r if r.starts_with("np:") => UserEvent::NowPlaying(r[3..].to_string()),
        r if r.starts_with("cmd:") => UserEvent::Cmd(r[4..].to_string()),
        r if r.starts_with("resize:") => UserEvent::Resize(match &r[7..] {
            "n" => ResizeDirection::North,
            "s" => ResizeDirection::South,
            "e" => ResizeDirection::East,
            "w" => ResizeDirection::West,
            "ne" => ResizeDirection::NorthEast,
            "nw" => ResizeDirection::NorthWest,
            "se" => ResizeDirection::SouthEast,
            "sw" => ResizeDirection::SouthWest,
            _ => return None,
        }),
        _ => return None,
    })
}

/// Mensajes de la ventana del mini reproductor.
fn parse_mini_ipc(msg: &str) -> Option<UserEvent> {
    Some(match msg {
        "drag" => UserEvent::MiniDrag,
        "close" => UserEvent::MiniClose,
        "ready" => UserEvent::MiniReady,
        "show" => UserEvent::ShowMain,
        r if r.starts_with("cmd:") => UserEvent::Cmd(r[4..].to_string()),
        _ => return None,
    })
}

const MINI: (f64, f64) = (380.0, 108.0);

fn build_webview<'a>(builder: WebViewBuilder<'a>, window: &'a Window) -> wry::Result<wry::WebView> {
    #[cfg(windows)]
    let builder = {
        use wry::WebViewBuilderExtWindows;
        // HardwareMediaKeyHandling: teclas multimedia + panel multimedia de Windows (con portada).
        // autoplay: la música puede arrancar desde la bandeja o el mini reproductor sin un clic en la página.
        builder.with_additional_browser_args(
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --enable-features=HardwareMediaKeyHandling --autoplay-policy=no-user-gesture-required",
        )
    };
    #[cfg(not(target_os = "linux"))]
    {
        builder.build(window)
    }
    #[cfg(target_os = "linux")]
    {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().unwrap())
    }
}

fn main() {
    let (app, url) = server::start();

    // Modo de prueba: solo servidor (para depurar la interfaz en un navegador).
    if std::env::args().any(|a| a == "--server-only") {
        println!("{url}");
        loop {
            std::thread::park();
        }
    }

    let advanced = app.cfg.lock().unwrap().mode == "advanced";
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let size = if advanced { ADVANCED } else { SIMPLE };

    #[allow(unused_mut)]
    let mut wb = WindowBuilder::new()
        .with_title("ONX")
        .with_decorations(false) // sin barra de Windows: los botones están en la interfaz
        // Windows: se muestra cuando la interfaz ya pintó la pantalla de carga (sin parpadeo).
        // Linux (WebKitGTK) necesita la ventana visible para dibujar.
        .with_visible(cfg!(target_os = "linux"))
        .with_inner_size(LogicalSize::new(size.0, size.1))
        .with_theme(Some(Theme::Dark))
        .with_window_icon(icon());
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowBuilderExtWindows;
        wb = wb.with_undecorated_shadow(true);
    }
    let window = wb.build(&event_loop).expect("no se pudo crear la ventana");
    apply_mode(&window, advanced, true);
    round_corners(&window);

    let proxy = event_loop.create_proxy();
    let p_ipc = proxy.clone();
    let p_load = proxy.clone();
    let p_fallback = proxy.clone();
    let p_mode = proxy.clone();

    let mut ctx = WebContext::new(Some(util::app_dir().join("webview")));
    let builder = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_url(&url)
        .with_background_color((12, 11, 17, 255))
        .with_devtools(cfg!(debug_assertions))
        .with_ipc_handler(move |req| {
            if let Some(ev) = parse_ipc(req.body()) {
                let _ = p_ipc.send_event(ev);
            }
        })
        .with_on_page_load_handler(move |ev, _| {
            if let PageLoadEvent::Finished = ev {
                let _ = p_load.send_event(UserEvent::Show);
            }
        })
        // Deja que la página reciba los links arrastrados.
        .with_drag_drop_handler(|_| false);

    let built = build_webview(builder, &window);
    let webview = match built {
        Ok(w) => w,
        Err(e) => {
            rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Error)
                .set_title("ONX")
                .set_description(format!(
                    "No se pudo crear la ventana.\n\nInstala «Microsoft Edge WebView2 Runtime»:\nhttps://go.microsoft.com/fwlink/p/?LinkId=2124703\n\nDetalle: {e}"
                ))
                .show();
            return;
        }
    };

    // Si por algún motivo no llega el aviso de carga, mostrar igual.
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(2500));
        let _ = p_fallback.send_event(UserEvent::Show);
    });

    // Ícono en la bandeja (Windows)
    #[cfg(windows)]
    let tray_ok = {
        let p = proxy.clone();
        tray::init(move |a| {
            let _ = p.send_event(match a {
                tray::TrayAction::Show => UserEvent::ShowMain,
                tray::TrayAction::Toggle => UserEvent::Cmd("toggle".into()),
                tray::TrayAction::Next => UserEvent::Cmd("next".into()),
                tray::TrayAction::Prev => UserEvent::Cmd("prev".into()),
                tray::TrayAction::Mini => UserEvent::MiniToggle,
                tray::TrayAction::Quit => UserEvent::Quit,
            });
        })
    };
    #[cfg(not(windows))]
    let tray_ok = false;

    // Botones anterior / play-pausa / siguiente en la vista previa de la barra de tareas
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowExtWindows;
        let p = proxy.clone();
        taskbar::init(window.hwnd() as isize, move |a| {
            let _ = p.send_event(UserEvent::Cmd(
                match a {
                    taskbar::ThumbAction::Prev => "prev",
                    taskbar::ThumbAction::Toggle => "toggle",
                    taskbar::ThumbAction::Next => "next",
                }
                .into(),
            ));
        });
    }

    let mini_url = url.replacen("/?t=", "/mini?t=", 1);
    let mut mini: Option<(Window, wry::WebView)> = None;
    let mut last_np = String::from("{\"none\":true}");
    let mut playing = false;
    let mut told_tray = false;

    let mut shown = cfg!(target_os = "linux");
    let mut is_advanced = advanced;
    event_loop.run(move |event, target, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(ev) => match ev {
                UserEvent::Show => {
                    if !shown {
                        shown = true;
                        window.set_visible(true);
                        window.set_focus();
                    }
                }
                UserEvent::Drag => {
                    let _ = window.drag_window();
                }
                UserEvent::Minimize => window.set_minimized(true),
                // Video a pantalla completa: la ventana cubre todo el monitor (también la barra de tareas).
                UserEvent::Fullscreen(on) => {
                    if on {
                        window.set_fullscreen(Some(Fullscreen::Borderless(window.current_monitor())));
                    } else {
                        window.set_fullscreen(None);
                    }
                }
                UserEvent::ToggleMaximize => {
                    if is_advanced {
                        window.set_maximized(!window.is_maximized());
                    }
                }
                UserEvent::Close => {
                    // Con música sonando (o si así está configurado) se esconde en la bandeja.
                    let mode = app.cfg.lock().unwrap().tray.clone();
                    if tray_ok && (mode == "always" || (mode == "playing" && playing)) {
                        window.set_visible(false);
                        if !told_tray {
                            told_tray = true;
                            #[cfg(windows)]
                            tray::notify("ONX sigue en la bandeja", "La música continúa. Haz clic en el ícono de ONX junto al reloj para volver.");
                        }
                    } else {
                        shutdown(&app);
                        *control_flow = ControlFlow::Exit;
                    }
                }
                UserEvent::Quit => {
                    shutdown(&app);
                    *control_flow = ControlFlow::Exit;
                }
                UserEvent::ShowMain => {
                    window.set_visible(true);
                    window.set_minimized(false);
                    window.set_focus();
                }
                UserEvent::NowPlaying(js) => {
                    let v: serde_json::Value = serde_json::from_str(&js).unwrap_or_default();
                    playing = v["playing"].as_bool().unwrap_or(false);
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
                    if let Some((_, mv)) = &mini {
                        let _ = mv.evaluate_script(&format!("window.__np && window.__np({js})"));
                    }
                    last_np = js;
                }
                UserEvent::Cmd(c) => {
                    let arg = serde_json::to_string(&c).unwrap_or_default();
                    let _ = webview.evaluate_script(&format!("window.__cmd && window.__cmd({arg})"));
                }
                UserEvent::MiniToggle => {
                    if mini.is_some() {
                        mini = None;
                    } else {
                        mini = open_mini(target, &mut ctx, &mini_url, &proxy);
                    }
                }
                UserEvent::MiniClose => mini = None,
                UserEvent::MiniDrag => {
                    if let Some((w, _)) = &mini {
                        let _ = w.drag_window();
                    }
                }
                UserEvent::MiniReady => {
                    if let Some((_, mv)) = &mini {
                        let _ = mv.evaluate_script(&format!("window.__np && window.__np({last_np})"));
                    }
                }
                UserEvent::Mode(adv) => {
                    if adv != is_advanced {
                        is_advanced = adv;
                        let was_max = window.is_maximized();
                        apply_mode(&window, adv, true);
                        if was_max {
                            let p = p_mode.clone();
                            std::thread::spawn(move || {
                                std::thread::sleep(std::time::Duration::from_millis(180));
                                let _ = p.send_event(UserEvent::ReapplyMode(adv));
                            });
                        }
                    }
                }
                UserEvent::ReapplyMode(adv) => {
                    if adv == is_advanced {
                        apply_mode(&window, adv, true);
                    }
                }
                UserEvent::Resize(dir) => {
                    if is_advanced && !window.is_maximized() {
                        let _ = window.drag_resize_window(dir);
                    }
                }
            },
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } => {
                let _ = webview.evaluate_script(&format!(
                    "window.__winState && window.__winState({})",
                    window.is_maximized()
                ));
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, window_id, .. } => {
                if mini.as_ref().map(|(w, _)| w.id() == window_id).unwrap_or(false) {
                    mini = None;
                } else {
                    let _ = proxy.send_event(UserEvent::Close);
                }
            }
            _ => {}
        }
    });
}

/// Crea la ventana del mini reproductor (siempre encima, abajo a la derecha).
fn open_mini(
    target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
    ctx: &mut WebContext,
    url: &str,
    proxy: &tao::event_loop::EventLoopProxy<UserEvent>,
) -> Option<(Window, wry::WebView)> {
    #[allow(unused_mut)]
    let mut wb = WindowBuilder::new()
        .with_title("ONX · mini reproductor")
        .with_decorations(false)
        .with_always_on_top(true)
        .with_inner_size(LogicalSize::new(MINI.0, MINI.1))
        .with_min_inner_size(LogicalSize::new(MINI.0, MINI.1))
        .with_max_inner_size(LogicalSize::new(MINI.0, MINI.1))
        .with_theme(Some(Theme::Dark))
        .with_window_icon(icon());
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowBuilderExtWindows;
        wb = wb.with_undecorated_shadow(true).with_skip_taskbar(true);
    }
    let w = wb.build(target).ok()?;
    round_corners(&w);
    if let Some(m) = w.current_monitor().or_else(|| w.primary_monitor()) {
        let sf = m.scale_factor();
        let (ms, mp) = (m.size(), m.position());
        let x = mp.x + ms.width as i32 - ((MINI.0 + 24.0) * sf) as i32;
        let y = mp.y + ms.height as i32 - ((MINI.1 + 72.0) * sf) as i32;
        w.set_outer_position(PhysicalPosition::new(x, y));
    }
    let p = proxy.clone();
    let b = WebViewBuilder::new_with_web_context(ctx)
        .with_url(url)
        .with_background_color((20, 17, 26, 255))
        .with_ipc_handler(move |req| {
            if let Some(ev) = parse_mini_ipc(req.body()) {
                let _ = p.send_event(ev);
            }
        });
    let v = build_webview(b, &w).ok()?;
    Some((w, v))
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
