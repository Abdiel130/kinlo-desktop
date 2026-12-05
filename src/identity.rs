// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Identidad de esta PC: un certificado autofirmado con llave ECDSA P-256 y su huella.
//!
//! La huella (`SHA-256` del certificado DER) es la identidad de cada equipo en el protocolo.

use std::fmt;
use std::path::Path;

use data_encoding::{BASE32_NOPAD, HEXLOWER};
use sha2::{Digest, Sha256};

use crate::store::{self, StoreError};

const CERT_FILE: &str = "identity.crt";
const KEY_FILE: &str = "identity.key";
/// Nombre dentro del certificado; no se valida en ningún lado, solo ayuda a reconocerlo.
const SUBJECT: &str = "kinlo-desktop";
/// Caracteres hex que forman el identificador corto de los sondeos UDP.
const SHORT_ID_CHARS: usize = 16;

#[derive(Debug, thiserror::Error)]
pub enum IdentityError {
    #[error("no se pudo generar el certificado: {0}")]
    Generate(#[from] rcgen::Error),
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Huella de un certificado: `SHA-256` de su forma DER.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Fingerprint([u8; 32]);

impl Fingerprint {
    pub fn of_cert(der: &[u8]) -> Self {
        Self(Sha256::digest(der).into())
    }

    /// Hex en minúsculas (64 caracteres): la forma del protocolo.
    pub fn hex(&self) -> String {
        HEXLOWER.encode(&self.0)
    }

    /// Base32 sin relleno (52 caracteres): la forma del QR.
    pub fn base32(&self) -> String {
        BASE32_NOPAD.encode(&self.0)
    }

    /// Primeros 16 hex: lo que viaja en los sondeos UDP.
    pub fn short_id(&self) -> String {
        let mut hex = self.hex();
        hex.truncate(SHORT_ID_CHARS);
        hex
    }

    pub fn from_hex(text: &str) -> Option<Self> {
        let bytes = HEXLOWER.decode(text.as_bytes()).ok()?;
        Some(Self(bytes.try_into().ok()?))
    }
}

impl fmt::Debug for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Fingerprint({})", self.short_id())
    }
}

/// Certificado y llave de esta PC.
#[derive(Clone)]
pub struct Identity {
    pub cert_der: Vec<u8>,
    /// Llave privada en PKCS#8 DER.
    pub key_der: Vec<u8>,
    pub fingerprint: Fingerprint,
}

impl Identity {
    /// Carga la identidad guardada o crea una nueva la primera vez.
    pub fn load_or_create(dir: &Path) -> Result<Self, IdentityError> {
        let cert_path = dir.join(CERT_FILE);
        let key_path = dir.join(KEY_FILE);
        if let (Some(cert_der), Some(key_der)) =
            (store::read_file(&cert_path)?, store::read_file(&key_path)?)
        {
            return Ok(Self::from_parts(cert_der, key_der));
        }
        let identity = Self::generate()?;
        // La llave primero y privada: si se corta a la mitad, se vuelve a generar todo.
        store::write_private(&key_path, &identity.key_der)?;
        store::write_private(&cert_path, &identity.cert_der)?;
        Ok(identity)
    }

    /// Identidad nueva en memoria.
    pub fn generate() -> Result<Self, IdentityError> {
        let certified = rcgen::generate_simple_self_signed(vec![SUBJECT.to_owned()])?;
        Ok(Self::from_parts(
            certified.cert.der().to_vec(),
            certified.signing_key.serialize_der(),
        ))
    }

    fn from_parts(cert_der: Vec<u8>, key_der: Vec<u8>) -> Self {
        let fingerprint = Fingerprint::of_cert(&cert_der);
        Self {
            cert_der,
            key_der,
            fingerprint,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_forms_have_protocol_lengths() {
        let fp = Fingerprint::of_cert(b"certificado");
        assert_eq!(fp.hex().len(), 64);
        assert_eq!(fp.base32().len(), 52);
        assert_eq!(fp.short_id().len(), 16);
        assert_eq!(Fingerprint::from_hex(&fp.hex()), Some(fp));
        assert_eq!(Fingerprint::from_hex("zz"), None);
    }

    #[test]
    fn identity_survives_a_restart() {
        let dir = store::tests::temp_dir("identity");
        let first = Identity::load_or_create(&dir).expect("crear");
        let again = Identity::load_or_create(&dir).expect("cargar");
        assert_eq!(first.fingerprint, again.fingerprint);
        assert_eq!(first.key_der, again.key_der);
    }
}
