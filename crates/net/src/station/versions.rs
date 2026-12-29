//! Asks the server which versions there are.

use std::task::Poll;
use std::time::Duration;

use futures_util::StreamExt;
use protocol::versions::{self, Versions};
use tokio::sync::oneshot::{self, error::TryRecvError};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tracing::debug;

use super::online::Failure;
use super::{StationError, address, web_socket};

/// The server may have to ask elsewhere first.
const PATIENCE: Duration = Duration::from_secs(10);

/// What the server tells of its version and of the releases.
#[derive(Debug)]
pub struct Question(oneshot::Receiver<Versions>);

impl Question {
    /// `server` is its public address. Returns at once.
    pub fn ask(server: &str) -> Result<Self, StationError> {
        let server = address(server)?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let (sender, answer) = oneshot::channel();
        std::thread::Builder::new()
            .name("versions".into())
            .spawn(move || {
                let asked = async { timeout(PATIENCE, ask_versions(&server)).await };
                match runtime.block_on(asked) {
                    Ok(Ok(versions)) => drop(sender.send(versions)),
                    Ok(Err(e)) => debug!("the server tells no version: {e}"),
                    Err(_) => debug!("the server takes too long to tell its version"),
                }
            })?;
        Ok(Self(answer))
    }

    /// Ready with nothing when the server cannot be reached, or is too old to answer.
    pub fn read(&mut self) -> Poll<Option<Versions>> {
        match self.0.try_recv() {
            Ok(versions) => Poll::Ready(Some(versions)),
            Err(TryRecvError::Empty) => Poll::Pending,
            Err(TryRecvError::Closed) => Poll::Ready(None),
        }
    }
}

async fn ask_versions(server: &str) -> Result<Versions, Failure> {
    let mut socket = web_socket(server, versions::PATH).await?;
    while let Some(message) = socket.next().await {
        if let Message::Text(text) = message? {
            return Ok(serde_json::from_str(&text)?);
        }
    }
    Err("the connection ended".into())
}
