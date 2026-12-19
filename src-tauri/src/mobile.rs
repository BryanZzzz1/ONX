//! Móvil (Android): la ventana solo abre la interfaz servida por el servidor local.
//! Los controles de ventana de escritorio no existen aquí; el comando `ipc` ignora esos mensajes.

use crate::server;
use std::sync::Arc;
use tauri::{WebviewUrl, WebviewWindowBuilder};

#[tauri::command]
async fn ipc(_msg: String) {}

pub fn run(app: Arc<server::App>, url: String) {
    // El servidor local ya guarda su propia referencia a `app`; esta evita soltarla antes de tiempo.
    let _app = app;
    let url_check = url.clone();
    let result = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![ipc])
        .setup(move |tauri_app| {
            let parsed = url.parse().expect("URL local no válida");
            // La ventana solo puede mostrar la interfaz local (misma dirección y puerto): ninguna página externa se abre aquí dentro
            let allowed: tauri::Url = url_check.parse().expect("URL local no válida");
            WebviewWindowBuilder::new(tauri_app, "main", WebviewUrl::External(parsed))
                .on_navigation(move |u| u.scheme() == "about" || (u.host_str() == allowed.host_str() && u.port() == allowed.port()))
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!());
    if let Err(e) = result {
        eprintln!("ONX: error de Tauri: {e}");
    }
}