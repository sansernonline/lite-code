pub mod keychain;
pub mod policy;
pub mod sandbox;
pub mod store;

pub fn run() {
    tauri::Builder::default()
        .manage(policy::command::PolicyState::default())
        .invoke_handler(tauri::generate_handler![
            keychain::connection::connection_set_secret,
            policy::command::command_simulate
        ])
        .run(tauri::generate_context!())
        .expect("failed to run Lite Code");
}
