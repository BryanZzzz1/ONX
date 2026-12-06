#![allow(unsafe_op_in_unsafe_fn)]
//! Botones en la vista previa de la barra de tareas de Windows (anterior / play-pausa / siguiente),
//! con ITaskbarList3::ThumbBarAddButtons. Los clics llegan como WM_COMMAND a la ventana principal.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use windows_sys::core::{GUID, HRESULT, PCWSTR};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::UI::Shell::{
    DefSubclassProc, SetWindowSubclass, THBF_DISABLED, THBF_ENABLED, THBN_CLICKED, THB_FLAGS, THB_ICON, THB_TOOLTIP, THUMBBUTTON,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, GetSystemMetrics, RegisterWindowMessageW, HICON, ICONINFO, SM_CXSMICON, WM_COMMAND,
};

#[derive(Debug, Clone, Copy)]
pub enum ThumbAction {
    Prev,
    Toggle,
    Next,
}

const CLSID_TASKBAR_LIST: GUID = GUID::from_u128(0x56FDF344_FD6D_11d0_958A_006097C9A090);
const IID_ITASKBAR_LIST3: GUID = GUID::from_u128(0xEA1AFB91_9E28_4B86_90E9_9E9F8A5EEFAF);

static SINK: OnceLock<Mutex<Box<dyn Fn(ThumbAction) + Send>>> = OnceLock::new();
static TB: AtomicIsize = AtomicIsize::new(0); // puntero a ITaskbarList3
static HWND_: AtomicIsize = AtomicIsize::new(0);
static MSG_CREATED: AtomicU32 = AtomicU32::new(0);
static ADDED: AtomicBool = AtomicBool::new(false);
static PLAYING: AtomicBool = AtomicBool::new(false);
static HAS: AtomicBool = AtomicBool::new(false);
static ICONS: OnceLock<[isize; 4]> = OnceLock::new(); // prev, play, pause, next
static LAST_TIP: Mutex<String> = Mutex::new(String::new());

// Índices en la tabla virtual de ITaskbarList3
const VT_HRINIT: usize = 3;
const VT_THUMB_ADD: usize = 15;
const VT_THUMB_UPDATE: usize = 16;
const VT_THUMB_TOOLTIP: usize = 19;

