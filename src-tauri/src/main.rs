#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(code) = lite_code_lib::sandbox::cli(&args) {
        std::process::exit(code);
    }
    lite_code_lib::run()
}
