// Incrusta el ícono y los datos del programa en el .exe de Windows.
// Si falla (por ejemplo, falta el SDK de Windows), compila igual sin ícono.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=ui/index.html");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico")
            .set("ProductName", "ONX")
            .set("FileDescription", "ONX - Descargador de video")
            .set("LegalCopyright", "Uso personal");
        if let Err(e) = res.compile() {
            println!("cargo:warning=No se pudo incrustar el ícono ({e}); el .exe se compila sin él.");
        }
    }
}
