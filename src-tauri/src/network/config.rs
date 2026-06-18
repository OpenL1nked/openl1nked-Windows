use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use tauri::Manager;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Config {
    pub device_id: String,
    pub cert_der_b64: String,
    pub key_der_b64: String,
    // Map of device ID to SHA-256 certificate fingerprint (hex)
    pub paired_devices: HashMap<String, String>,
}

impl Config {
    fn path(app_handle: &tauri::AppHandle) -> PathBuf {
        let dir = app_handle
            .path()
            .app_data_dir()
            .unwrap_or_else(|_| PathBuf::from("."));
        fs::create_dir_all(&dir).unwrap_or(());
        dir.join("openl1nked_config.json")
    }

    pub fn load(app_handle: &tauri::AppHandle) -> Option<Self> {
        let p = Self::path(app_handle);
        if p.exists() {
            if let Ok(data) = fs::read_to_string(p) {
                if let Ok(config) = serde_json::from_str(&data) {
                    return Some(config);
                }
            }
        }
        None
    }

    pub fn save(&self, app_handle: &tauri::AppHandle) {
        let p = Self::path(app_handle);
        if let Ok(data) = serde_json::to_string_pretty(self) {
            let _ = fs::write(p, data);
        }
    }

    pub fn get_or_create(app_handle: &tauri::AppHandle) -> Self {
        if let Some(config) = Self::load(app_handle) {
            return config;
        }

        // Generate new config
        let device_id = uuid::Uuid::new_v4().to_string();
        let (certs, key) = crate::network::tls::generate_self_signed();
        let cert_der = certs.first().unwrap().as_ref();
        let key_der = key.secret_der();

        use base64::{engine::general_purpose, Engine as _};
        let cert_der_b64 = general_purpose::STANDARD.encode(cert_der);
        let key_der_b64 = general_purpose::STANDARD.encode(key_der);

        let config = Config {
            device_id,
            cert_der_b64,
            key_der_b64,
            paired_devices: HashMap::new(),
        };

        config.save(app_handle);
        config
    }
}
