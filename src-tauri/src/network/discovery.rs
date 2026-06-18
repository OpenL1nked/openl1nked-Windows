use serde::{Deserialize, Serialize};
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket as StdUdpSocket};
use std::sync::Arc;
use tauri::Emitter;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UdpSocket;
use tokio_rustls::{TlsAcceptor, TlsConnector};

pub fn get_local_ip() -> Ipv4Addr {
    let socket = StdUdpSocket::bind("0.0.0.0:0").expect("bind failed");
    socket.connect("8.8.8.8:80").expect("connect failed");
    match socket.local_addr().expect("local_addr").ip() {
        std::net::IpAddr::V4(ip) => ip,
        _ => Ipv4Addr::new(0, 0, 0, 0),
    }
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
    // tcpPort is ONLY included in UDP broadcasts, NOT in TCP identity packets
    #[serde(rename = "tcpPort", skip_serializing_if = "Option::is_none")]
    pub tcp_port: Option<u16>,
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

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

/// Build a JSON identity string.
/// Pass `tcp_port: Some(1716)` for UDP broadcasts; `tcp_port: None` for TCP identity packets.
fn make_identity(device_id: &str, device_name: &str, tcp_port: Option<u16>) -> String {
    let packet = IdentityPacket {
        id: now_ms(),
        packet_type: "kdeconnect.identity".to_string(),
        body: IdentityBody {
            device_id: device_id.to_string(),
            device_name: device_name.to_string(),
            device_type: "desktop".to_string(),
            protocol_version: 7,
            tcp_port,
            incoming_capabilities: Some(vec![
                "kdeconnect.ping".to_string(),
                "kdeconnect.notification".to_string(),
                "kdeconnect.clipboard".to_string(),
            ]),
            outgoing_capabilities: Some(vec![
                "kdeconnect.ping".to_string(),
                "kdeconnect.notification".to_string(),
                "kdeconnect.clipboard".to_string(),
            ]),
        },
    };
    serde_json::to_string(&packet).unwrap()
}

/// KDE Connect TLS role convention (intentionally reversed from normal TCP roles):
///   TCP initiator (connector) → TLS SERVER  (calls startServerEncryption in Qt)
///   TCP acceptor  (listener)  → TLS CLIENT  (calls startClientEncryption in Qt)
pub async fn start_discovery(
    manager: crate::network::manager::SharedDeviceManager,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let _ = rustls::crypto::ring::default_provider().install_default();

    let port: u16 = 1716;
    let local_ip = get_local_ip();
    println!("OpenL1nked: Local IP = {}", local_ip);

    let (device_id, device_name, cert_der, key_der, app) = {
        let mgr = manager.read().await;
        let c = mgr.get_config();
        use base64::{engine::general_purpose, Engine as _};
        let c_der = general_purpose::STANDARD.decode(&c.cert_der_b64)?;
        let k_der = general_purpose::STANDARD.decode(&c.key_der_b64)?;
        (c.device_id, "OpenL1nked Desktop".to_string(), c_der, k_der, mgr.app_handle.clone())
    };

    let tls_acceptor = TlsAcceptor::from(Arc::new(
        crate::network::tls::get_server_config(cert_der.clone(), key_der.clone())?,
    ));
    let tls_connector = TlsConnector::from(Arc::new(
        crate::network::tls::get_client_config(cert_der, key_der)?,
    ));

    // Sender socket bound to LAN IP so broadcasts go out the right interface
    let send_socket = UdpSocket::bind(SocketAddrV4::new(local_ip, 0)).await?;
    send_socket.set_broadcast(true)?;
    let send_socket = Arc::new(send_socket);

    // Receiver socket bound to 0.0.0.0 to catch all incoming broadcasts
    let recv_socket = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port)).await?;
    recv_socket.set_broadcast(true)?;

    // ── Task 1: Broadcast identity every 5 seconds ──────────────────────────────
    let id_tx = device_id.clone();
    let name_tx = device_name.clone();
    let send_socket_tx = send_socket.clone();
    tokio::spawn(async move {
        loop {
            // Include tcpPort in UDP broadcast so the phone knows where to connect
            let msg = make_identity(&id_tx, &name_tx, Some(port));
            let payload = msg.as_bytes();
            for target in &[
                SocketAddrV4::new(Ipv4Addr::BROADCAST, port),
                SocketAddrV4::new(Ipv4Addr::new(192, 168, 71, 255), port),
            ] {
                match send_socket_tx.send_to(payload, target).await {
                    Ok(_) => {
                        if *target.ip() == std::net::Ipv4Addr::BROADCAST {
                            println!("OpenL1nked: UDP broadcast packet sent: {}", msg);
                        }
                    }
                    Err(e) => eprintln!("OpenL1nked: UDP broadcast error: {}", e),
                }
            }
            tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
        }
    });

    // ── Task 2: Receive phone UDP, connect outbound TCP → identity → TLS → identity ─
    //
    // We are TCP initiator → we are TLS SERVER
    // Protocol:
    //   1. We connect TCP
    //   2. We send identity (cleartext, no tcpPort)
    //   3. TLS handshake — we call acceptor.accept() (TLS server)
    //   4. We send identity again (over TLS, no tcpPort)
    //   5. We read phone's TLS identity
    let id_rx = device_id.clone();
    let name_rx = device_name.clone();
    let app_rx = app.clone();
    let acceptor2 = tls_acceptor.clone();
    let manager_for_discovery = manager.clone();
    tokio::spawn(async move {
        let mut buf = [0u8; 8192];
        loop {
            let (len, addr) = match recv_socket.recv_from(&mut buf).await {
                Ok(r) => r,
                Err(e) => { eprintln!("OpenL1nked: UDP recv error: {}", e); continue; }
            };
            let msg = match std::str::from_utf8(&buf[..len]) {
                Ok(s) => s.to_string(),
                Err(_) => continue,
            };
            let packet: IdentityPacket = match serde_json::from_str(&msg) {
                Ok(p) => p,
                Err(_) => continue,
            };
            if packet.body.device_id == id_rx { continue; }

            println!("OpenL1nked: Discovered '{}' at {}", packet.body.device_name, addr);
            let _ = app_rx.emit("device-discovered", packet.body.clone());

            let phone_ip = addr.ip();
            let phone_tcp_port = packet.body.tcp_port.unwrap_or(1716);
            let my_id = id_rx.clone();
            let my_name = name_rx.clone();
            let acceptor = acceptor2.clone();
            let id_rx_clone = packet.body.device_id.clone();
            let manager_clone = manager_for_discovery.clone();
            let app_rx_inner = app_rx.clone();

            tokio::spawn(async move {
                println!("OpenL1nked: Outbound TCP → {}:{}", phone_ip, phone_tcp_port);
                let tcp = match tokio::net::TcpStream::connect((phone_ip, phone_tcp_port)).await {
                    Ok(s) => s,
                    Err(e) => { eprintln!("OpenL1nked: TCP connect failed: {}", e); return; }
                };

                // Step 2: Send cleartext identity (no tcpPort in TCP identity)
                let plain_id = format!("{}\n", make_identity(&my_id, &my_name, None));
                let mut tcp = tcp;
                if let Err(e) = tcp.write_all(plain_id.as_bytes()).await {
                    eprintln!("OpenL1nked: Cleartext identity send failed: {}", e); return;
                }
                println!("OpenL1nked: Sent cleartext identity (outbound)");

                // Step 3: TLS — we are TCP initiator → TLS SERVER
                println!("OpenL1nked: TLS accept (outbound, we=TLS server)…");
                let mut tls = match acceptor.accept(tcp).await {
                    Ok(s) => { println!("OpenL1nked: ✓ TLS established (outbound)"); s }
                    Err(e) => { eprintln!("OpenL1nked: TLS accept failed (outbound): {}", e); return; }
                };

                // Step 4: Send identity again over TLS (no tcpPort)
                let tls_id = format!("{}\n", make_identity(&my_id, &my_name, None));
                if let Err(e) = tls.write_all(tls_id.as_bytes()).await {
                    eprintln!("OpenL1nked: TLS identity send failed: {}", e); return;
                }
                println!("OpenL1nked: Sent TLS identity (outbound) — phone should now show desktop!");

                let peer_certs = tls.get_ref().1.peer_certificates();
                let fingerprint = if let Some(certs) = peer_certs {
                    if let Some(cert) = certs.first() {
                        use sha2::{Sha256, Digest};
                        let mut hasher = Sha256::new();
                        hasher.update(cert.as_ref());
                        hex::encode(hasher.finalize())
                    } else { String::new() }
                } else { String::new() };

                // Step 5: Keep connection alive, read incoming packets
                let (reader, mut writer) = tokio::io::split(tls);
                let mut buf_reader = BufReader::new(reader);
                let mut line = String::new();

                let mut mgr = manager_clone.write().await;
                let is_paired = mgr.is_paired(&packet.body.device_id);
                let mut rx = mgr.broadcast_tx.subscribe();
                mgr.add_active_device(crate::network::manager::ConnectedDevice {
                    device_id: packet.body.device_id.clone(),
                    device_name: packet.body.device_name.clone(),
                    is_paired,
                    ip: phone_ip.to_string(),
                    cert_fingerprint: fingerprint,
                });
                drop(mgr);

                let app_tx = app_rx_inner.clone();
                let filter_id = packet.body.device_id.clone();
                tokio::spawn(async move {
                    while let Ok((target_id, msg)) = rx.recv().await {
                        if target_id == filter_id {
                            let _ = writer.write_all(msg.as_bytes()).await;
                        }
                    }
                });

                loop {
                    line.clear();
                    match buf_reader.read_line(&mut line).await {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            let trimmed = line.trim();
                            if !trimmed.is_empty() {
                                println!("OpenL1nked: Received (outbound TLS): {}", trimmed);
                                let payload = serde_json::json!({
                                    "device_id": id_rx_clone,
                                    "packet": trimmed.to_string()
                                });
                                let _ = app_tx.emit("packet-received", payload);
                            }
                        }
                    }
                }
                println!("OpenL1nked: Outbound connection closed");
            });
        }
    });

    // ── Task 3: Inbound TCP from phone → read phone identity → TLS → send identity ─
    //
    // Phone is TCP initiator → Phone is TLS SERVER
    // We are TCP acceptor   → We are TLS CLIENT
    // Protocol:
    //   1. Phone connects TCP
    //   2. Phone sends identity (cleartext)
    //   3. We READ phone's identity
    //   4. TLS handshake — we call connector.connect() (TLS client)
    //   5. We send our identity over TLS
    //   6. We read phone's TLS identity
    let id_tcp = device_id.clone();
    let name_tcp = device_name.clone();
    let connector3 = tls_connector.clone();
    tokio::spawn(async move {
        let listener = match tokio::net::TcpListener::bind(("0.0.0.0", port)).await {
            Ok(l) => { println!("OpenL1nked: TCP listener on 0.0.0.0:{}", port); l }
            Err(e) => { eprintln!("OpenL1nked: TCP bind failed: {}", e); return; }
        };
        loop {
            let (mut tcp, peer) = match listener.accept().await {
                Ok(r) => r,
                Err(e) => { eprintln!("OpenL1nked: TCP accept error: {}", e); continue; }
            };
            println!("OpenL1nked: Inbound TCP from {}", peer);
            let my_id = id_tcp.clone();
            let my_name = name_tcp.clone();
            let connector = connector3.clone();
            let manager_clone = manager.clone();
            let app_clone = app.clone();

            tokio::spawn(async move {
                // Step 2+3: Read phone's cleartext identity carefully (no buffering to avoid eating TLS ClientHello)
                let mut phone_identity_line = String::new();
                loop {
                    let mut byte = [0u8; 1];
                    let mut tcp_stream = &mut tcp;
                    if tokio::io::AsyncReadExt::read_exact(&mut tcp_stream, &mut byte).await.is_err() {
                        break;
                    }
                    let b = byte[0];
                    phone_identity_line.push(b as char);
                    if b == b'\n' {
                        break;
                    }
                }
                
                if phone_identity_line.is_empty() {
                    eprintln!("OpenL1nked: Inbound: EOF before identity");
                    return;
                }
                println!("OpenL1nked: Received cleartext identity from phone: {}", phone_identity_line.trim());

                // Step 4: TLS — we are TCP acceptor → TLS CLIENT
                let server_name = rustls::pki_types::ServerName::try_from("openl1nked")
                    .expect("invalid server name");
                println!("OpenL1nked: TLS connect (inbound, we=TLS client)…");
                let mut tls = match connector.connect(server_name, tcp).await {
                    Ok(s) => { println!("OpenL1nked: ✓ TLS established (inbound)"); s }
                    Err(e) => { eprintln!("OpenL1nked: TLS connect failed (inbound): {}", e); return; }
                };

                // Step 5: Send our identity over TLS (no tcpPort)
                let tls_id = format!("{}\n", make_identity(&my_id, &my_name, None));
                if let Err(e) = tls.write_all(tls_id.as_bytes()).await {
                    eprintln!("OpenL1nked: TLS identity send failed (inbound): {}", e); return;
                }
                println!("OpenL1nked: Sent TLS identity (inbound) — phone should now show desktop!");

                // Step 6: Keep alive, read messages
                let peer_certs = tls.get_ref().1.peer_certificates();
                let fingerprint = if let Some(certs) = peer_certs {
                    if let Some(cert) = certs.first() {
                        use sha2::{Sha256, Digest};
                        let mut hasher = Sha256::new();
                        hasher.update(cert.as_ref());
                        hex::encode(hasher.finalize())
                    } else { String::new() }
                } else { String::new() };

                let (reader, mut writer) = tokio::io::split(tls);
                let mut buf_reader = BufReader::new(reader);
                let mut line = String::new();

                // For inbound, we need to parse the identity packet to get the device ID
                let inbound_packet: Result<IdentityPacket, _> = serde_json::from_str(&phone_identity_line);
                if let Ok(p) = inbound_packet {
                    let inbound_device_id = p.body.device_id.clone();
                    let mut mgr = manager_clone.write().await;
                    let is_paired = mgr.is_paired(&p.body.device_id);
                    let mut rx = mgr.broadcast_tx.subscribe();
                    mgr.add_active_device(crate::network::manager::ConnectedDevice {
                        device_id: p.body.device_id.clone(),
                        device_name: p.body.device_name.clone(),
                        is_paired,
                        ip: peer.ip().to_string(),
                        cert_fingerprint: fingerprint,
                    });
                    drop(mgr);
                    
                    println!("OpenL1nked: Emitting device-discovered for {}", p.body.device_name);
                    let _ = app_clone.emit("device-discovered", p.body.clone());

                    let app_tx = app_clone.clone();
                    let filter_id = p.body.device_id.clone();
                    tokio::spawn(async move {
                        while let Ok((target_id, msg)) = rx.recv().await {
                            if target_id == filter_id {
                                let _ = writer.write_all(msg.as_bytes()).await;
                            }
                        }
                    });

                    loop {
                        line.clear();
                        match buf_reader.read_line(&mut line).await {
                            Ok(0) | Err(_) => break,
                            Ok(_) => {
                                let trimmed = line.trim();
                                if !trimmed.is_empty() {
                                    println!("OpenL1nked: Received (inbound TLS): {}", trimmed);
                                    let payload = serde_json::json!({
                                        "device_id": inbound_device_id,
                                        "packet": trimmed.to_string()
                                    });
                                    let _ = app_tx.emit("packet-received", payload);
                                }
                            }
                        }
                    }
                }
                println!("OpenL1nked: Inbound connection closed");
            });
        }
    });

    println!("OpenL1nked: Discovery started (IP: {}, port: {})", local_ip, port);
    Ok(())
}
