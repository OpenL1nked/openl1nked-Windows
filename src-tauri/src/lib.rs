pub mod network;

#[tauri::command]
fn get_device_info() -> serde_json::Value {
    let hostname = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Unknown PC".to_string());
    let ip = network::discovery::get_local_ip().to_string();
    
    serde_json::json!({
        "hostname": hostname,
        "ip": ip,
        "deviceId": "b6a7b28b-4a5e-4e31-8f92-5d4c8e71350a",
        "deviceName": "OpenL1nked Desktop"
    })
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
                    "b6a7b28b-4a5e-4e31-8f92-5d4c8e71350a".to_string(),
                    "OpenL1nked Desktop".to_string(),
                ).await {
                    eprintln!("OpenL1nked Error: Failed to start discovery: {}", e);
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![get_device_info])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
