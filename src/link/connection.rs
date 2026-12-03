// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Una conexión con marcos: escribe en orden y lee en una tarea aparte, para que esperar un
//! mensaje nunca pierda bytes a la mitad de un marco si se cancela la espera.

use std::time::Duration;

use tokio::io::{ReadHalf, WriteHalf, split};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::timeout;

use crate::protocol::frame::{FrameError, read_frame, write_frame};
use crate::protocol::message::{Envelope, Message};
use crate::transport::{ConnectError, Stream};

/// Marcos que el lector deja listos antes de esperar a que se consuman.
const INBOX: usize = 32;

/// Por qué terminó la lectura.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReadEnd {
    #[error("el celular cerró la conexión")]
    Closed,
    #[error("{0}")]
    Network(ConnectError),
    #[error("protocolo: {0}")]
    Protocol(String),
}

impl From<FrameError> for ReadEnd {
    fn from(error: FrameError) -> Self {
        match error {
            FrameError::Io(io) => Self::Network(ConnectError::from_io(&io)),
            other => Self::Protocol(other.to_string()),
        }
    }
}

pub struct Connection {
    writer: WriteHalf<Stream>,
    inbox: mpsc::Receiver<Result<Envelope, ReadEnd>>,
    reader: JoinHandle<()>,
    next_id: u64,
}

impl Connection {
    pub fn new(stream: Stream) -> Self {
        let (read_half, writer) = split(stream);
        let (tx, inbox) = mpsc::channel(INBOX);
        let reader = tokio::spawn(read_loop(read_half, tx));
        Self {
            writer,
            inbox,
            reader,
            next_id: 0,
        }
    }

    /// Envía un mensaje y devuelve su `id`.
    pub async fn send(&mut self, message: &Message, re: Option<u64>) -> Result<u64, ReadEnd> {
        self.next_id += 1;
        let envelope = message.envelope(self.next_id, re);
        write_frame(&mut self.writer, &envelope).await?;
        Ok(self.next_id)
    }

    /// Siguiente marco. Es seguro cancelarlo: el marco sigue esperando en el buzón.
    pub async fn recv(&mut self) -> Result<Envelope, ReadEnd> {
        self.inbox.recv().await.unwrap_or(Err(ReadEnd::Closed))
    }

    /// Siguiente marco con plazo; `None` si se acabó el tiempo.
    pub async fn recv_within(&mut self, limit: Duration) -> Option<Result<Envelope, ReadEnd>> {
        timeout(limit, self.recv()).await.ok()
    }

    /// Despide con `sys.bye` sin esperar a que el otro lado lo lea.
    pub async fn close_with(mut self, reason: &str) {
        let _ = timeout(
            Duration::from_secs(1),
            self.send(&Message::bye(reason), None),
        )
        .await;
        let _ = timeout(Duration::from_secs(1), shutdown(&mut self.writer)).await;
    }
}

async fn shutdown(writer: &mut WriteHalf<Stream>) {
    use tokio::io::AsyncWriteExt;
    let _ = writer.shutdown().await;
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.reader.abort();
    }
}

async fn read_loop(mut reader: ReadHalf<Stream>, tx: mpsc::Sender<Result<Envelope, ReadEnd>>) {
    loop {
        let item = match read_frame(&mut reader).await {
            Ok(Some(envelope)) => Ok(envelope),
            Ok(None) => Err(ReadEnd::Closed),
            Err(error) => Err(ReadEnd::from(error)),
        };
        let done = item.is_err();
        if tx.send(item).await.is_err() || done {
            return;
        }
    }
}
