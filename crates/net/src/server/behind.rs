//! The UDP port of a server that stands behind the front (`crate::front`).

use std::io::{self, IoSliceMut};
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll, ready};

use quinn::udp::{RecvMeta, Transmit};
use quinn::{AsyncUdpSocket, UdpPoller};
use tokio::io::ReadBuf;
use tokio::net::{UdpSocket, lookup_host};
use tokio::sync::watch;
use tokio::time::sleep;
use tracing::{info, warn};

use crate::front::frame::{
    ANNOUNCE, Announcement, Frame, PACKET_HEADER, Place, note, packet, place,
};

/// Speaks to the clients through the front, and hears from it whether another server came.
#[derive(Debug)]
pub(super) struct Behind {
    socket: UdpSocket,
    /// None until it is found.
    front: Mutex<Option<SocketAddr>>,
    place: watch::Sender<Place>,
}

impl Behind {
    pub(super) fn new(socket: UdpSocket, place: watch::Sender<Place>) -> Self {
        Self {
            socket,
            front: Mutex::default(),
            place,
        }
    }

    fn front(&self) -> Option<SocketAddr> {
        *self.front.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Tells the front that this server is ready, again and again. `front` is a name, whose address
    /// may change.
    pub(super) async fn announce(self: Arc<Self>, front: String, server: Announcement) {
        let announcement = note(&server);
        loop {
            match lookup_host(&front).await.map(|mut found| found.next()) {
                Ok(Some(address)) => {
                    let mut known = self.front.lock().unwrap_or_else(PoisonError::into_inner);
                    *known = Some(address);
                }
                _ => warn!(front, "the front is not found"),
            }
            if let Some(front) = self.front() {
                let _ = self.socket.try_send_to(&announcement, front);
            }
            sleep(ANNOUNCE).await;
        }
    }

    fn hear(&self, new: Place) {
        self.place.send_if_modified(|place| {
            let changed = *place != new;
            if changed {
                info!(place = ?new, "the servers changed");
                *place = new;
            }
            changed
        });
    }
}

/// A full socket loses packets, like any network, so nobody waits for it.
#[derive(Debug)]
struct Writable;

impl UdpPoller for Writable {
    fn poll_writable(self: Pin<&mut Self>, _: &mut Context) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

impl AsyncUdpSocket for Behind {
    fn create_io_poller(self: Arc<Self>) -> Pin<Box<dyn UdpPoller>> {
        Box::pin(Writable)
    }

    fn try_send(&self, transmit: &Transmit) -> io::Result<()> {
        if let Some(front) = self.front() {
            let frame = packet(transmit.destination, transmit.contents);
            let _ = self.socket.try_send_to(&frame, front);
        }
        Ok(())
    }

    fn poll_recv(
        &self,
        cx: &mut Context,
        buffers: &mut [IoSliceMut<'_>],
        metas: &mut [RecvMeta],
    ) -> Poll<io::Result<usize>> {
        let (Some(buffer), Some(meta)) = (buffers.first_mut(), metas.first_mut()) else {
            return Poll::Ready(Ok(0));
        };
        loop {
            let mut read = ReadBuf::new(buffer);
            let from = ready!(self.socket.poll_recv_from(cx, &mut read))?;
            if Some(from) != self.front() {
                continue;
            }
            let end = read.filled().len();
            match Frame::read(read.filled()) {
                Some(Frame::Packet { client, .. }) => {
                    buffer.copy_within(PACKET_HEADER..end, 0);
                    let length = end - PACKET_HEADER;
                    *meta = RecvMeta::default();
                    meta.addr = client;
                    meta.len = length;
                    meta.stride = length;
                    return Poll::Ready(Ok(1));
                }
                Some(Frame::Note(content)) => {
                    if let Some(place) = place(content) {
                        self.hear(place);
                    }
                }
                None => {}
            }
        }
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    /// Linux refuses what is too large for the network, so QUIC can look for the best size.
    fn may_fragment(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn quic_may_look_for_larger_packets() {
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let place = watch::channel(Place::Newest { elders: vec![] }).0;
        assert!(!Behind::new(socket, place).may_fragment());
    }
}
