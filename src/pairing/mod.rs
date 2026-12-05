// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Emparejamiento: el código de un solo uso que la PC muestra y que el celular escanea, y las
//! pruebas con las que los dos demuestran que lo conocen.

pub mod qr;

use data_encoding::{BASE32_NOPAD, HEXLOWER};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use crate::identity::Fingerprint;

/// Segundos que vive un código antes de renovarse.
pub const CODE_LIFETIME_SECS: i32 = 60;
/// Bytes del secreto: 128 bits.
const SECRET_BYTES: usize = 16;
const PROOF_LABEL: &str = "kinlo-pair-v1";

#[derive(Debug, thiserror::Error)]
#[error("el sistema no entregó números aleatorios")]
pub struct RandomError;

/// Lo que viaja dentro del QR y el secreto que respalda a ese código.
#[derive(Clone, PartialEq, Eq)]
pub struct PairingCode {
    pub payload: String,
    pub secret: [u8; SECRET_BYTES],
}

impl std::fmt::Debug for PairingCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // El secreto no se escribe nunca en registros.
        f.write_str("PairingCode(…)")
    }
}

impl PairingCode {
    /// Código nuevo para esta PC, con un secreto aleatorio.
    pub fn new(pc: Fingerprint) -> Result<Self, RandomError> {
        let mut secret = [0u8; SECRET_BYTES];
        fill_random(&mut secret)?;
        Ok(Self::with_secret(pc, secret))
    }

    pub fn with_secret(pc: Fingerprint, secret: [u8; SECRET_BYTES]) -> Self {
        let payload = format!("KINLO:1:{}:{}", pc.base32(), BASE32_NOPAD.encode(&secret));
        Self { payload, secret }
    }
}

/// Prueba de la PC: atada a las dos huellas que vio en TLS.
pub fn pc_proof(secret: &[u8], pc: Fingerprint, phone: Fingerprint) -> String {
    proof(secret, "pc", pc, phone)
}

/// Prueba que debe mandar el celular (la calcula el celular; aquí, solo el de prueba).
#[cfg(test)]
pub fn phone_proof(secret: &[u8], phone: Fingerprint, pc: Fingerprint) -> String {
    proof(secret, "phone", phone, pc)
}

/// Compara una prueba recibida en tiempo constante.
pub fn verify_phone_proof(secret: &[u8], phone: Fingerprint, pc: Fingerprint, proof: &str) -> bool {
    let Ok(received) = HEXLOWER.decode(proof.as_bytes()) else {
        return false;
    };
    mac(secret, "phone", phone, pc)
        .verify_slice(&received)
        .is_ok()
}

fn proof(secret: &[u8], role: &str, own: Fingerprint, other: Fingerprint) -> String {
    HEXLOWER.encode(&mac(secret, role, own, other).finalize().into_bytes())
}

fn mac(secret: &[u8], role: &str, own: Fingerprint, other: Fingerprint) -> Hmac<Sha256> {
    // HMAC acepta llaves de cualquier largo: esto no falla.
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(secret)
        .unwrap_or_else(|_| unreachable!("HMAC acepta cualquier largo de llave"));
    let message = format!("{PROOF_LABEL}|{role}|{}|{}", own.hex(), other.hex());
    mac.update(message.as_bytes());
    mac
}

/// Bytes aleatorios del sistema, con el mismo generador que usa TLS.
pub fn fill_random(out: &mut [u8]) -> Result<(), RandomError> {
    rustls::crypto::ring::default_provider()
        .secure_random
        .fill(out)
        .map_err(|_| RandomError)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fps() -> (Fingerprint, Fingerprint) {
        (Fingerprint::of_cert(b"pc"), Fingerprint::of_cert(b"phone"))
    }

    #[test]
    fn code_has_protocol_shape_and_fits_in_a_qr() {
        let (pc, _) = fps();
        let code = PairingCode::new(pc).expect("aleatorio");
        let parts: Vec<&str> = code.payload.split(':').collect();
        assert_eq!(parts, ["KINLO", "1", &pc.base32(), parts[3]]);
        assert_eq!(parts[3].len(), 26);
        let shape = qr::shape(&code.payload).expect("debe caber");
        assert!(shape.modules <= 45, "muy denso: {}", shape.modules);
    }

    #[test]
    fn codes_never_repeat() {
        let (pc, _) = fps();
        assert_ne!(
            PairingCode::new(pc).expect("a"),
            PairingCode::new(pc).expect("b")
        );
    }

    /// Vector compartido con la prueba de Android: los dos lados deben calcular lo mismo.
    #[test]
    fn proofs_match_the_shared_vector() {
        let (pc, phone) = fps();
        let secret = [7u8; 16];
        let pc_side = pc_proof(&secret, pc, phone);
        let phone_side = phone_proof(&secret, phone, pc);
        assert_eq!(
            pc_side,
            "fbb7b780aa090aa28647784a9a84429882adb1dd537de8e6b1bac02f3dc8903d"
        );
        assert_eq!(
            phone_side,
            "d793caf5ee27abbaf7022834a7fd3c77640923e1732e24ee835ece496ddcfdc4"
        );
        assert_eq!(
            pc.base32(),
            "3BDDXU52JMIOLELPMX5HWDA7T6I7M7FEBTBFWSEBB6ZPLIZUASEA"
        );
        assert_ne!(pc_side, phone_side);
        assert!(verify_phone_proof(&secret, phone, pc, &phone_side));
        assert!(!verify_phone_proof(&secret, phone, pc, &pc_side));
        assert!(!verify_phone_proof(&[8u8; 16], phone, pc, &phone_side));
        assert!(!verify_phone_proof(&secret, phone, pc, "no-es-hex"));
    }
}
