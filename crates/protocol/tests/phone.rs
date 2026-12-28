use input::{Acceleration, Button, DriveInput, Pedal, Steer, Throw};
use proptest::prelude::*;
use protocol::phone::{DrivePacket, PACKET_LEN, PacketError, PhoneInput, Sequence, VERSION};
use serde::Deserialize;

fn packet(sequence: u16, item_uses: u8) -> DrivePacket {
    DrivePacket {
        sequence: Sequence(sequence),
        steer: Steer::new(-0.5),
        pedal: Pedal::Accelerate,
        acceleration: Acceleration::Automatic,
        drift: Button::Down,
        item_uses,
        throw: Throw::Backward,
        standings: Button::Up,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Vector {
    sequence: u16,
    steer: f32,
    pedal: String,
    acceleration: String,
    drift: String,
    item_uses: u8,
    #[serde(rename = "throw")]
    direction: String,
    standings: String,
    bytes: [u8; PACKET_LEN],
}

// The phone page is tested against the same file.
#[test]
fn bytes_are_stable() {
    let vectors = include_str!("../vectors/drive_packet.json");
    let vectors: Vec<Vector> = serde_json::from_str(vectors).unwrap();
    assert!(vectors.len() > 3);
    let button = |name: &str| match name {
        "up" => Button::Up,
        "down" => Button::Down,
        other => panic!("{other}"),
    };
    for vector in vectors {
        let packet = DrivePacket {
            sequence: Sequence(vector.sequence),
            steer: Steer::new(vector.steer),
            pedal: match vector.pedal.as_str() {
                "coast" => Pedal::Coast,
                "accelerate" => Pedal::Accelerate,
                "brake" => Pedal::Brake,
                other => panic!("{other}"),
            },
            acceleration: match vector.acceleration.as_str() {
                "automatic" => Acceleration::Automatic,
                "manual" => Acceleration::Manual,
                other => panic!("{other}"),
            },
            drift: button(&vector.drift),
            item_uses: vector.item_uses,
            throw: match vector.direction.as_str() {
                "forward" => Throw::Forward,
                "backward" => Throw::Backward,
                other => panic!("{other}"),
            },
            standings: button(&vector.standings),
        };
        assert_eq!(packet.encode(), vector.bytes);
    }
}

#[test]
fn refuses_malformed_packets() {
    let good = packet(1, 0).encode();
    let with = |index: usize, value: u8| {
        let mut bytes = good;
        bytes[index] = value;
        DrivePacket::decode(&bytes)
    };
    assert_eq!(DrivePacket::decode(&good[..7]), Err(PacketError::Length(7)));
    assert_eq!(DrivePacket::decode(&[1; 9]), Err(PacketError::Length(9)));
    assert_eq!(with(0, VERSION + 1), Err(PacketError::Version(3)));
    assert_eq!(with(0, VERSION - 1), Err(PacketError::Version(1)));
    assert_eq!(with(5, 3), Err(PacketError::Controls(3)));
    assert_eq!(with(5, 0b10_0000), Err(PacketError::Controls(32)));
    assert_eq!(with(7, 2), Err(PacketError::Throw(2)));

    let full_left = DrivePacket {
        steer: Steer::new(-1.0),
        ..packet(1, 0)
    };
    assert_eq!(DrivePacket::decode(&full_left.encode()), Ok(full_left));

    let mut beyond_left = good;
    beyond_left[3..5].copy_from_slice(&i16::MIN.to_le_bytes());
    assert_eq!(DrivePacket::decode(&beyond_left), Err(PacketError::Steer));
}

#[test]
fn every_button_is_read_alone_and_with_the_others() {
    let buttons = [Button::Up, Button::Down];
    for drift in buttons {
        for standings in buttons {
            for acceleration in [Acceleration::Automatic, Acceleration::Manual] {
                for pedal in [Pedal::Coast, Pedal::Accelerate, Pedal::Brake] {
                    let packet = DrivePacket {
                        steer: Steer::STRAIGHT,
                        pedal,
                        acceleration,
                        drift,
                        standings,
                        ..packet(1, 0)
                    };
                    assert_eq!(DrivePacket::decode(&packet.encode()), Ok(packet));
                }
            }
        }
    }
}

#[test]
fn sequences_compare_across_the_wrap() {
    assert!(Sequence(1).is_newer_than(Sequence(0)));
    assert!(Sequence(3).is_newer_than(Sequence(u16::MAX)));
    assert!(!Sequence(u16::MAX).is_newer_than(Sequence(3)));
    assert!(!Sequence(5).is_newer_than(Sequence(5)));
    assert!(!Sequence(1 << 15).is_newer_than(Sequence(0)));
}

#[test]
fn a_silent_phone_coasts() {
    assert_eq!(PhoneInput::default().take(), DriveInput::default());
}

#[test]
fn an_item_press_survives_a_lost_packet_and_fires_once() {
    let mut phone = PhoneInput::default();
    phone.receive(packet(1, 200));
    assert_eq!(
        phone.take().item,
        None,
        "the first packet only sets the counter"
    );

    // Packet 2, which carried the press, is lost.
    phone.receive(packet(3, 201));
    assert_eq!(phone.take().item, Some(Throw::Backward));
    assert_eq!(phone.take().item, None);
}

#[test]
fn the_standings_are_asked_for_beside_the_driving() {
    let mut phone = PhoneInput::default();
    assert_eq!(phone.standings(), Button::Up);
    phone.receive(packet(1, 0));
    let driving = phone.take();
    phone.receive(DrivePacket {
        standings: Button::Down,
        ..packet(2, 0)
    });
    assert_eq!(phone.standings(), Button::Down);
    assert_eq!(phone.take(), driving);
    phone.receive(packet(3, 0));
    assert_eq!(phone.standings(), Button::Up);
}

#[test]
fn late_packets_are_ignored() {
    let mut phone = PhoneInput::default();
    phone.receive(packet(10, 0));
    phone.receive(DrivePacket {
        pedal: Pedal::Brake,
        ..packet(9, 5)
    });
    let input = phone.take();
    assert_eq!(input.pedal, Pedal::Accelerate);
    assert_eq!(input.drift, Button::Down);
    assert_eq!(input.steer, Steer::new(-0.5));
    assert_eq!(input.item, None);
}

proptest! {
    #[test]
    fn whatever_decodes_encodes_back(bytes in any::<[u8; PACKET_LEN]>(), valid in any::<bool>()) {
        let mut bytes = bytes;
        if valid {
            bytes[0] = VERSION;
            bytes[3] |= 1;
            bytes[5] %= 3;
            bytes[7] %= 2;
        }
        let decoded = DrivePacket::decode(&bytes);
        prop_assert!(!valid || decoded.is_ok(), "{decoded:?}");
        if let Ok(packet) = decoded {
            prop_assert_eq!(packet.encode(), bytes);
        }
    }
}
