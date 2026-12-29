use protocol::pairing::{
    Ask, Menu, PairReply, PairRequest, Pass, PhoneKey, Seat, SecretError, ServerNumber, Token,
};
use sim::Readiness;

#[test]
fn a_secret_is_written_in_hexadecimal() {
    let mut bytes = [0; 16];
    bytes[0] = 0xa9;
    bytes[15] = 0x0f;
    let text = "a900000000000000000000000000000f";
    assert_eq!(Token::new(bytes).to_string(), text);
    assert_eq!(text.parse(), Ok(Token::new(bytes)));
    assert_eq!(text.to_uppercase().parse(), Ok(Token::new(bytes)));
    for wrong in ["", &text[1..], &format!("{text}0"), &text.replace('9', "g")] {
        assert_eq!(wrong.parse::<Token>(), Err(SecretError), "{wrong}");
    }
    // As long in bytes, but not in characters.
    assert_eq!("é".repeat(16).parse::<Token>(), Err(SecretError));
}

#[test]
fn a_log_does_not_show_a_secret() {
    let request = PairRequest {
        token: Token::new([0xab; 16]),
        phone: PhoneKey::new([0xcd; 16]),
        offer: String::new(),
    };
    let text = format!("{request:?}");
    assert!(
        text.contains("Token") && !text.contains("ab") && !text.contains("cd"),
        "{text}"
    );
}

#[test]
fn messages_have_the_form_the_page_expects() {
    let request = format!(
        r#"{{"token":"{0}","phone":"{0}","offer":"x"}}"#,
        "00".repeat(16)
    );
    let read: PairRequest = serde_json::from_str(&request).unwrap();
    assert_eq!(serde_json::to_string(&read).unwrap(), request);
    let extra = request.replace("\"offer\"", "\"more\":1,\"offer\"");
    assert!(serde_json::from_str::<PairRequest>(&extra).is_err());

    let refused = r#"{"type":"refused","reason":"unknownStation"}"#;
    let read: PairReply = serde_json::from_str(refused).unwrap();
    assert_eq!(serde_json::to_string(&read).unwrap(), refused);

    let seat = |readiness| Seat::Playing {
        number: 1,
        color: [2, 3, 4],
        readiness,
    };
    let racing = r#"{"type":"playing","number":1,"color":[2,3,4]}"#;
    let ready = racing.replace('}', r#","readiness":"ready"}"#);
    for (seat, told) in [(seat(None), racing), (seat(Some(Readiness::Ready)), &ready)] {
        assert_eq!(serde_json::to_string(&seat).unwrap(), told);
        assert_eq!(serde_json::from_str::<Seat>(told).unwrap(), seat);
    }
}

#[test]
fn a_pass_tells_which_server_gave_it() {
    let number = ServerNumber::new([7, 9]);
    let pass = Pass::from_server(number, [1; 16]);
    assert_eq!(pass.server(), number);
    let mut bytes = [1; 16];
    number.mark(&mut bytes);
    assert_eq!(pass, Pass::new(bytes));
    assert_eq!(ServerNumber::read(&bytes), Some(number));
    assert_eq!(ServerNumber::read(&[7]), None);
}

#[test]
fn a_menu_lets_phones_ask_for_what_it_can_do() {
    for ask in [
        Ask::Start,
        Ask::Left,
        Ask::Press,
        Ask::Back,
        Ask::Page,
        Ask::Ready,
    ] {
        assert!(!Menu::Closed.allows(ask), "{ask:?}");
        assert!(Menu::Open.allows(ask), "{ask:?}");
        assert_eq!(Menu::Guest.allows(ask), ask != Ask::Start, "{ask:?}");
    }
}
