fn main() {
    println!("cargo:rerun-if-changed=../ui/index.html");
    println!("cargo:rerun-if-changed=../ui/mini.html");
    // Las páginas remotas (la interfaz en 127.0.0.1) solo pueden llamar a comandos con permiso explícito.
    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(&["ipc"])),
    )
    .expect("error al ejecutar tauri-build");
}