mod commands;
mod engine;
mod holiday;
mod model;
mod schedule;
mod store;
mod webhook;

use commands::AppState;
use engine::CalendarState;
use std::path::PathBuf;
use std::sync::Arc;
use store::Store;
use tauri::Manager;

/// 数据目录：优先环境变量，其次系统配置目录
fn data_dir() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("REMINDER_DATA_DIR") {
        if !dir.trim().is_empty() {
            return Some(PathBuf::from(dir));
        }
    }
    dirs::config_dir().map(|dir| dir.join("my-memory"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init());

    #[cfg(desktop)]
    {
        builder = builder.plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ));
    }

    builder
        .setup(|app| {
            let dir = data_dir()
                .or_else(|| app.path().app_config_dir().ok())
                .unwrap_or_else(|| PathBuf::from("my-memory-data"));
            let store = Arc::new(Store::open(dir.clone())?);
            let calendar = Arc::new(CalendarState::new());
            app.manage(AppState {
                store: store.clone(),
                calendar: calendar.clone(),
                dir: dir.to_string_lossy().to_string(),
            });

            setup_window(app)?;
            request_notification_permission(app.handle());
            engine::start(app.handle().clone(), store, calendar);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_plans,
            commands::create_plan,
            commands::toggle_plan,
            commands::delete_plan,
            commands::reorder_plans,
            commands::test_webhook,
            commands::list_webhooks,
            commands::create_webhook,
            commands::delete_webhook,
            commands::get_settings,
            commands::set_language,
            commands::holiday_summary,
            commands::holiday_entries,
            commands::sync_holidays,
            commands::preview_events,
            commands::data_dir,
            commands::export_backup,
            commands::import_backup,
            commands::app_version,
            commands::check_update,
            commands::open_url,
            commands::autostart_supported,
            commands::get_autostart,
            commands::set_autostart,
        ])
        .run(tauri::generate_context!())
        .expect("启动 my-memory 失败");
}

/// 窗口行为：点击关闭按钮隐藏到系统托盘（仅桌面端）
fn setup_window(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let window = app.get_webview_window("main").ok_or("未找到主窗口")?;

    #[cfg(desktop)]
    {
        let hidden = window.clone();
        window.on_window_event(move |event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = hidden.hide();
            }
        });
        build_tray(app)?;
    }
    #[cfg(mobile)]
    {
        let _ = window;
    }
    Ok(())
}

#[cfg(desktop)]
fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::TrayIconBuilder;

    let open = MenuItem::with_id(app, "open", "打开主窗口", true, None::<&str>)?;
    let separator = tauri::menu::PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &separator, &quit])?;

    TrayIconBuilder::with_id("main-tray")
        .icon(tauri::include_image!("icons/32x32.png"))
        .menu(&menu)
        .show_menu_on_left_click(true)
        .tooltip("my-memory")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

/// 申请系统通知权限（macOS / iOS / Android 首次启动时需要）
fn request_notification_permission(app: &tauri::AppHandle) {
    use tauri_plugin_notification::{NotificationExt, PermissionState};

    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        match handle.notification().permission_state() {
            Ok(PermissionState::Granted) => {}
            _ => {
                let _ = handle.notification().request_permission();
            }
        }
    });
}
