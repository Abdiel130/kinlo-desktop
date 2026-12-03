// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Búsqueda del celular mientras la PC muestra el QR.
//!
//! El celular que escaneó el código responde solo a sondeos `pair:<esta PC>` y solo acepta el
//! certificado de esta PC. Si el sondeo no llega (difusión bloqueada), se barre la subred.

use std::net::SocketAddr;
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::time::{Instant, sleep};

use super::Internal;
use super::connection::Connection;
use super::session::{self, SessionEnd};
use crate::discovery;
use crate::identity::Fingerprint;
use crate::pairing::{CODE_LIFETIME_SECS, PairingCode};
use crate::transport::Transport;

const PROBE_WAIT: Duration = Duration::from_millis(1500);
/// Con alguien frente al QR, el barrido de respaldo puede repetirse más seguido.
const SWEEP_EVERY: Duration = Duration::from_secs(20);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
const IDLE_PAUSE: Duration = Duration::from_millis(500);

/// Muestra códigos nuevos y busca al celular hasta vincular o hasta que se cancele.
pub async fn run(transport: Transport, internal: mpsc::UnboundedSender<Internal>) {
    let pc = transport.identity().fingerprint;
    let target = format!("pair:{}", pc.short_id());
    loop {
        let code = match PairingCode::new(pc) {
            Ok(code) => code,
            Err(error) => {
                log::error!("emparejamiento: {error}");
                return;
            }
        };
        let _ = internal.send(Internal::PairingCode(code.payload.clone()));
        let deadline = Instant::now() + Duration::from_secs(CODE_LIFETIME_SECS as u64);
        let mut last_sweep: Option<Instant> = None;
        'code: while Instant::now() < deadline {
            let nets = discovery::local_networks();
            let mut candidates: Vec<SocketAddr> = discovery::probe(&target, &nets, PROBE_WAIT)
                .await
                .into_iter()
                .map(|answer| answer.addr)
                .collect();
            let sweep_due = last_sweep.is_none_or(|at| at.elapsed() >= SWEEP_EVERY);
            if candidates.is_empty() && sweep_due && !nets.is_empty() {
                last_sweep = Some(Instant::now());
                candidates = discovery::sweep(&nets).await;
            }
            for addr in candidates {
                match try_pair(&transport, addr, &code, &internal).await {
                    Ok(()) => return,
                    // El código ya se usó con una prueba incorrecta: se cambia por uno nuevo.
                    Err(SessionEnd::BadProof) => break 'code,
                    Err(end) => log::debug!("emparejamiento con {addr}: {end}"),
                }
            }
            sleep(IDLE_PAUSE).await;
        }
    }
}

async fn try_pair(
    transport: &Transport,
    addr: SocketAddr,
    code: &PairingCode,
    internal: &mpsc::UnboundedSender<Internal>,
) -> Result<(), SessionEnd> {
    let (stream, phone) = transport
        .connect(addr, None, CONNECT_TIMEOUT)
        .await
        .map_err(SessionEnd::Network)?;
    let mut conn = Connection::new(stream);
    let first = session::greet(&mut conn, &session::our_hello()).await?;
    let welcome = if first.paired {
        // Ya nos tenía vinculados (por ejemplo, una PC que pide QR en cada sesión).
        first
    } else {
        let _ = internal.send(Internal::PairingLinking(first.name.clone()));
        let pc: Fingerprint = transport.identity().fingerprint;
        session::pair(&mut conn, &code.secret, pc, phone)
            .await
            .inspect_err(|_| {
                // La UI ya mostraba «vinculando»: que vuelva a esperar.
                let _ = internal.send(Internal::PairingFailed);
            })?
    };
    let _ = internal.send(Internal::PairingDone(Box::new(super::Paired {
        fingerprint: phone,
        welcome,
        addr,
        conn,
    })));
    Ok(())
}
