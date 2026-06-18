use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use crate::network::config::Config;

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct ConnectedDevice {
    pub device_id: String,
    pub device_name: String,
    pub is_paired: bool,
    pub ip: String,
    pub cert_fingerprint: String,
}

pub struct DeviceManager {
    pub config: Config,
    pub active_devices: HashMap<String, ConnectedDevice>,
    pub app_handle: tauri::AppHandle,
    pub broadcast_tx: tokio::sync::broadcast::Sender<(String, String)>,
}

impl DeviceManager {
    pub fn new(app_handle: tauri::AppHandle) -> Self {
        let config = Config::get_or_create(&app_handle);
        let (tx, _) = tokio::sync::broadcast::channel(32);
        Self {
            config,
            active_devices: HashMap::new(),
            app_handle,
            broadcast_tx: tx,
        }
    }

    pub fn get_config(&self) -> Config {
        self.config.clone()
    }

    pub fn is_paired(&self, device_id: &str) -> bool {
        self.config.paired_devices.contains_key(device_id)
    }

    pub fn pair_device(&mut self, device_id: String, cert_fingerprint_hex: String) {
        self.config.paired_devices.insert(device_id.clone(), cert_fingerprint_hex);
        self.config.save(&self.app_handle);
        
        if let Some(dev) = self.active_devices.get_mut(&device_id) {
            dev.is_paired = true;
        }
    }

    pub fn add_active_device(&mut self, device: ConnectedDevice) {
        if let Some(existing) = self.active_devices.get_mut(&device.device_id) {
            // Keep the existing broadcast sender so old connections aren't orphaned
            existing.device_name = device.device_name;
            existing.ip = device.ip;
            existing.cert_fingerprint = device.cert_fingerprint;
            existing.is_paired = device.is_paired;
        } else {
            self.active_devices.insert(device.device_id.clone(), device);
        }
    }
}

pub type SharedDeviceManager = Arc<RwLock<DeviceManager>>;
