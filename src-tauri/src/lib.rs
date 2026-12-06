//! ONX sobre Tauri 2.
//!
//! La interfaz (`ui/index.html`) la sigue sirviendo el servidor local de `server.rs`; la ventana de Tauri
//! solo apunta a él. En escritorio (`desktop.rs`) la interfaz habla con la ventana por el comando `ipc`;
//! en móvil (`mobile.rs`) por ahora solo se abre la interfaz.

mod login;
mod music;
mod server;
#[cfg(windows)]
mod taskbar;
#[cfg(windows)]
mod tray;
mod util;
mod ytdlp;

#[cfg(desktop)]
mod desktop;
#[cfg(mobile)]
mod mobile;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let (app, url) = server::start();

    // Modo de prueba: solo servidor (para depurar la interfaz en un navegador).
    #[cfg(desktop)]
    if std::env::args().any(|a| a == "--server-only") {
        println!("{url}");
        loop {
            std::thread::park();
        }
    }

    #[cfg(desktop)]
    desktop::run(app, url);
    #[cfg(mobile)]
    mobile::run(app, url);
}