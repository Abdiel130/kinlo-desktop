// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Descubrimiento del celular en la red local, sin escuchar en ningún puerto fijo de la PC:
//! sondeo UDP por difusión (el celular responde por unicast) y barrido de la subred.

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::Duration;

use futures_util::{StreamExt, stream};
use serde::{Deserialize, Serialize};
use tokio::net::{TcpStream, UdpSocket};
use tokio::time::{Instant, timeout, timeout_at};

use crate::protocol::PHONE_PORT;

/// Tamaño máximo de un datagrama de descubrimiento.
const MAX_DATAGRAM: usize = 512;
/// Direcciones como máximo en un barrido.
pub const SWEEP_MAX_HOSTS: usize = 1024;
const SWEEP_CONCURRENCY: usize = 64;
const SWEEP_CONNECT_TIMEOUT: Duration = Duration::from_millis(350);

/// Una red local de esta PC por la que se puede buscar al celular.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct LocalNet {
    pub ip: Ipv4Addr,
    pub prefix: u8,
}

impl LocalNet {
    fn mask(&self) -> u32 {
        match self.prefix {
            0 => 0,
            p => u32::MAX << (32 - u32::from(p.min(32))),
        }
    }

    pub fn broadcast(&self) -> Ipv4Addr {
        Ipv4Addr::from(u32::from(self.ip) | !self.mask())
    }

    /// Las demás direcciones de la subred, empezando por las más cercanas a la propia y sin
    /// pasar de `SWEEP_MAX_HOSTS`. En redes muy grandes se barre solo el /22 alrededor.
    pub fn hosts(&self) -> Vec<Ipv4Addr> {
        let own = u32::from(self.ip);
        let prefix = self.prefix.max(22);
        let mask = if prefix >= 32 {
            u32::MAX
        } else {
            u32::MAX << (32 - u32::from(prefix))
        };
        let network = own & mask;
        let last = network | !mask;
        let mut hosts: Vec<u32> = (network.saturating_add(1)..last)
            .filter(|h| *h != own)
            .collect();
        hosts.sort_by_key(|h| h.abs_diff(own));
        hosts.truncate(SWEEP_MAX_HOSTS);
        hosts.into_iter().map(Ipv4Addr::from).collect()
    }
}

/// Redes locales IPv4 privadas de esta PC. Vacío = sin red local.
pub fn local_networks() -> Vec<LocalNet> {
    let Ok(interfaces) = if_addrs::get_if_addrs() else {
        return Vec::new();
    };
    let nets: BTreeSet<LocalNet> = interfaces
        .into_iter()
        .filter(|iface| !iface.is_loopback())
        .filter_map(|iface| match iface.addr {
            if_addrs::IfAddr::V4(v4) => Some(v4),
            if_addrs::IfAddr::V6(_) => None,
        })
        .filter(|v4| v4.ip.is_private() || v4.ip.is_link_local())
        .map(|v4| LocalNet {
            ip: v4.ip,
            prefix: v4.prefixlen.min(32),
        })
        .collect();
    nets.into_iter().collect()
}

#[derive(Debug, Serialize)]
struct Probe<'a> {
    kinlo: u32,
    probe: &'a str,
}

#[derive(Debug, Deserialize)]
struct Reply {
    kinlo: u32,
    id: String,
    port: u16,
}

/// Una respuesta al sondeo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// Identificador corto del celular que respondió.
    pub id: String,
    pub addr: SocketAddr,
}

/// Sondeo por difusión en cada red local. `target` es el identificador corto del celular o
/// `pair:<identificador de esta PC>`. Devuelve las respuestas que llegaron en `wait`.
pub async fn probe(target: &str, nets: &[LocalNet], wait: Duration) -> Vec<Answer> {
    let Ok(datagram) = serde_json::to_vec(&Probe {
        kinlo: 1,
        probe: target,
    }) else {
        return Vec::new();
    };
    let mut sockets = Vec::new();
    for net in nets {
        // Un socket por interfaz: en equipos con varias redes, 255.255.255.255 sale solo por una.
        let Ok(socket) = UdpSocket::bind(SocketAddrV4::new(net.ip, 0)).await else {
            continue;
        };
        if socket.set_broadcast(true).is_err() {
            continue;
        }
        for dest in [net.broadcast(), Ipv4Addr::BROADCAST] {
            let to = SocketAddrV4::new(dest, PHONE_PORT);
            if let Err(error) = socket.send_to(&datagram, to).await {
                log::debug!("sondeo por {}: {error}", net.ip);
            }
        }
        sockets.push(socket);
    }
    let deadline = Instant::now() + wait;
    let mut answers = Vec::new();
    let reads = sockets
        .iter()
        .map(|socket| collect_replies(socket, deadline));
    for found in futures_util::future::join_all(reads).await {
        for answer in found {
            if !answers.contains(&answer) {
                answers.push(answer);
            }
        }
    }
    answers
}

