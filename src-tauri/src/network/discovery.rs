use serde::{Deserialize, Serialize};
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket as StdUdpSocket};
use tokio::net::UdpSocket;
use std::sync::Arc;

/// Picks the best local IPv4 address for LAN discovery.
/// Prefers 192.168.x.x and 10.x.x.x; avoids APIPA (169.254.x.x),
/// loopback (127.x.x.x) and virtual/Docker (172.x.x.x) addresses.
fn get_best_local_ip() -> Option<Ipv4Addr> {
    // Use a UDP "connect" trick to find the outbound interface IP without actually sending anything
    let socket = StdUdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    let addr = socket.local_addr().ok()?;
    if let std::net::IpAddr::V4(ip) = addr.ip() {
        let octets = ip.octets();
        // Reject loopback, APIPA, and virtual interfaces
        if octets[0] != 127 && octets[0] != 169 && octets[0] != 172 {
            return Some(ip);
        }
    }
    None
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct IdentityBody {
    #[serde(rename = "deviceId")]
    pub device_id: String,
    #[serde(rename = "deviceName")]
    pub device_name: String,
    #[serde(rename = "deviceType")]
    pub device_type: String,
    #[serde(rename = "protocolVersion")]
    pub protocol_version: u32,
    #[serde(rename = "tcpPort")]
    pub tcp_port: u16,
    #[serde(rename = "incomingCapabilities", default)]
    pub incoming_capabilities: Option<Vec<String>>,
    #[serde(rename = "outgoingCapabilities", default)]
    pub outgoing_capabilities: Option<Vec<String>>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct IdentityPacket {
    pub id: i64,
    #[serde(rename = "type")]
    pub packet_type: String,
    pub body: IdentityBody,
}

use tauri::Emitter;

pub async fn start_discovery(app: tauri::AppHandle, device_id: String, device_name: String) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let port: u16 = 1716;

    // Find the best local IP — prefer the one on the same subnet as other LAN devices.
    // Avoid 127.x, 169.254.x (APIPA/link-local), and 172.x (virtual/docker) addresses.
    let local_ip = get_best_local_ip().unwrap_or(Ipv4Addr::new(0, 0, 0, 0));
    println!("OpenL1nked: Using local IP {} for discovery", local_ip);

    // Compute subnet broadcast address (e.g. 192.168.68.63 /22 → 192.168.68.255 ... actually → 192.168.71.255)
    // For simplicity, derive /24 broadcast by replacing last octet with 255
    let octets = local_ip.octets();
    let broadcast_ip = Ipv4Addr::new(octets[0], octets[1], octets[2], 255);

    let socket = UdpSocket::bind(SocketAddrV4::new(local_ip, port)).await?;
    socket.set_broadcast(true)?;

    let socket = Arc::new(socket);
    
    // Task 1: Periodically broadcast our identity
    let socket_tx = socket.clone();
    let id_clone = device_id.clone();
    let name_clone = device_name.clone();
    
    tokio::spawn(async move {
        loop {
            let packet = IdentityPacket {
                id: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64,
                packet_type: "kdeconnect.identity".to_string(),
                body: IdentityBody {
                    device_id: id_clone.clone(),
                    device_name: name_clone.clone(),
                    device_type: "desktop".to_string(),
                    protocol_version: 7,
                    tcp_port: 1716, // Will be used for TLS later
                    incoming_capabilities: Some(vec!["kdeconnect.ping".to_string()]),
                    outgoing_capabilities: Some(vec!["kdeconnect.ping".to_string()]),
                }
            };
            
            if let Ok(msg) = serde_json::to_string(&packet) {
                let broadcast_addr = SocketAddrV4::new(broadcast_ip, port);
                let _ = socket_tx.send_to(msg.as_bytes(), broadcast_addr).await;
                println!("OpenL1nked: Broadcasting identity to {}", broadcast_addr);
            }
            
            tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
        }
    });
    
    // Task 2: Listen for incoming identities from other devices
    let socket_rx = socket;
    let rx_device_id = device_id.clone();
    let rx_device_name = device_name.clone();
    tokio::spawn(async move {
        let mut buf = [0u8; 8192];
        loop {
            if let Ok((len, addr)) = socket_rx.recv_from(&mut buf).await {
                if let Ok(msg) = std::str::from_utf8(&buf[..len]) {
                    if let Ok(packet) = serde_json::from_str::<IdentityPacket>(msg) {
                        // Ignore our own broadcasts
                        if packet.body.device_id != rx_device_id {
                            println!("OpenL1nked: Discovered device '{}' (ID: {}) at {}", 
                                packet.body.device_name, 
                                packet.body.device_id, 
                                addr
                            );
                            // Emit event to the frontend
                            let _ = app.emit("device-discovered", packet.body.clone());

                            // Bypassing Windows Firewall: Actively initiate a TCP connection to the phone!
                            // Since outbound connections are allowed, this guarantees the phone sees us.
                            let phone_ip = addr.ip();
                            let phone_tcp_port = packet.body.tcp_port;
                            let my_id = rx_device_id.clone();
                            let my_name = rx_device_name.clone();
                            
                            tokio::spawn(async move {
                                if let Ok(mut stream) = tokio::net::TcpStream::connect((phone_ip, phone_tcp_port)).await {
                                    let identity = IdentityPacket {
                                        id: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64,
                                        packet_type: "kdeconnect.identity".to_string(),
                                        body: IdentityBody {
                                            device_id: my_id,
                                            device_name: my_name,
                                            device_type: "desktop".to_string(),
                                            protocol_version: 7,
                                            tcp_port: port,
                                            incoming_capabilities: Some(vec!["kdeconnect.ping".to_string()]),
                                            outgoing_capabilities: Some(vec!["kdeconnect.ping".to_string()]),
                                        }
                                    };
                                    if let Ok(out_msg) = serde_json::to_string(&identity) {
                                        use tokio::io::{AsyncWriteExt, AsyncReadExt};
                                        let _ = stream.write_all(format!("{}\n", out_msg).as_bytes()).await;
                                        
                                        // Keep alive
                                        let mut keep_alive_buf = [0u8; 8192];
                                        loop {
                                            if let Ok(n) = stream.read(&mut keep_alive_buf).await {
                                                if n == 0 { break; }
                                            } else {
                                                break;
                                            }
                                        }
                                    }
                                }
                            });
                        }
                    }
                }
            }
        }
    });
    
    // Task 3: TCP Listener to respond to the phone's identity request
    let id_clone2 = device_id.clone();
    let name_clone2 = device_name.clone();
    tokio::spawn(async move {
        if let Ok(listener) = tokio::net::TcpListener::bind(("0.0.0.0", port)).await {
            loop {
                if let Ok((mut socket, _)) = listener.accept().await {
                    let id_c = id_clone2.clone();
                    let name_c = name_clone2.clone();
                    tokio::spawn(async move {
                        let packet = IdentityPacket {
                            id: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64,
                            packet_type: "kdeconnect.identity".to_string(),
                            body: IdentityBody {
                                device_id: id_c,
                                device_name: name_c,
                                device_type: "desktop".to_string(),
                                protocol_version: 7,
                                tcp_port: port,
                                incoming_capabilities: Some(vec!["kdeconnect.ping".to_string()]),
                                outgoing_capabilities: Some(vec!["kdeconnect.ping".to_string()]),
                            }
                        };
                        if let Ok(msg) = serde_json::to_string(&packet) {
                            use tokio::io::{AsyncWriteExt, AsyncReadExt};
                            // KDE Connect expects newline delimited JSON
                            let _ = socket.write_all(format!("{}\n", msg).as_bytes()).await;
                            
                            // Keep the connection alive so the phone doesn't drop the device!
                            // (Later we will upgrade this connection to TLS)
                            let mut buf = [0u8; 8192];
                            loop {
                                if let Ok(n) = socket.read(&mut buf).await {
                                    if n == 0 { break; }
                                } else {
                                    break;
                                }
                            }
                        }
                    });
                }
            }
        }
    });

    println!("OpenL1nked: UDP Discovery started on port {}", port);
    
    Ok(())
}
