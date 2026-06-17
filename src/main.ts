import { listen } from '@tauri-apps/api/event';
import { invoke } from '@tauri-apps/api/core';

type IdentityBody = {
  deviceId: string;
  deviceName: string;
  deviceType: string;
  protocolVersion: number;
  tcpPort: number;
};

const devicesMap = new Map<string, IdentityBody>();

function getDeviceIcon(type: string) {
  if (type.toLowerCase().includes('phone')) return '📱';
  if (type.toLowerCase().includes('tablet')) return '💊';
  if (type.toLowerCase().includes('tv')) return '📺';
  return '💻';
}

function renderDevices() {
  const container = document.getElementById('devices-container');
  if (!container) return;
  
  if (devicesMap.size === 0) {
    container.innerHTML = `
      <div class="empty-state">
        <div class="loader"></div>
        <p>Scanning for devices on your network...</p>
      </div>`;
    return;
  }
  
  container.innerHTML = '';
  
  for (const device of devicesMap.values()) {
    const card = document.createElement('div');
    card.className = 'device-card';
    card.innerHTML = `
      <div class="device-header">
        <div class="device-icon">${getDeviceIcon(device.deviceType)}</div>
        <div class="device-info">
          <h3>${device.deviceName}</h3>
          <p>ID: ${device.deviceId.substring(0, 8)}... | Port: ${device.tcpPort}</p>
        </div>
      </div>
      <button class="pair-btn" data-id="${device.deviceId}">Request Pairing</button>
    `;
    
    const btn = card.querySelector('.pair-btn');
    btn?.addEventListener('click', () => {
      alert(`Pairing request to ${device.deviceName} (ID: ${device.deviceId}) is not implemented yet!`);
    });
    
    container.appendChild(card);
  }
}

async function renderMyDeviceInfo() {
  const container = document.getElementById('my-device-info');
  if (!container) return;
  
  try {
    const info = await invoke<any>('get_device_info');
    container.innerHTML = `
      <h3>This Device</h3>
      <p>Name: ${info.deviceName}</p>
      <p>Host: ${info.hostname}</p>
      <p>IP: ${info.ip}</p>
      <p>ID: ${info.deviceId.substring(0, 8)}...</p>
    `;
  } catch (e) {
    console.error("Failed to get device info:", e);
  }
}

async function setup() {
  renderDevices();
  renderMyDeviceInfo();
  
  // Listen for the event emitted by the Rust UDP discovery task
  await listen<IdentityBody>('device-discovered', (event) => {
    const device = event.payload;
    // Only update if it's a new device or if it changed
    if (!devicesMap.has(device.deviceId)) {
      devicesMap.set(device.deviceId, device);
      renderDevices();
    }
  });
}

window.addEventListener("DOMContentLoaded", () => {
  setup();
});
