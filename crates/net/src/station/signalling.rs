//! Keeps a connection to the server, which hands over the offers of the phones.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use protocol::pairing::{PairReply, PhoneKey, Refusal, ServerToStation, StationReply, VERSION};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{sleep, timeout};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tracing::{debug, info};

use super::{Invitation, Shared};

/// Room for an offer of a phone, once written inside another message.
const MAX_NOTICE: usize = 32_768;
const FIRST_RETRY: Duration = Duration::from_secs(1);
const LAST_RETRY: Duration = Duration::from_secs(30);
/// The server sends something every 20 seconds.
const SILENCE: Duration = Duration::from_secs(50);

pub(super) struct Offer {
    pub(super) phone: PhoneKey,
    pub(super) sdp: String,
    pub(super) reply: oneshot::Sender<PairReply>,
}

pub(super) async fn run(server: &str, shared: &Shared, offers: mpsc::Sender<Offer>) {
    // Fails only if one is already installed.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let mut retry = FIRST_RETRY;
    loop {
        let result = talk(server, shared, &offers).await;
        let last = std::mem::replace(&mut shared.lock().invitation, Invitation::Unavailable);
        if let Err(e) = result {
            debug!("the server is out of reach: {e}");
        }
        sleep(retry).await;
        retry = after(retry, &last);
    }
}

/// How long to wait the next time, when this attempt had come as far as `last`.
fn after(retry: Duration, last: &Invitation) -> Duration {
    match last {
        Invitation::Open(_) => FIRST_RETRY,
        Invitation::Unavailable => (retry * 2).min(LAST_RETRY),
    }
}

async fn talk(
    server: &str,
    shared: &Shared,
    offers: &mpsc::Sender<Offer>,
) -> Result<(), Box<dyn std::error::Error>> {
    // https becomes wss, and http becomes ws.
    let address = format!("{}/station/{VERSION}", server.replacen("http", "ws", 1));
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_NOTICE))
        .max_frame_size(Some(MAX_NOTICE));
    let connect = tokio_tungstenite::connect_async_with_config(address, Some(config), true);
    let (mut socket, _) = timeout(SILENCE, connect).await??;
    let (replies, mut ready) = mpsc::channel::<StationReply>(16);
    loop {
        let message = tokio::select! {
            Some(reply) = ready.recv() => {
                socket.send(Message::text(serde_json::to_string(&reply)?)).await?;
                continue;
            }
            message = timeout(SILENCE, socket.next()) => match message? {
                Some(message) => message?,
                None => return Ok(()),
            },
        };
        let Message::Text(text) = message else {
            continue;
        };
        match serde_json::from_str(&text)? {
            ServerToStation::Welcome { token } => {
                info!("phones can join");
                shared.lock().invitation = Invitation::Open(format!("{server}/#{token}"));
            }
            ServerToStation::Offer {
                exchange,
                phone,
                sdp,
            } => {
                let (reply, answer) = oneshot::channel();
                let _ = offers.try_send(Offer { phone, sdp, reply });
                let replies = replies.clone();
                tokio::spawn(async move {
                    // An offer that was dropped gets no answer from the peers.
                    let reply = answer.await.unwrap_or(PairReply::Refused {
                        reason: Refusal::Silent,
                    });
                    let _ = replies.send(StationReply { exchange, reply }).await;
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_that_stays_away_is_asked_less_and_less() {
        let away = Invitation::Unavailable;
        let mut waits = vec![FIRST_RETRY];
        for _ in 0..6 {
            waits.push(after(waits[waits.len() - 1], &away));
        }
        assert_eq!(
            waits.iter().map(Duration::as_secs).collect::<Vec<_>>(),
            [1, 2, 4, 8, 16, 30, 30]
        );
        let back = Invitation::Open(String::new());
        assert_eq!(after(LAST_RETRY, &back), FIRST_RETRY);
    }
}