unsafe fn vfn(obj: *mut c_void, idx: usize) -> *const c_void {
    let vtbl = *(obj as *const *const *const c_void);
    *vtbl.add(idx)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Dibuja un ícono blanco (con bordes suavizados) a partir de una función de cobertura.
unsafe fn make_icon(size: i32, inside: impl Fn(f32, f32) -> bool) -> HICON {
    let n = size as usize;
    let mut px = vec![0u8; n * n * 4];
    let ss = 4; // supermuestreo 4x4
    for y in 0..n {
        for x in 0..n {
            let mut hit = 0;
            for sy in 0..ss {
                for sx in 0..ss {
                    let fx = (x as f32 + (sx as f32 + 0.5) / ss as f32) / n as f32;
                    let fy = (y as f32 + (sy as f32 + 0.5) / ss as f32) / n as f32;
                    if inside(fx, fy) {
                        hit += 1;
                    }
                }
            }
            let a = (hit * 255 / (ss * ss)) as u8;
            let i = (y * n + x) * 4;
            // BGRA premultiplicado (blanco * alfa)
            px[i] = a;
            px[i + 1] = a;
            px[i + 2] = a;
            px[i + 3] = a;
        }
    }
    let color = CreateBitmap(size, size, 1, 32, px.as_ptr() as *const c_void);
    // Bitmap monocromo: cada fila va alineada a 16 bits
    let mask_bits = vec![0u8; n.div_ceil(16) * 2 * n];
    let mask = CreateBitmap(size, size, 1, 1, mask_bits.as_ptr() as *const c_void);
    let info = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
    let icon = CreateIconIndirect(&info);
    DeleteObject(color as _);
    DeleteObject(mask as _);
    icon
}

fn tri(px: f32, py: f32, a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let s = |p: (f32, f32), q: (f32, f32), r: (f32, f32)| (p.0 - r.0) * (q.1 - r.1) - (q.0 - r.0) * (p.1 - r.1);
    let p = (px, py);
    let (d1, d2, d3) = (s(p, a, b), s(p, b, c), s(p, c, a));
    !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
}

unsafe fn icons() -> [isize; 4] {
    *ICONS.get_or_init(|| {
        let sz = GetSystemMetrics(SM_CXSMICON).max(16);
        let prev = make_icon(sz, |x, y| (x > 0.18 && x < 0.30 && y > 0.2 && y < 0.8) || tri(x, y, (0.82, 0.2), (0.82, 0.8), (0.32, 0.5)));
        let play = make_icon(sz, |x, y| tri(x, y, (0.28, 0.16), (0.28, 0.84), (0.84, 0.5)));
        let pause = make_icon(sz, |x, y| y > 0.18 && y < 0.82 && ((x > 0.24 && x < 0.42) || (x > 0.58 && x < 0.76)));
        let next = make_icon(sz, |x, y| (x > 0.70 && x < 0.82 && y > 0.2 && y < 0.8) || tri(x, y, (0.18, 0.2), (0.18, 0.8), (0.68, 0.5)));
        [prev as isize, play as isize, pause as isize, next as isize]
    })
}

unsafe fn buttons() -> [THUMBBUTTON; 3] {
    let ic = icons();
    let playing = PLAYING.load(Ordering::Relaxed);
    let flags = if HAS.load(Ordering::Relaxed) { THBF_ENABLED } else { THBF_DISABLED };
    let mk = |id: u32, icon: isize, tip: &str| {
        let mut b: THUMBBUTTON = std::mem::zeroed();
        b.dwMask = THB_ICON | THB_TOOLTIP | THB_FLAGS;
        b.iId = id;
        b.hIcon = icon as HICON;
        b.dwFlags = flags;
        let w: Vec<u16> = tip.encode_utf16().take(259).collect();
        b.szTip[..w.len()].copy_from_slice(&w);
        b
    };
    [
        mk(1, ic[0], "Anterior"),
        if playing { mk(2, ic[2], "Pausar") } else { mk(2, ic[1], "Reproducir") },
        mk(3, ic[3], "Siguiente"),
    ]
}

unsafe fn add_buttons() {
    let tb = TB.load(Ordering::Relaxed) as *mut c_void;
    let h = HWND_.load(Ordering::Relaxed) as HWND;
    if tb.is_null() || h.is_null() {
        return;
    }
    let b = buttons();
    let f: unsafe extern "system" fn(*mut c_void, HWND, u32, *const THUMBBUTTON) -> HRESULT = std::mem::transmute(vfn(tb, VT_THUMB_ADD));
    if f(tb, h, 3, b.as_ptr()) >= 0 {
        ADDED.store(true, Ordering::Relaxed);
    }
}

unsafe fn update_buttons() {
    let tb = TB.load(Ordering::Relaxed) as *mut c_void;
    let h = HWND_.load(Ordering::Relaxed) as HWND;
    if tb.is_null() || h.is_null() || !ADDED.load(Ordering::Relaxed) {
        return;
    }
    let b = buttons();
    let f: unsafe extern "system" fn(*mut c_void, HWND, u32, *const THUMBBUTTON) -> HRESULT = std::mem::transmute(vfn(tb, VT_THUMB_UPDATE));
    f(tb, h, 3, b.as_ptr());
}

unsafe extern "system" fn subclass(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    let created = MSG_CREATED.load(Ordering::Relaxed);
    if created != 0 && msg == created {
        // La barra de tareas creó (o recreó) el botón de la app: agregar los controles
        ADDED.store(false, Ordering::Relaxed);
        add_buttons();
    } else if msg == WM_COMMAND && ((wp >> 16) & 0xFFFF) as u32 == THBN_CLICKED {
        let a = match (wp & 0xFFFF) as u32 {
            1 => Some(ThumbAction::Prev),
            2 => Some(ThumbAction::Toggle),
            3 => Some(ThumbAction::Next),
            _ => None,
        };
        if let (Some(a), Some(s)) = (a, SINK.get()) {
            (s.lock().unwrap())(a);
            return 0;
        }
    }
    DefSubclassProc(h, msg, wp, lp)
}

/// Prepara los botones para la ventana `hwnd`. Debe llamarse antes de mostrarla.
pub fn init(hwnd: isize, sink: impl Fn(ThumbAction) + Send + 'static) {
    let _ = SINK.set(Mutex::new(Box::new(sink)));
    unsafe {
        HWND_.store(hwnd, Ordering::Relaxed);
        MSG_CREATED.store(RegisterWindowMessageW(wide("TaskbarButtonCreated").as_ptr()), Ordering::Relaxed);
        let _ = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let mut tb: *mut c_void = std::ptr::null_mut();
        if CoCreateInstance(&CLSID_TASKBAR_LIST, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID_ITASKBAR_LIST3, &mut tb) >= 0 && !tb.is_null() {
            let init: unsafe extern "system" fn(*mut c_void) -> HRESULT = std::mem::transmute(vfn(tb, VT_HRINIT));
            init(tb);
            TB.store(tb as isize, Ordering::Relaxed);
        }
        SetWindowSubclass(hwnd as HWND, Some(subclass), 0x5956_4400, 0);
    }
}

/// Actualiza el botón de play/pausa y el texto de la vista previa.
pub fn set_state(playing: bool, has_track: bool, tooltip: &str) {
    let changed = PLAYING.swap(playing, Ordering::Relaxed) != playing || HAS.swap(has_track, Ordering::Relaxed) != has_track;
    unsafe {
        if changed {
            update_buttons();
        }
        {
            let mut last = LAST_TIP.lock().unwrap();
            if *last == tooltip {
                return;
            }
            *last = tooltip.to_string();
        }
        let tb = TB.load(Ordering::Relaxed) as *mut c_void;
        let h = HWND_.load(Ordering::Relaxed) as HWND;
        if !tb.is_null() && !h.is_null() {
            let f: unsafe extern "system" fn(*mut c_void, HWND, PCWSTR) -> HRESULT = std::mem::transmute(vfn(tb, VT_THUMB_TOOLTIP));
            let w = wide(tooltip);
            f(tb, h, w.as_ptr());
        }
    }
}