async fn collect_replies(socket: &UdpSocket, deadline: Instant) -> Vec<Answer> {
    let mut answers = Vec::new();
    let mut buffer = [0u8; MAX_DATAGRAM];
    while let Ok(Ok((len, from))) = timeout_at(deadline, socket.recv_from(&mut buffer)).await {
        let Ok(reply) = serde_json::from_slice::<Reply>(&buffer[..len]) else {
            continue;
        };
        if reply.kinlo != 1 || reply.port == 0 {
            continue;
        }
        answers.push(Answer {
            id: reply.id,
            addr: SocketAddr::new(from.ip(), reply.port),
        });
    }
    answers
}

/// Barrido: IPs de las redes locales con el puerto de Kinlo abierto. Solo abre y cierra TCP;
/// quien llama verifica con TLS que sea el celular correcto.
pub async fn sweep(nets: &[LocalNet]) -> Vec<SocketAddr> {
    let targets: Vec<SocketAddr> = nets
        .iter()
        .flat_map(|net| net.hosts())
        .take(SWEEP_MAX_HOSTS)
        .map(|ip| SocketAddr::new(IpAddr::V4(ip), PHONE_PORT))
        .collect();
    stream::iter(targets)
        .map(|addr| async move {
            match timeout(SWEEP_CONNECT_TIMEOUT, TcpStream::connect(addr)).await {
                Ok(Ok(_)) => Some(addr),
                _ => None,
            }
        })
        .buffer_unordered(SWEEP_CONCURRENCY)
        .filter_map(|found| async move { found })
        .collect()
        .await
}

/// Huella corta del conjunto de redes: si cambia, conviene reintentar de inmediato.
pub fn networks_signature(nets: &[LocalNet]) -> u64 {
    nets.iter().fold(0xcbf2_9ce4_8422_2325, |hash, net| {
        let value = (u64::from(u32::from(net.ip)) << 8) | u64::from(net.prefix);
        (hash ^ value).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broadcast_and_hosts_of_a_home_network() {
        let net = LocalNet {
            ip: Ipv4Addr::new(192, 168, 1, 37),
            prefix: 24,
        };
        assert_eq!(net.broadcast(), Ipv4Addr::new(192, 168, 1, 255));
        let hosts = net.hosts();
        assert_eq!(hosts.len(), 253);
        assert!(!hosts.contains(&net.ip));
        assert!(!hosts.contains(&Ipv4Addr::new(192, 168, 1, 0)));
        assert!(!hosts.contains(&Ipv4Addr::new(192, 168, 1, 255)));
        // Primero los vecinos: el celular suele tener una IP cercana.
        assert_eq!(hosts[0], Ipv4Addr::new(192, 168, 1, 36));
    }

    #[test]
    fn big_networks_are_capped() {
        let net = LocalNet {
            ip: Ipv4Addr::new(10, 20, 30, 40),
            prefix: 8,
        };
        let hosts = net.hosts();
        assert!(hosts.len() <= SWEEP_MAX_HOSTS);
        assert!(hosts.iter().all(|h| h.octets()[..2] == [10, 20]));
    }

    #[tokio::test]
    async fn probe_gets_unicast_reply() {
        // Un «celular» en localhost que responde al sondeo dirigido a él.
        let phone = UdpSocket::bind("127.0.0.1:0").await.expect("bind");
        let phone_addr = phone.local_addr().expect("addr");
        tokio::spawn(async move {
            let mut buffer = [0u8; MAX_DATAGRAM];
            if let Ok((len, from)) = phone.recv_from(&mut buffer).await {
                let text = String::from_utf8_lossy(&buffer[..len]).to_string();
                assert!(text.contains("\"probe\":\"abcd\""));
                let reply = br#"{"kinlo":1,"id":"abcd","port":47820}"#;
                let _ = phone.send_to(reply, from).await;
            }
        });
        let socket = UdpSocket::bind("127.0.0.1:0").await.expect("bind");
        let datagram = serde_json::to_vec(&Probe {
            kinlo: 1,
            probe: "abcd",
        })
        .expect("json");
        socket.send_to(&datagram, phone_addr).await.expect("send");
        let answers = collect_replies(&socket, Instant::now() + Duration::from_millis(500)).await;
        assert_eq!(
            answers,
            vec![Answer {
                id: "abcd".into(),
                addr: SocketAddr::new(phone_addr.ip(), PHONE_PORT),
            }]
        );
    }
}
