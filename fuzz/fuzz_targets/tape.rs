#![no_main]

use std::sync::Arc;

use libfuzzer_sys::fuzz_target;
use replay::{Playback, Tape};

fuzz_target!(|bytes: &[u8]| {
    if let Ok((tape, label)) = Tape::decode(bytes) {
        tape.encode(&label);
        let mut playback = Playback::new(Arc::new(tape));
        for _ in 0..1000 {
            playback.step();
        }
    }
});
