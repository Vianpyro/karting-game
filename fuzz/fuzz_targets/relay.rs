#![no_main]

use libfuzzer_sys::fuzz_target;
use protocol::race::decode;
use protocol::relay::{Relayed, session_asked};

fuzz_target!(|packet: &[u8]| {
    let _ = session_asked(packet);
    let _ = decode::<Relayed>(packet);
});
