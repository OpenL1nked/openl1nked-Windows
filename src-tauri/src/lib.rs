pub mod network;

#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let app_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = network::discovery::start_discovery(
                    app_handle,
                    "openl1nked-desktop-dev-1".to_string(),
                    "OpenL1nked Desktop".to_string(),
                ).await {
                    eprintln!("OpenL1nked Error: Failed to start discovery: {}", e);
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![greet])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
