#![no_main]

use libfuzzer_sys::fuzz_target;
use replay::Recording;

fuzz_target!(|bytes: &[u8]| {
    if let Ok(recording) = Recording::decode(bytes) {
        assert_eq!(recording.encode(), bytes);
    }
});
