mod app_folder;
mod attachments;
mod brain;
mod chat;
mod data;
mod dialog;
mod eval;
mod file_dialog;
pub mod fs;
pub mod keychain;
mod memory;
mod obs;
pub mod policy;
pub mod proc;
mod prompt_queue;
pub mod providers;
pub mod sandbox;
mod sandbox_setup;
mod startup;
pub mod store;
mod tools;

use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        .manage(policy::command::PolicyState::default())
        .manage(proc::Runner::new(proc::RateLimits::default()))
        .manage(providers::Providers::default())
        .manage(brain::Brain::default())
        .manage(brain::trial::Trials::default())
        .manage(memory::command::OpenFile::default())
        .setup(|app| {
            startup::open_app_data(app);
            Ok(())
        })
        .on_page_load(|webview, payload| {
            let providers = webview.state::<providers::Providers>();
            providers::commands::on_page_load(&providers, payload.event());
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Started) {
                webview.state::<brain::Brain>().cancel_all();
                webview.state::<brain::trial::Trials>().end();
            }
        })
        .invoke_handler(tauri::generate_handler![
            keychain::connection::connection_set_secret,
            providers::commands::connection_add,
            providers::commands::connection_confirm,
            providers::commands::connection_remove,
            providers::commands::connection_list,
            providers::commands::model_price_set,
            providers::commands::params_load,
            providers::commands::params_save,
            providers::commands::provider_request,
            providers::commands::provider_cancel,
            providers::commands::provider_ack,
            providers::commands::model_places,
            providers::commands::chat_is_local_only,
            brain::command::brain_config_get,
            brain::command::brain_config_set,
            brain::command::brain_thread_set,
            brain::command::brain_run,
            brain::command::brain_rewrite,
            brain::command::brain_answer_here,
            brain::command::brain_context,
            brain::command::brain_rewrite_decide,
            brain::command::brain_rewrite_auto_set,
            brain::command::brain_cancel,
            brain::command::brain_decision_get,
            brain::command::brain_status,
            brain::command::brain_stats_get,
            brain::command::brain_models,
            eval::eval_run_begin,
            eval::eval_question_begin,
            eval::eval_case_save,
            eval::eval_run_end,
            eval::eval_run_latest,
            memory::command::memory_list,
            memory::command::memory_create,
            memory::command::memory_update,
            memory::command::memory_delete,
            memory::command::memory_clear_project,
            memory::command::memory_for_turn,
            memory::command::memory_write,
            memory::command::memory_import,
            memory::command::memory_text_open,
            memory::command::memory_text_read,
            memory::command::memory_text_close,
            policy::command::command_simulate,
            proc::command::emergency_stop,
            proc::command::resume_all,
            obs::usage_record_add,
            obs::usage_record_list,
            obs::usage_cost_by_model,
            obs::turn_trace_save,
            obs::turn_trace_list,
            tools::command::tool_list,
            tools::command::tool_call,
            tools::command::tool_policy_set,
            tools::command::thread_tool_set,
            tools::command::pending_list,
            tools::command::pending_get,
            tools::command::pending_summary,
            tools::command::pending_decide,
            tools::command::grant_list,
            tools::command::attachment_add,
            tools::command::attachment_remove,
            tools::command::attachment_content,
            tools::command::attachment_held_back,
            tools::command::grant_create,
            tools::command::grant_update,
            tools::command::grant_revoke,
            tools::command::policy_rule_list,
            tools::command::policy_rule_upsert,
            tools::command::policy_rule_delete,
            sandbox_setup::sandbox_setup_info,
            sandbox_setup::sandbox_setup,
            chat::conversation_list,
            chat::conversation_create,
            chat::message_list,
            chat::turn_begin,
            chat::message_regenerate,
            chat::message_branch_switch,
            chat::compaction_list,
            chat::compaction_save,
            chat::compaction_use,
            chat::compaction_save_by_user,
            chat::compaction_revert,
            chat::context_items_save,
            chat::context_items_get,
            chat::context_item_restore,
            chat::message_save,
            chat::tool_message_save,
            chat::plan_get,
            chat::plan_begin,
            chat::plan_revise,
            chat::plan_save,
            chat::plan_approve,
            chat::plan_comment_add,
            chat::plan_comment_delete,
            prompt_queue::queue_list,
            prompt_queue::queue_counts,
            prompt_queue::queue_add,
            prompt_queue::queue_update,
            prompt_queue::queue_reorder,
            prompt_queue::queue_remove,
            prompt_queue::queue_pause,
            prompt_queue::queue_resume,
            prompt_queue::queue_send,
            data::data_export_all,
            data::data_import_archive
        ])
        .run(tauri::generate_context!())
        .expect("failed to run Lite Code");
}
