import { listen } from '@tauri-apps/api/event';
import { invoke } from '@tauri-apps/api/core';

type IdentityBody = {
  deviceId: string;
  deviceName: string;
  deviceType: string;
  protocolVersion: number;
  tcpPort: number;
  isPaired?: boolean;
};

const devicesMap = new Map<string, IdentityBody>();
const pendingOutgoingPairings = new Set<string>();
let isDiscoveryMode = true;

function getDeviceLogo(deviceName: string, deviceType: string) {
  const name = (deviceName || "").toLowerCase();
  const type = (deviceType || "").toLowerCase();
  
  if (name.includes('galaxy') || name.includes('samsung') || name.includes('sm-')) {
    // Samsung SVG
    return `<svg viewBox="0 0 24 24" fill="currentColor" stroke="none"><path d="M12.04 1.77c-6.68 0-12.04 5.37-12.04 12.04s5.36 12.04 12.04 12.04c6.69 0 12.05-5.37 12.05-12.04S18.73 1.77 12.04 1.77zM15.4 17.52c-1.37.54-3.08.76-4.9.76-5.83 0-10.57-2.61-10.57-5.82 0-3.2 4.74-5.81 10.57-5.81 1.74 0 3.38.2 4.67.66-2.51-.04-5.59.88-7.51 2.37-1.12.87-1.42 2.1-1.42 2.89 0 2.22 2.68 3.86 6.55 4.7-1.63-1.02-2.57-2.48-2.57-3.9 0-.96.48-1.93 1.4-2.73 1.83-1.58 5.16-2.41 7.64-2.28-.21.93-.41 1.87-.41 2.92 0 3.2-1.27 5.2-3.45 6.24z"/></svg>`;
  }
  
  if (name.includes('apple') || name.includes('iphone') || name.includes('ipad') || name.includes('mac')) {
    return `<svg viewBox="0 0 24 24" fill="currentColor"><path d="M17.05 20.28c-.98.95-2.05.88-3.08.4-1.09-.5-2.08-.48-3.24 0-1.44.62-2.2.44-3.06-.35C2.79 15.25 3.51 7.59 9.05 7.31c1.35.07 2.29.74 3.08.8 1.18-.24 2.31-.93 3.57-.84 1.51.12 2.65.72 3.4 1.8-3.12 1.87-2.38 5.98.48 7.13-.85 2.05-1.9 4.14-2.53 4.08zM12.03 7.25c-.15-2.23 1.66-4.07 3.74-4.25.42 2.38-2.05 4.38-3.74 4.25z"/></svg>`;
  }

  if (name.includes('windows') || name.includes('pc')) {
    return `<svg viewBox="0 0 24 24" fill="currentColor"><path d="M0 3.449L9.75 2.1v9.131H0m10.949-9.308L24 0v11.08H10.949M0 12.18h9.75v9.131L0 19.96m10.949-7.78H24V24l-13.051-1.85z"/></svg>`;
  }
  
  if (name.includes('linux') || name.includes('ubuntu') || name.includes('fedora') || name.includes('deck')) {
    return `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 17 10 11 4 5"></polyline><line x1="12" y1="19" x2="20" y2="19"></line></svg>`;
  }
  
  if (name.includes('android')) {
    return `<svg viewBox="0 0 24 24" fill="currentColor"><path d="M17.52 14.12c-.55 0-1-.45-1-1s.45-1 1-1 1 .45 1 1-.45 1-1 1zm-11.04 0c-.55 0-1-.45-1-1s.45-1 1-1 1 .45 1 1-.45 1-1 1zm11.37-3.92l1.63-2.82c.07-.12.03-.28-.1-.35-.12-.07-.28-.03-.35.1l-1.65 2.84C15.82 9.17 14 8.7 12 8.7s-3.82.47-5.38 1.27L4.97 7.13c-.07-.13-.23-.17-.35-.1-.13.07-.17.23-.1.35l1.63 2.82C3.39 11.66 1.48 14.51 1 18h22c-.48-3.49-2.39-6.34-5.11-7.8z"/></svg>`;
  }
  
  // Generic Fallback
  if (type.includes('phone')) {
    return `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="5" y="2" width="14" height="20" rx="2" ry="2"></rect><line x1="12" y1="18" x2="12.01" y2="18"></line></svg>`;
  }
  if (type.includes('tablet')) {
    return `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="2" width="16" height="20" rx="2" ry="2"></rect><line x1="12" y1="18" x2="12.01" y2="18"></line></svg>`;
  }
  
  return `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="3" width="20" height="14" rx="2" ry="2"></rect><line x1="8" y1="21" x2="16" y2="21"></line><line x1="12" y1="17" x2="12" y2="21"></line></svg>`;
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
  
  // Update header based on discovery mode
  const headerTitle = document.querySelector('.topbar h1');
  const statusIndicator = document.querySelector('.status-indicator');
  
  if (headerTitle && statusIndicator) {
    if (isDiscoveryMode) {
      headerTitle.textContent = "Nearby Devices";
      statusIndicator.innerHTML = `
        <div class="pulse"></div>
        <span>Scanning Network</span>
      `;
    } else {
      headerTitle.textContent = "Connected Devices";
      statusIndicator.innerHTML = `
        <button id="new-device-btn" class="nav-btn" style="color: white; background: rgba(255,255,255,0.1); padding: 0.5rem 1rem;">
          + Pair New Device
        </button>
      `;
      document.getElementById('new-device-btn')?.addEventListener('click', () => {
        isDiscoveryMode = true;
        renderDevices();
      });
    }
  }

  let renderedCount = 0;
  
  for (const device of devicesMap.values()) {
    // In connected view, only show paired devices
    if (!isDiscoveryMode && !device.isPaired) {
      continue;
    }
    
    renderedCount++;
    const card = document.createElement('div');
    const isConnected = !isDiscoveryMode;
    card.className = 'device-card' + (isConnected ? ' connected-view' : '');
    
    const btnHtml = isConnected 
      ? `<div class="connected-badge"><div class="pulse"></div> Connected</div>`
      : `<button class="pair-btn" data-id="${device.deviceId}">Request Pairing</button>`;

    card.innerHTML = `
      <div class="device-header">
        <div class="device-icon">${getDeviceLogo(device.deviceName, device.deviceType)}</div>
        <div class="device-info">
          <h3>${device.deviceName || 'Unknown Device'}</h3>
          <p>${(device.deviceType || 'unknown').toUpperCase()} | Port: ${device.tcpPort || 1716}</p>
        </div>
      </div>
      ${btnHtml}
    `;
    
    if (!isConnected) {
      const btn = card.querySelector('.pair-btn') as HTMLButtonElement;
      if (device.isPaired) {
        btn.textContent = "Paired";
        btn.disabled = true;
        btn.style.backgroundColor = "#4caf50";
      } else {
      btn?.addEventListener('click', async () => {
        btn.textContent = "Requesting...";
        try {
          pendingOutgoingPairings.add(device.deviceId);
          await invoke('request_pairing', { deviceId: device.deviceId });
          
          // Change UI to waiting state
          btn.parentElement!.innerHTML = `
            <div class="pairing-status">
              <p style="font-size: 0.9em; margin-bottom: 5px;">Verify on Phone...</p>
              <p style="font-size: 0.8em; color: #888; margin-top: 5px;">Waiting for you to tap Accept on your phone.</p>
            </div>
          `;
        } catch (e) {
          pendingOutgoingPairings.delete(device.deviceId);
          alert(`Failed: ${e}`);
          btn.textContent = "Request Pairing";
        }
      });
      }
    }
    
    container.appendChild(card);
  }
}

