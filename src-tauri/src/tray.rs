#![allow(unsafe_op_in_unsafe_fn)]
//! Ícono en la bandeja del sistema (Windows), hecho directamente con la API de Win32.
//! Clic izquierdo: mostrar ONX. Clic derecho: menú con controles de música.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, GetCursorPos, GetSystemMetrics, LoadIconW,
    LoadImageW, PostMessageW, RegisterClassW, SetForegroundWindow, TrackPopupMenu, HICON, IDI_APPLICATION, IMAGE_ICON,
    LR_DEFAULTCOLOR, MF_SEPARATOR, MF_STRING, SM_CXSMICON, SM_CYSMICON, TPM_BOTTOMALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    WM_APP, WM_CONTEXTMENU, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSW,
};

#[derive(Debug, Clone, Copy)]
pub enum TrayAction {
    Show,
    Toggle,
    Next,
    Prev,
    Mini,
    Quit,
}

const WM_TRAY: u32 = WM_APP + 1;
static SINK: OnceLock<Mutex<Box<dyn Fn(TrayAction) + Send>>> = OnceLock::new();
static HWND_: AtomicIsize = AtomicIsize::new(0);
static PLAYING: AtomicBool = AtomicBool::new(false);
static HAS_TRACK: AtomicBool = AtomicBool::new(false);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
fn copy_wide(dst: &mut [u16], s: &str) {
    let v: Vec<u16> = s.encode_utf16().take(dst.len() - 1).collect();
    dst[..v.len()].copy_from_slice(&v);
    dst[v.len()] = 0;
}

fn emit(a: TrayAction) {
    if let Some(s) = SINK.get() {
        (s.lock().unwrap())(a);
    }
}

unsafe fn base_nid() -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = HWND_.load(Ordering::Relaxed) as HWND;
    nid.uID = 1;
    nid
}

unsafe fn show_menu(h: HWND) {
    let m = CreatePopupMenu();
    if m.is_null() {
        return;
    }
    let items: Vec<(usize, Option<Vec<u16>>)> = vec![
        (1, Some(wide("Mostrar ONX"))),
        (0, None),
        (2, Some(wide(if PLAYING.load(Ordering::Relaxed) { "⏸  Pausar" } else { "▶  Reproducir" }))),
        (4, Some(wide("⏮  Anterior"))),
        (3, Some(wide("⏭  Siguiente"))),
        (0, None),
        (5, Some(wide("Mini reproductor"))),
        (0, None),
        (6, Some(wide("Salir de ONX"))),
    ];
    let has = HAS_TRACK.load(Ordering::Relaxed);
    for (id, text) in &items {
        match text {
            Some(t) => {
                // Sin música cargada, los controles quedan deshabilitados (MF_GRAYED = 1)
                let flags = if !has && (2..=5).contains(id) { MF_STRING | 1 } else { MF_STRING };
                AppendMenuW(m, flags, *id, t.as_ptr());
            }
            None => {
                AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
            }
        }
    }
    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    SetForegroundWindow(h); // necesario para que el menú se cierre al hacer clic afuera
    let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, pt.x, pt.y, 0, h, std::ptr::null());
    PostMessageW(h, WM_NULL, 0, 0);
    DestroyMenu(m);
    match cmd {
        1 => emit(TrayAction::Show),
        2 => emit(TrayAction::Toggle),
        3 => emit(TrayAction::Next),
        4 => emit(TrayAction::Prev),
        5 => emit(TrayAction::Mini),
        6 => emit(TrayAction::Quit),
        _ => {}
    }
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_TRAY {
        match (lp as u32) & 0xFFFF {
            WM_LBUTTONUP | WM_LBUTTONDBLCLK => emit(TrayAction::Show),
            WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(h),
            _ => {}
        }
        return 0;
    }
    DefWindowProcW(h, msg, wp, lp)
}

unsafe fn load_icon() -> HICON {
    let hinst = GetModuleHandleW(std::ptr::null());
    // Ícono incrustado en el .exe (recurso 1, lo pone build.rs)
    let h = LoadImageW(hinst, 1 as *const u16, IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_DEFAULTCOLOR);
    if !h.is_null() {
        return h as HICON;
    }
    LoadIconW(std::ptr::null_mut(), IDI_APPLICATION)
}

/// Crea el ícono. `sink` recibe las acciones (se llama en el hilo de la interfaz).
pub fn init(sink: impl Fn(TrayAction) + Send + 'static) -> bool {
    let _ = SINK.set(Mutex::new(Box::new(sink)));
    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let cls = wide("ONXTrayWindow");
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = hinst;
        wc.lpszClassName = cls.as_ptr();
        RegisterClassW(&wc);
        // Ventana oculta normal (no "message-only"): así el menú contextual se comporta bien.
        let h = CreateWindowExW(0, cls.as_ptr(), cls.as_ptr(), 0, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), hinst, std::ptr::null());
        if h.is_null() {
            return false;
        }
        HWND_.store(h as isize, Ordering::Relaxed);
        let mut nid = base_nid();
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = load_icon();
        copy_wide(&mut nid.szTip, "ONX");
        Shell_NotifyIconW(NIM_ADD, &nid) != 0
    }
}

pub fn set_state(tooltip: &str, playing: bool, has_track: bool) {
    PLAYING.store(playing, Ordering::Relaxed);
    HAS_TRACK.store(has_track, Ordering::Relaxed);
    if HWND_.load(Ordering::Relaxed) == 0 {
        return;
    }
    unsafe {
        let mut nid = base_nid();
        nid.uFlags = NIF_TIP;
        copy_wide(&mut nid.szTip, tooltip);
        Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
}

/// Globo de aviso junto a la bandeja.
pub fn notify(title: &str, text: &str) {
    if HWND_.load(Ordering::Relaxed) == 0 {
        return;
    }
    unsafe {
        let mut nid = base_nid();
        nid.uFlags = NIF_INFO;
        nid.dwInfoFlags = NIIF_INFO;
        copy_wide(&mut nid.szInfoTitle, title);
        copy_wide(&mut nid.szInfo, text);
        Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
}

pub fn remove() {
    if HWND_.load(Ordering::Relaxed) == 0 {
        return;
    }
    unsafe {
        let nid = base_nid();
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}
