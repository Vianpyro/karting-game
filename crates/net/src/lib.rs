//! Every socket of the project. The server pairs phones with stations, and a station talks to its
//! phones directly. Rooms are played over QUIC.

mod wire;

#[cfg(feature = "server")]
pub mod server;
#[cfg(feature = "station")]
pub mod station;
#[cfg(feature = "testing")]
pub mod testing;
