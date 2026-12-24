#![no_main]

use libfuzzer_sys::fuzz_target;
use protocol::phone::{DrivePacket, PhoneInput};

fuzz_target!(|bytes: &[u8]| {
    let mut phone = PhoneInput::default();
    for chunk in bytes.chunks(8) {
        if let Ok(packet) = DrivePacket::decode(chunk) {
            assert_eq!(packet.encode(), chunk);
            phone.receive(packet);
            assert!(phone.take().steer.get().abs() <= 1.0);
        }
    }
});
