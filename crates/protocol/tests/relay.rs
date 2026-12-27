use protocol::race::{decode, encode};
use protocol::relay::{Relayed, is_check, is_webrtc, session_asked, session_described};

fn request(attributes: &[(u16, &[u8])]) -> Vec<u8> {
    let mut packet = vec![0, 1, 0, 0, 0x21, 0x12, 0xa4, 0x42];
    packet.extend([7; 12]);
    for (kind, value) in attributes {
        packet.extend(kind.to_be_bytes());
        packet.extend((value.len() as u16).to_be_bytes());
        packet.extend(*value);
        packet.resize(packet.len().next_multiple_of(4), 0);
    }
    packet
}

#[test]
fn a_request_names_the_session_of_the_station() {
    let packet = request(&[(0x24, &[1, 2, 3]), (6, b"station:phone"), (8, &[0; 20])]);
    assert_eq!(session_asked(&packet), Some("station"));
    let end_of_name = packet.len() - 24 - 3;
    for length in 0..end_of_name {
        assert_eq!(session_asked(&packet[..length]), None, "{length}");
    }
    assert_eq!(session_asked(&request(&[])), None);
    assert_eq!(session_asked(&request(&[(6, b"station")])), None);
    assert_eq!(session_asked(&request(&[(6, &[255, b':'])])), None);
    let mut answer = packet.clone();
    answer[0] = 1;
    assert_eq!(session_asked(&answer), None);
    let mut old = packet;
    old[4] = 0;
    assert_eq!(session_asked(&old), None);
}

#[test]
fn an_answer_describes_a_session() {
    let sdp = "v=0\r\na=ice-ufrag:abcd\r\na=ice-pwd:secret\r\n";
    assert_eq!(session_described(sdp), Some("abcd"));
    assert_eq!(session_described("v=0\r\n"), None);
}

#[test]
fn quic_and_webrtc_share_a_port() {
    for first in [0, 3, 20, 63] {
        assert!(is_webrtc(&[first, 200]));
    }
    for first in [64, 127, 192, 255] {
        assert!(!is_webrtc(&[first, 0]));
    }
    assert!(!is_webrtc(&[]));
}

#[test]
fn a_packet_keeps_its_phone() {
    for phone in ["203.0.113.1:5000", "[2001:db8::1]:5000"] {
        let packet = Relayed {
            phone: phone.parse().unwrap(),
            contents: vec![20, 0, 255],
        };
        assert_eq!(decode(&encode(&packet)), Ok(packet));
    }
}

#[test]
fn a_check_of_the_road_is_not_driving() {
    assert!((0..4).all(|first| is_check(&[first, 1])));
    // 20 to 63 are encrypted.
    assert!(![4, 20, 63, 128].iter().any(|first| is_check(&[*first, 1])));
    assert!(!is_check(&[]));
}
