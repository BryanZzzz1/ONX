// En Windows (release) no mostrar ventana de consola.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    onx_lib::run();
}
