#![allow(clippy::unwrap_used)]

use protocol::versions::Versions;

fn latest(version: &str) -> Versions {
    Versions {
        server: None,
        room: 7,
        latest: version.parse().ok(),
    }
}

#[test]
fn an_update_is_a_release_that_comes_after_the_game() {
    let update = |version, game| latest(version).update_of(game).map(ToString::to_string);
    assert_eq!(update("0.10.0", "0.9.3"), Some("0.10.0".into()));
    for (version, game) in [
        ("0.9.3", "0.9.3"),
        ("0.9.3", "0.10.0"),
        ("", "0.9.3"),
        ("1.0.0", "test"),
    ] {
        assert_eq!(update(version, game), None, "{version} for {game}");
    }
}

#[test]
fn a_game_reads_what_a_later_server_adds() {
    let told = r#"{"server":"1.2.3","room":9,"latest":null,"more":true}"#;
    let told: Versions = serde_json::from_str(told).unwrap();
    assert_eq!(told.server.unwrap().to_string(), "1.2.3");
    assert_eq!((told.room, told.latest), (9, None));
}