async function refreshDevices() {
  try {
    const activeDevices = await invoke<any[]>('get_active_devices');
    let changed = false;
    
    let hasPaired = false;
    for (const active of activeDevices) {
      if (active.is_paired) hasPaired = true;
      
      if (devicesMap.has(active.device_id)) {
        const d = devicesMap.get(active.device_id)!;
        if (d.isPaired !== active.is_paired) {
          d.isPaired = active.is_paired;
          changed = true;
        }
      } else {
        devicesMap.set(active.device_id, {
          deviceId: active.device_id,
          deviceName: active.device_name,
          deviceType: 'unknown',
          protocolVersion: 7,
          tcpPort: 1716,
          isPaired: active.is_paired
        });
        changed = true;
      }
    }
    
    // Automatically switch to connected view if we have paired devices
    // and we just loaded, or if a new pairing completed
    if (hasPaired && isDiscoveryMode && changed) {
       isDiscoveryMode = false;
    }
    
    // Automatically switch back to discovery mode if there are NO paired devices
    if (!hasPaired && !isDiscoveryMode) {
       isDiscoveryMode = true;
       changed = true;
    }
    
    if (changed || devicesMap.size > 0) {
      renderDevices();
    }
  } catch (e) {
    console.error("Failed to refresh devices:", e);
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

let isPairingInProgress = false;

async function setup() {
  // Refresh devices periodically
  setInterval(refreshDevices, 3000);
  
  refreshDevices();
  renderMyDeviceInfo();
  
  // Listen for the event emitted by the Rust UDP discovery task
  await listen<any>('device-discovered', (event) => {
    const device = event.payload;
    if (!devicesMap.has(device.deviceId)) {
      device.isPaired = false;
      devicesMap.set(device.deviceId, device);
      refreshDevices();
    }
  });

  await listen<any>('packet-received', async (event) => {
    try {
      const payload = event.payload;
      const deviceId = payload.device_id;
      const packet = JSON.parse(payload.packet);
      
      if (packet.type === "kdeconnect.pair") {
        if (packet.body.pair === true) {
          if (isPairingInProgress) return;
          isPairingInProgress = true;
          
          try {
            // Fetch the latest device info to get the cert_fingerprint
            const activeDevices = await invoke<any[]>('get_active_devices');
            const device = activeDevices.find(d => d.device_id === deviceId);
            
            if (device && device.is_paired) {
              // We are already paired, no need to ask user
              return;
            }
            
            if (pendingOutgoingPairings.has(deviceId)) {
              // The phone just accepted our outgoing request!
              pendingOutgoingPairings.delete(deviceId);
              await invoke('save_pairing', { deviceId });
              const mapDevice = devicesMap.get(deviceId);
              if (mapDevice) mapDevice.isPaired = true;
              isPairingInProgress = false;
              isDiscoveryMode = false;
              renderDevices();
              return;
            }
            
            const name = device ? device.device_name : "Unknown Device";
            
            // Custom UI prompt instead of blocking confirm()
            const cardBtn = document.querySelector(`.pair-btn[data-id="${deviceId}"]`);
            if (cardBtn && cardBtn.parentElement) {
              cardBtn.parentElement.innerHTML = `
                <div class="incoming-pairing">
                  <p style="color: #ff9800; font-weight: bold; margin-bottom: 5px;">Incoming Pairing Request from ${name}!</p>
                  <div style="display: flex; gap: 10px; margin-top: 10px;">
                    <button id="accept-${deviceId}" style="background: #4caf50; flex: 1;">Accept</button>
                    <button id="reject-${deviceId}" style="background: #f44336; flex: 1;">Reject</button>
                  </div>
                </div>
              `;
              
              document.getElementById(`accept-${deviceId}`)?.addEventListener('click', async () => {
                await invoke('accept_pairing', { deviceId });
                const mapDevice = devicesMap.get(deviceId);
                if (mapDevice) mapDevice.isPaired = true;
                isPairingInProgress = false;
                isDiscoveryMode = false;
                renderDevices();
              });
              
              document.getElementById(`reject-${deviceId}`)?.addEventListener('click', async () => {
                await invoke('reject_pairing', { deviceId });
                isPairingInProgress = false;
                renderDevices();
              });
            } else {
              isPairingInProgress = false;
            }
          } catch (e) {
            console.error(e);
            isPairingInProgress = false;
          }
        } else {
           // The device sent pair: false, which means it currently considers itself unpaired.
           const mapDevice = devicesMap.get(deviceId);
           if (mapDevice) {
             mapDevice.isPaired = false;
             
             // If we had an incoming pairing prompt active for this device, dismiss it
             if (isPairingInProgress) {
               isPairingInProgress = false;
             }
             // Also clear outgoing pending state
             pendingOutgoingPairings.delete(deviceId);
             
             renderDevices();
           }
        }
      }
    } catch(e) {
      console.error("Error parsing packet", e);
    }
  });
}

window.addEventListener("DOMContentLoaded", () => {
  setup();
});
