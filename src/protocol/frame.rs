// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Marcos: 4 bytes big-endian con la longitud y luego JSON en UTF-8.

use std::io;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use super::message::Envelope;

/// Tamaño máximo de un marco: 1 MiB.
pub const MAX_FRAME: usize = 1 << 20;

#[derive(Debug, thiserror::Error)]
pub enum FrameError {
    #[error("error de red: {0}")]
    Io(#[from] io::Error),
    #[error("marco de {0} bytes fuera del rango permitido")]
    BadLength(usize),
    #[error("mensaje mal formado: {0}")]
    Json(#[from] serde_json::Error),
}

/// Lee el siguiente marco. `None` si el otro lado cerró limpio entre marcos.
pub async fn read_frame<R: AsyncRead + Unpin>(
    reader: &mut R,
) -> Result<Option<Envelope>, FrameError> {
    let mut header = [0u8; 4];
    match reader.read_exact(&mut header).await {
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error.into()),
    }
    let length = u32::from_be_bytes(header) as usize;
    if length == 0 || length > MAX_FRAME {
        return Err(FrameError::BadLength(length));
    }
    let mut payload = vec![0u8; length];
    reader.read_exact(&mut payload).await?;
    Ok(Some(serde_json::from_slice(&payload)?))
}

/// Serializa un marco completo en un solo búfer: un solo registro TLS por mensaje.
pub fn encode_frame(envelope: &Envelope) -> Result<Vec<u8>, FrameError> {
    let json = serde_json::to_vec(envelope)?;
    if json.len() > MAX_FRAME {
        return Err(FrameError::BadLength(json.len()));
    }
    let mut out = Vec::with_capacity(4 + json.len());
    out.extend_from_slice(&(json.len() as u32).to_be_bytes());
    out.extend_from_slice(&json);
    Ok(out)
}

pub async fn write_frame<W: AsyncWrite + Unpin>(
    writer: &mut W,
    envelope: &Envelope,
) -> Result<(), FrameError> {
    let bytes = encode_frame(envelope)?;
    writer.write_all(&bytes).await?;
    writer.flush().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::message::Message;

    #[tokio::test]
    async fn frame_round_trip() {
        let envelope = Message::Ping.envelope(3, None);
        let bytes = encode_frame(&envelope).expect("codificar");
        // Mismo formato que verifica la prueba de Android.
        assert_eq!(&bytes[..4], &[0, 0, 0, 36]);
        assert_eq!(&bytes[4..], br#"{"id":3,"type":"sys.ping","body":{}}"#);
        let mut reader = bytes.as_slice();
        let read = read_frame(&mut reader).await.expect("leer").expect("marco");
        assert_eq!(read, envelope);
        assert!(read_frame(&mut reader).await.expect("fin").is_none());
    }

    #[tokio::test]
    async fn rejects_empty_and_huge_frames() {
        let mut empty: &[u8] = &[0, 0, 0, 0];
        assert!(matches!(
            read_frame(&mut empty).await,
            Err(FrameError::BadLength(0))
        ));
        let mut huge: &[u8] = &[0, 0x20, 0, 0];
        assert!(matches!(
            read_frame(&mut huge).await,
            Err(FrameError::BadLength(_))
        ));
    }

    #[tokio::test]
    async fn cut_frame_is_an_error_not_a_clean_close() {
        let mut cut: &[u8] = &[0, 0, 0, 10, b'{'];
        assert!(matches!(read_frame(&mut cut).await, Err(FrameError::Io(_))));
    }
}
