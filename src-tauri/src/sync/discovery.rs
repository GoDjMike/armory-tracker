use std::net::SocketAddr;
use std::time::Duration;

use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use tokio::net::UdpSocket;
use tokio::sync::watch;

use crate::db::{get_config, DbPool};

pub const DISCOVERY_UDP_PORT: u16 = 8788;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DiscoveryBeacon {
    app: String,
    node_id: String,
    name: String,
    http_port: u16,
    agency_name: String,
    total_assets: i64,
}

pub fn spawn_discovery_service(
    pool: DbPool,
    local_node_id: String,
    workstation_id: String,
    http_port: u16,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    tokio::spawn(async move {
        // Try binding the well-known discovery port; fall back to ephemeral port if busy
        let socket = match UdpSocket::bind(SocketAddr::from(([0, 0, 0, 0], DISCOVERY_UDP_PORT))).await {
            Ok(s) => s,
            Err(_) => match UdpSocket::bind(SocketAddr::from(([0, 0, 0, 0], 0))).await {
                Ok(s) => s,
                Err(_) => return,
            },
        };
        let _ = socket.set_broadcast(true);

        let broadcast_target = SocketAddr::from(([255, 255, 255, 255], DISCOVERY_UDP_PORT));
        let mut interval = tokio::time::interval(Duration::from_secs(5));
        let mut recv_buf = [0u8; 2048];

        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
                _ = interval.tick() => {
                    let (agency_name, total_assets) = match pool.get() {
                        Ok(conn) => {
                            let agency = get_config(&conn, "agency_name")
                                .ok()
                                .flatten()
                                .unwrap_or_else(|| "Armory Tracker".to_string());
                            let count: i64 = conn
                                .query_row("SELECT COUNT(*) FROM assets WHERE status != 'retired'", [], |r| r.get(0))
                                .unwrap_or(0);
                            (agency, count)
                        }
                        Err(_) => ("Armory Tracker".to_string(), 0),
                    };

                    let beacon = DiscoveryBeacon {
                        app: "mo-armory".to_string(),
                        node_id: local_node_id.clone(),
                        name: workstation_id.clone(),
                        http_port,
                        agency_name,
                        total_assets,
                    };
                    if let Ok(bytes) = serde_json::to_vec(&beacon) {
                        let _ = socket.send_to(&bytes, broadcast_target).await;
                    }
                }
                recv_res = socket.recv_from(&mut recv_buf) => {
                    if let Ok((len, peer_addr)) = recv_res {
                        if let Ok(beacon) = serde_json::from_slice::<DiscoveryBeacon>(&recv_buf[..len]) {
                            if beacon.app != "mo-armory" || beacon.node_id == local_node_id || beacon.node_id.trim().is_empty() {
                                continue;
                            }
                            let peer_url = format!("http://{}:{}", peer_addr.ip(), beacon.http_port);
                            let now = Utc::now().to_rfc3339();
                            if let Ok(conn) = pool.get() {
                                let _ = conn.execute(
                                    "INSERT INTO sync_peers (
                                        node_id, name, url, discovery_source, status, last_seen_at,
                                        last_sync_at, last_pulled_seq, last_pushed_seq,
                                        remote_asset_count, last_error, enabled
                                     ) VALUES (?1, ?2, ?3, 'lan_auto', 'online', ?4, NULL, 0, 0, ?5, NULL, 1)
                                     ON CONFLICT(node_id) DO UPDATE SET
                                        name = excluded.name,
                                        url = excluded.url,
                                        status = 'online',
                                        last_seen_at = excluded.last_seen_at,
                                        remote_asset_count = excluded.remote_asset_count,
                                        last_error = NULL",
                                    params![
                                        beacon.node_id,
                                        beacon.name,
                                        peer_url,
                                        now,
                                        beacon.total_assets,
                                    ],
                                );
                            }
                        }
                    }
                }
            }
        }
    });
}
