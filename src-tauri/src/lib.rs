pub mod fs;
pub mod keychain;
pub mod policy;
pub mod proc;
pub mod sandbox;
pub mod store;

pub fn run() {
    tauri::Builder::default()
        .manage(policy::command::PolicyState::default())
        .manage(proc::Runner::new(proc::RateLimits::default()))
        .invoke_handler(tauri::generate_handler![
            keychain::connection::connection_set_secret,
            policy::command::command_simulate,
            proc::command::emergency_stop,
            proc::command::resume_all
        ])
        .run(tauri::generate_context!())
        .expect("failed to run Lite Code");
}
