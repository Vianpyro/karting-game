//! The UDP port of the server, which QUIC shares with the WebRTC packets of the phones.

use std::io::{self, IoSliceMut};
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, ready};

use protocol::relay::is_webrtc;
use quinn::udp::{RecvMeta, Transmit};
use quinn::{AsyncUdpSocket, UdpPoller};
use tokio::sync::mpsc;

/// A packet that is not for QUIC.
#[derive(Debug)]
pub(super) struct Stray {
    pub(super) from: SocketAddr,
    /// The address of this computer that received it.
    pub(super) to: Option<IpAddr>,
    pub(super) contents: Vec<u8>,
}

/// Gives QUIC its own packets, and sends the others elsewhere.
#[derive(Debug)]
pub(super) struct Port {
    socket: Arc<dyn AsyncUdpSocket>,
    strays: mpsc::Sender<Stray>,
}

impl Port {
    pub(super) fn new(socket: Arc<dyn AsyncUdpSocket>, strays: mpsc::Sender<Stray>) -> Self {
        Self { socket, strays }
    }
}

impl AsyncUdpSocket for Port {
    fn create_io_poller(self: Arc<Self>) -> Pin<Box<dyn UdpPoller>> {
        self.socket.clone().create_io_poller()
    }

    fn try_send(&self, transmit: &Transmit) -> io::Result<()> {
        self.socket.try_send(transmit)
    }

    fn poll_recv(
        &self,
        cx: &mut Context,
        buffers: &mut [IoSliceMut<'_>],
        metas: &mut [RecvMeta],
    ) -> Poll<io::Result<usize>> {
        let count = ready!(self.socket.poll_recv(cx, buffers, metas))?;
        for (buffer, meta) in buffers.iter().zip(metas).take(count) {
            let received = &buffer[..meta.len];
            if !is_webrtc(received) {
                continue;
            }
            // The system may join several packets of one sender.
            for packet in received.chunks(meta.stride.max(1)) {
                // Dropped when too many wait, like any datagram.
                let _ = self.strays.try_send(Stray {
                    from: meta.addr,
                    to: meta.dst_ip,
                    contents: packet.to_vec(),
                });
            }
            // QUIC skips an empty one.
            meta.len = 0;
        }
        Poll::Ready(Ok(count))
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    fn max_transmit_segments(&self) -> usize {
        self.socket.max_transmit_segments()
    }

    fn max_receive_segments(&self) -> usize {
        self.socket.max_receive_segments()
    }

    fn may_fragment(&self) -> bool {
        self.socket.may_fragment()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Receives two joined packets of a phone, then one of QUIC.
    #[derive(Debug)]
    struct FakeSocket {
        may_fragment: bool,
    }

    const PHONE: [u8; 5] = [22, 1, 23, 2, 24];
    const QUIC: [u8; 3] = [64, 1, 2];

    impl AsyncUdpSocket for FakeSocket {
        fn create_io_poller(self: Arc<Self>) -> Pin<Box<dyn UdpPoller>> {
            unimplemented!()
        }

        fn try_send(&self, _: &Transmit) -> io::Result<()> {
            Ok(())
        }

        fn poll_recv(
            &self,
            _: &mut Context,
            buffers: &mut [IoSliceMut<'_>],
            metas: &mut [RecvMeta],
        ) -> Poll<io::Result<usize>> {
            for (place, (packets, stride)) in [(&PHONE[..], 2), (&QUIC, 3)].into_iter().enumerate()
            {
                buffers[place][..packets.len()].copy_from_slice(packets);
                metas[place].len = packets.len();
                metas[place].stride = stride;
            }
            Poll::Ready(Ok(2))
        }

        fn local_addr(&self) -> io::Result<SocketAddr> {
            Ok(([127, 0, 0, 1], 5000).into())
        }

        fn max_transmit_segments(&self) -> usize {
            7
        }

        fn max_receive_segments(&self) -> usize {
            8
        }

        fn may_fragment(&self) -> bool {
            self.may_fragment
        }
    }

    #[test]
    fn joined_packets_of_a_phone_are_kept_from_quic() {
        let (strays, mut received) = mpsc::channel(8);
        let port = Port::new(
            Arc::new(FakeSocket {
                may_fragment: false,
            }),
            strays,
        );
        let (mut first, mut second) = ([0; 8], [0; 8]);
        let mut buffers = [IoSliceMut::new(&mut first), IoSliceMut::new(&mut second)];
        let mut metas = [RecvMeta::default(); 2];
        let mut cx = Context::from_waker(std::task::Waker::noop());
        let Poll::Ready(Ok(2)) = port.poll_recv(&mut cx, &mut buffers, &mut metas) else {
            panic!("both are there");
        };
        assert_eq!(metas.map(|meta| meta.len), [0, QUIC.len()]);
        let mut packets = Vec::new();
        while let Ok(stray) = received.try_recv() {
            packets.push(stray.contents);
        }
        assert_eq!(packets, [&PHONE[..2], &PHONE[2..4], &PHONE[4..]]);
    }

    #[test]
    fn quic_knows_what_the_socket_can_do() {
        for may_fragment in [false, true] {
            let socket = Arc::new(FakeSocket { may_fragment });
            let port = Port::new(socket, mpsc::channel(1).0);
            assert_eq!(port.max_transmit_segments(), 7);
            assert_eq!(port.max_receive_segments(), 8);
            assert_eq!(port.may_fragment(), may_fragment);
        }
    }
}
