pub mod keychain;
pub mod store;

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            keychain::connection::connection_set_secret
        ])
        .run(tauri::generate_context!())
        .expect("failed to run Agent Desk");
}
