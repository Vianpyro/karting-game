//! Stands before several servers, so that a new one replaces another without cutting its races. It
//! holds the public ports and decides nothing about a race, so it rarely has to be replaced.

pub(crate) mod frame;
mod servers;

use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use protocol::relay::is_webrtc;
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::Semaphore;
use tokio::time::{Instant, sleep, timeout};
use tracing::{info, warn};

use frame::{Frame, announcement, note, packet, server_asked};
use servers::Servers;

/// More than a datagram of any network.
const LARGEST: usize = 2_048;
/// Connections to the page. All stations and their phones need far fewer.
const VISITORS: usize = 1_024;
const PATIENCE: Duration = Duration::from_secs(5);

#[derive(Debug)]
pub struct Front {
    /// Where the web proxy connects.
    pub web: TcpListener,
    /// The port of the races.
    pub play: UdpSocket,
    /// Where servers announce themselves. Nobody else may reach it.
    pub servers: UdpSocket,
}

impl Front {
    /// Runs until `stop` ends.
    pub async fn run(self, stop: impl Future<Output = ()>) {
        let Self {
            web,
            play,
            servers: back,
        } = self;
        let servers = Arc::new(Known::default());
        tokio::select! {
            () = stop => {}
            () = inwards(&play, &back, &servers) => {}
            () = outwards(&back, &play, &servers) => {}
            () = visitors(web, servers.clone()) => {}
        }
    }
}

type Known = Mutex<Servers>;

fn with<T>(servers: &Known, read: impl FnOnce(&mut Servers) -> T) -> T {
    read(&mut servers.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Takes the packets of the clients to the servers.
async fn inwards(play: &UdpSocket, back: &UdpSocket, servers: &Known) {
    let mut buffer = [0; LARGEST];
    loop {
        // An error is about a client that has left.
        let Ok((length, client)) = play.recv_from(&mut buffer).await else {
            continue;
        };
        let received = &buffer[..length];
        let to: Vec<SocketAddr> = with(servers, |servers| {
            if is_webrtc(received) {
                servers.all().collect()
            } else {
                servers.find(server_asked(received)).into_iter().collect()
            }
        });
        let frame = packet(client, received);
        for server in to {
            // Lost like any datagram, here and below.
            let _ = back.send_to(&frame, server).await;
        }
    }
}

/// Takes the packets of the servers to the clients, and hears their announcements.
async fn outwards(back: &UdpSocket, play: &UdpSocket, servers: &Known) {
    let mut buffer = [0; LARGEST];
    loop {
        let Ok((length, server)) = back.recv_from(&mut buffer).await else {
            continue;
        };
        match Frame::read(&buffer[..length]) {
            Some(Frame::Packet { client, contents }) => {
                if with(servers, |servers| servers.has(server)) {
                    let _ = play.send_to(contents, client).await;
                }
            }
            Some(Frame::Note(content)) => {
                let Some(announcement) = announcement(content) else {
                    warn!(%server, "a server of another version");
                    continue;
                };
                let place = with(servers, |servers| {
                    if !servers.has(server) {
                        info!(%server, "a server is ready");
                    }
                    servers.hear(server, announcement, Instant::now())
                });
                let _ = back.send_to(&note(&place), server).await;
            }
            None => {}
        }
    }
}

/// Connects each visitor of the page to the newest server.
async fn visitors(web: TcpListener, servers: Arc<Known>) {
    let places = Arc::new(Semaphore::new(VISITORS));
    loop {
        let Ok(place) = places.clone().acquire_owned().await else {
            return;
        };
        let Ok((mut visitor, _)) = web.accept().await else {
            // Out of files, most likely.
            sleep(Duration::from_millis(100)).await;
            continue;
        };
        let Some(server) = with(&servers, |servers| servers.web()) else {
            continue;
        };
        tokio::spawn(async move {
            let _place = place;
            let connecting = timeout(PATIENCE, TcpStream::connect(server));
            if let Ok(Ok(mut server)) = connecting.await {
                let _ = visitor.set_nodelay(true);
                let _ = server.set_nodelay(true);
                let _ = tokio::io::copy_bidirectional(&mut visitor, &mut server).await;
            }
        });
    }
}
