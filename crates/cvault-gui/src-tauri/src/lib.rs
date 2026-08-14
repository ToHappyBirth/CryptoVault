mod commands;

use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .invoke_handler(tauri::generate_handler![
            commands::encrypt,
            commands::decrypt,
            commands::scan_vault_files,
            commands::scan_folder_info,
            commands::get_file_meta,
            commands::encrypt_files_batch,
            commands::decrypt_files_batch,
            commands::encrypt_folder,
            commands::encrypt_folder_batch,
            commands::encrypt_folder_archive,
            commands::open_in_explorer,
            commands::remove_path_recursive,
        ])
        .setup(|app| {
            // 显式设置主窗口图标：覆盖 Windows 默认行为（系统提取 EXE 第一图标）
            // 使用 Tauri 提供的 default_window_icon（从 bundle.icon 自动加载）
            // 这保证窗体左上角 / 任务栏 / 标题栏图标都是盾牌+锁图标，
            // 不依赖 Windows 系统缓存或 Tauri 自动选择。
            if let Some(window) = app.get_webview_window("main") {
                if let Some(icon) = app.default_window_icon() {
                    let _ = window.set_icon(icon.clone());
                }
                // 确保窗口居中显示（覆盖 decorations:false 时可能的定位偏移）
                let _ = window.center();
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}