//! The way through the server, for phones that cannot reach this computer.

use std::net::SocketAddr;
use std::time::Duration;

use protocol::race::{decode, encode};
use protocol::relay::{RelayTicket, Relayed};
use quinn::Connection;
use tokio::sync::{mpsc, watch};
use tokio::time::{sleep, timeout};
use tracing::{debug, info};

use super::online::{Failure, PATIENCE, connect};
use super::peers::Datagram;
use crate::wire::{self, RELAY_ALPN};

const RETRY: Duration = Duration::from_secs(5);

/// Open now.
#[derive(Clone, Debug)]
pub(super) struct Relay {
    /// Where phones write, as this computer sees it.
    pub(super) address: SocketAddr,
    /// The same as the server sees it.
    pub(super) public: Option<SocketAddr>,
    connection: Connection,
}

impl Relay {
    /// Lost if it is too large, like any datagram.
    pub(super) fn send(&self, phone: SocketAddr, contents: Vec<u8>) {
        let packet = Relayed { phone, contents };
        let _ = self.connection.send_datagram(encode(&packet).into());
    }
}

/// Keeps the relay of the last ticket open.
pub(super) async fn run(
    mut tickets: watch::Receiver<Option<RelayTicket>>,
    relay: watch::Sender<Option<Relay>>,
    received: mpsc::Sender<Datagram>,
) {
    loop {
        let ticket = tickets.borrow_and_update().clone();
        let stay = async {
            let Some(ticket) = ticket else {
                return std::future::pending().await;
            };
            loop {
                if let Err(e) = carry(&ticket, &relay, &received).await {
                    debug!("the relay is out of reach: {e}");
                }
                relay.send_replace(None);
                sleep(RETRY).await;
            }
        };
        tokio::select! {
            changed = tickets.changed() => if changed.is_err() {
                return;
            },
            () = stay => {}
        }
        relay.send_replace(None);
    }
}

async fn carry(
    ticket: &RelayTicket,
    relay: &watch::Sender<Option<Relay>>,
    received: &mpsc::Sender<Datagram>,
) -> Result<(), Failure> {
    let opening = async {
        let (endpoint, connection) = connect(
            &ticket.address,
            &ticket.certificate,
            ticket.pass,
            RELAY_ALPN,
        )
        .await?;
        let (mut sender, mut receiver) = connection.open_bi().await?;
        let accepted = async {
            wire::send(&mut sender, &ticket.pass).await?;
            wire::receive::<()>(&mut receiver).await
        };
        accepted.await.ok_or("the server refused the pass")?;
        Ok::<_, Failure>((endpoint, connection))
    };
    let (_endpoint, connection) = timeout(PATIENCE, opening).await??;
    let address = connection.remote_address();
    info!("phones can come through the server");
    relay.send_replace(Some(Relay {
        address,
        public: ticket.public,
        connection: connection.clone(),
    }));
    loop {
        let datagram = connection.read_datagram().await?;
        if let Ok(Relayed { phone, contents }) = decode(&datagram) {
            // Dropped when too many wait, like any datagram.
            let _ = received.try_send(Datagram {
                from: phone,
                to: address,
                contents,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use futures_util::StreamExt;
    use protocol::pairing::{Pass, ServerToStation, VERSION};

    use super::*;
    use crate::testing;

    #[tokio::test]
    async fn an_address_that_stays_silent_does_not_hide_the_others() {
        let (play, address) = testing::play_socket();
        let _silent = std::net::UdpSocket::bind(("::1", address.port()));
        let (server, _stop) = testing::serve_for("127.0.0.1:0".parse().unwrap(), play, address);
        let path = format!("/station/{VERSION}");
        let mut socket = testing::connect(&server, &path, &[]).await.unwrap();
        let ServerToStation::Welcome { relay: ticket, .. } = welcome(&mut socket).await else {
            panic!("a station is welcomed first");
        };
        let name = format!("localhost:{}", address.port());
        let connecting = connect(&name, &ticket.certificate, ticket.pass, RELAY_ALPN);
        let (_endpoint, connection) = timeout(Duration::from_secs(2), connecting)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(connection.remote_address(), address);
    }

    async fn welcome(socket: &mut testing::Socket) -> ServerToStation {
        let text = socket.next().await.unwrap().unwrap().into_text().unwrap();
        serde_json::from_str(&text).unwrap()
    }

    #[tokio::test]
    async fn a_wrong_pass_opens_nothing() {
        let server = testing::start_server().await;
        let path = format!("/station/{VERSION}");
        let mut socket = testing::connect(&server, &path, &[]).await.unwrap();
        let ServerToStation::Welcome { relay: ticket, .. } = welcome(&mut socket).await else {
            panic!("a station is welcomed first");
        };
        let (relay, opened) = watch::channel(None);
        let (received, _datagrams) = mpsc::channel(1);
        let wrong = RelayTicket {
            pass: Pass::new([0; 16]),
            ..ticket.clone()
        };
        assert!(carry(&wrong, &relay, &received).await.is_err());
        assert!(!opened.has_changed().unwrap());
        let right = carry(&ticket, &relay, &received);
        assert!(timeout(Duration::from_secs(1), right).await.is_err());
        assert!(opened.borrow().is_some());
    }
}
