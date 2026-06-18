pub mod network;
use tauri::Manager;

#[tauri::command]
async fn get_device_info(manager: tauri::State<'_, crate::network::manager::SharedDeviceManager>) -> Result<serde_json::Value, String> {
    let mgr = manager.read().await;
    let config = mgr.get_config();
    let hostname = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Unknown PC".to_string());
    let ip = network::discovery::get_local_ip().to_string();
    
    Ok(serde_json::json!({
        "hostname": hostname,
        "ip": ip,
        "deviceId": config.device_id,
        "deviceName": "OpenL1nked Desktop"
    }))
}

#[tauri::command]
async fn get_active_devices(manager: tauri::State<'_, crate::network::manager::SharedDeviceManager>) -> Result<Vec<crate::network::manager::ConnectedDevice>, String> {
    let mgr = manager.read().await;
    Ok(mgr.active_devices.values().cloned().collect())
}

fn make_pair_packet(pair: bool) -> serde_json::Value {
    serde_json::json!({
        "id": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64,
        "type": "kdeconnect.pair",
        "body": {
            "pair": pair
        }
    })
}

#[tauri::command]
async fn request_pairing(device_id: String, manager: tauri::State<'_, crate::network::manager::SharedDeviceManager>) -> Result<(), String> {
    let mgr = manager.read().await;
    if let Some(device) = mgr.active_devices.get(&device_id) {
        let msg = format!("{}\n", make_pair_packet(true).to_string());
        let _ = mgr.broadcast_tx.send((device_id.clone(), msg));
        Ok(())
    } else {
        Err("Device not connected".to_string())
    }
}

#[tauri::command]
async fn accept_pairing(device_id: String, manager: tauri::State<'_, crate::network::manager::SharedDeviceManager>) -> Result<(), String> {
    let mut mgr = manager.write().await;
    let fp = if let Some(device) = mgr.active_devices.get(&device_id) {
        let msg = format!("{}\n", make_pair_packet(true).to_string());
        let _ = mgr.broadcast_tx.send((device_id.clone(), msg));
        device.cert_fingerprint.clone()
    } else {
        return Err("Device not connected".to_string());
    };
    
    // Save the pair status
    mgr.pair_device(device_id, fp);
    Ok(())
}

#[tauri::command]
async fn save_pairing(device_id: String, manager: tauri::State<'_, crate::network::manager::SharedDeviceManager>) -> Result<(), String> {
    let mut mgr = manager.write().await;
    let fp = if let Some(device) = mgr.active_devices.get(&device_id) {
        device.cert_fingerprint.clone()
    } else {
        return Err("Device not connected".to_string());
    };
    
    // Save the pair status
    mgr.pair_device(device_id, fp);
    Ok(())
}

#[tauri::command]
async fn reject_pairing(device_id: String, manager: tauri::State<'_, crate::network::manager::SharedDeviceManager>) -> Result<(), String> {
    let mgr = manager.read().await;
    if let Some(device) = mgr.active_devices.get(&device_id) {
        let msg = format!("{}\n", make_pair_packet(false).to_string());
        let _ = mgr.broadcast_tx.send((device_id.clone(), msg));
        Ok(())
    } else {
        Err("Device not connected".to_string())
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let app_handle = app.handle().clone();
            
            // Initialize global state
            let manager = std::sync::Arc::new(tokio::sync::RwLock::new(
                network::manager::DeviceManager::new(app_handle.clone())
            ));
            app.manage(manager.clone());

            tauri::async_runtime::spawn(async move {
                if let Err(e) = network::discovery::start_discovery(manager).await {
                    eprintln!("OpenL1nked Error: Failed to start discovery: {}", e);
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_device_info,
            get_active_devices,
            request_pairing,
            accept_pairing,
            reject_pairing,
            save_pairing
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
