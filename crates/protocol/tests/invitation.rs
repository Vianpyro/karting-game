#![allow(clippy::unwrap_used)]

use proptest::prelude::*;
use protocol::invitation::{EntryRefusal, RoomCode, RoomCodeError, RoomReply, RoomRequest};

#[test]
fn a_code_is_read_as_people_type_it() {
    let code = RoomCode::new([0x9d, 0xf0, 0x25, 0x14, 0x3e]);
    assert_eq!(code.to_string(), "KQR2-A51Y");
    for typed in ["KQR2-A51Y", "kqr2a51y", " kqr2 a5ly ", "KQR2-A5IY"] {
        assert_eq!(typed.parse(), Ok(code), "{typed}");
    }
    let zeros = RoomCode::new([0; 5]);
    assert_eq!("oooo-OOOO".parse(), Ok(zeros));
    for wrong in ["", "KQR2-A51", "KQR2-A51YY", "KQR2-A51U", "KQR2-A5é1"] {
        assert_eq!(wrong.parse::<RoomCode>(), Err(RoomCodeError), "{wrong}");
    }
    assert_eq!(format!("{code:?}"), "RoomCode");
}

#[test]
fn messages_are_written_as_the_server_expects() {
    let code = RoomCode::new([0; 5]);
    let join = serde_json::to_string(&RoomRequest::Join { code }).unwrap();
    assert_eq!(join, r#"{"type":"join","code":"0000-0000"}"#);
    let create = serde_json::from_str(r#"{"type":"create"}"#).unwrap();
    assert_eq!(RoomRequest::Create, create);
    let refused = RoomReply::Refused {
        reason: EntryRefusal::RoomFull,
    };
    let text = serde_json::to_string(&refused).unwrap();
    assert_eq!(text, r#"{"type":"refused","reason":"roomFull"}"#);
}

proptest! {
    #[test]
    fn every_code_can_be_typed_back(bytes in any::<[u8; 5]>()) {
        let code = RoomCode::new(bytes);
        prop_assert_eq!(code.to_string().parse(), Ok(code));
    }
}
