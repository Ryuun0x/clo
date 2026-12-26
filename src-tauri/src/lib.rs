pub mod app_core;
pub mod modules;
mod shell;

use tauri::{Manager, RunEvent, WindowEvent};

use modules::{
    accounts, alerts, bridge, checker, dashboard, desktop, farms, history, launcher, mcp,
    performance, proxies, relauncher, sync, warmer, watcher,
};

const MIGRATIONS: &[&str] = &[
    app_core::EVENT_LOG_V1,
    accounts::ACCOUNTS_V1,
    app_core::SETTINGS_V1,
    proxies::PROXIES_V1,
    accounts::ACCOUNTS_PROXY_V1,
    accounts::ACCOUNTS_QUALITY_V1,
    accounts::ACCOUNTS_ALIAS_V1,
    history::HISTORY_V1,
    accounts::ACCOUNTS_ORDER_V1,
    dashboard::DASHBOARD_V1,
    dashboard::DASHBOARD_V2,
    accounts::ACCOUNTS_EMAIL_V1,
    dashboard::DASHBOARD_V3,
];

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            shell::report(app, shell::show_main(app))
        }))
        .setup(|app| {
            app_core::start(app.handle(), MIGRATIONS)?;
            desktop::start(app.state::<app_core::Core>().bus.clone());
            accounts::start(app.handle());
            history::start(app.handle())?;
            dashboard::start(app.handle())?;
            launcher::start(app.handle())?;
            relauncher::start(app.handle());
            performance::start(app.handle());
            bridge::start(app.handle());
            alerts::start(app.handle());
            farms::start(app.handle());
            sync::start(app.handle());
            app.manage(warmer::play::Play::default());
            launcher::adopt(app.handle());
            watcher::start(app.handle())?;
            mcp::start(app.handle());
            shell::setup_tray(app.handle())?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            accounts::accounts_list,
            accounts::accounts_add,
            accounts::accounts_remove,
            accounts::accounts_refresh,
            accounts::accounts_set_proxy,
            accounts::accounts_set_full_quality,
            launcher::launch_settings_get,
            launcher::launch_settings_set,
            relauncher::recovery_set,
            accounts::accounts_set_main,
            accounts::accounts_set_alias,
            accounts::accounts_reorder,
            accounts::accounts_set_group,
            accounts::accounts_set_overrides,
            history::history_last,
            history::history_sessions,
            accounts::accounts_browse,
            accounts::accounts_presence,
            accounts::accounts_email,
            accounts::accounts_add_email,
            accounts::accounts_two_step,
            accounts::accounts_friends,
            accounts::accounts_befriend,
            accounts::accounts_copy_cookies,
            accounts::accounts_agreements,
            accounts::accounts_agree,
            accounts::agreement_open,
            accounts::security_get,
            accounts::security_set,
            launcher::stopping_get,
            launcher::stopping_set,
            launcher::launcher_status,
            performance::fflags_account_get,
            performance::fflags_account_set,
            performance::tuner_forget,
            performance::performance_status,
            performance::clients_usage,
            warmer::warmer_look,
            warmer::warmer_apply,
            warmer::warmer_stop,
            warmer::warmer_continue,
            warmer::warmer_forget,
            warmer::warmer_status,
            warmer::warmer_pictures,
            warmer::warmer_figure,
            warmer::play::warmer_play,
            warmer::play::warmer_play_mix,
            warmer::play::warmer_play_stop,
            warmer::play::warmer_play_status,
            accounts::accounts_sign_in,
            accounts::accounts_import_ram,
            proxies::proxies_list,
            proxies::proxies_add,
            proxies::proxies_remove,
            proxies::proxies_test,
            bridge::bridge_status,
            dashboard::dashboard_overview,
            dashboard::dashboard_account,
            dashboard::dashboard_inventory,
            dashboard::dashboard_gains,
            dashboard::dashboard_pulls,
            dashboard::dashboard_pictures,
            launcher::launcher_launch,
            launcher::launcher_launch_servers,
            launcher::games::servers_list,
            launcher::arrange::windows_get,
            launcher::arrange::windows_set,
            launcher::arrange::windows_arrange,
            launcher::arrange::windows_show,
            launcher::games::games_search,
            launcher::games::games_saved,
            launcher::games::games_favorite,
            launcher::launcher_running,
            launcher::launcher_close,
            launcher::launcher_mute,
            checker::checker_run,
            farms::farms_get,
            farms::farms_set,
            farms::farms_resume,
            alerts::alerts_get,
            alerts::alerts_set,
            alerts::alerts_webhook,
            alerts::alerts_test,
            launcher::launcher_waiting,
            relauncher::launches_cancel,
            mcp::mcp_get,
            mcp::mcp_set,
            mcp::mcp_new_key,
            mcp::mcp_copy,
            launcher::links::links_get,
            launcher::links::links_save,
            launcher::links::links_remove,
            history::history_health,
            history::history_drops,
            launcher::launcher_muted,
            watcher::watcher_status,
            sync::sync_get,
            sync::sync_set,
            sync::sync_switch,
            relauncher::relauncher_status,
            performance::performance_get,
            performance::performance_set,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|app, event| match event {
        RunEvent::ExitRequested {
            code: None, api, ..
        } => api.prevent_exit(),
        RunEvent::Exit => {
            let launcher = app.state::<launcher::Launcher>();
            launcher.lift_cpu_caps();
        }
        RunEvent::WindowEvent {
            label,
            event: WindowEvent::Focused(_) | WindowEvent::Resized(_),
            ..
        } => shell::rest_when_unused(app, &label),
        _ => {}
    });
}
