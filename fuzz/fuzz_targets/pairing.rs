#![no_main]

use libfuzzer_sys::fuzz_target;
use protocol::pairing::{PairRequest, ServerToStation, StationReply};

fuzz_target!(|text: &str| {
    if let Ok(request) = serde_json::from_str::<PairRequest>(text) {
        let again = serde_json::to_string(&request).and_then(|text| serde_json::from_str(&text));
        assert!(again.is_ok_and(|again: PairRequest| again == request));
    }
    let _ = serde_json::from_str::<ServerToStation>(text);
    let _ = serde_json::from_str::<StationReply>(text);
});
