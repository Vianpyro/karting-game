//! A game asks its server which versions there are.
#![allow(clippy::panic, clippy::unwrap_used)]

use std::task::Poll;

use net::station::Question;
use net::testing::{SERVER_VERSION, connect, start_server, until};
use protocol::invitation;
use protocol::versions::{PATH, Versions};

async fn answer(server: &str) -> Option<Versions> {
    let mut question = Question::ask(server).unwrap();
    let answer = until("the versions", || match question.read() {
        Poll::Ready(answer) => Some(answer),
        Poll::Pending => None,
    });
    answer.await
}

#[tokio::test]
async fn a_server_tells_its_version_even_without_github() {
    let server = start_server().await;
    let expected = Versions {
        server: Some(SERVER_VERSION),
        room: invitation::VERSION,
        latest: None,
    };
    assert_eq!(answer(&server).await, Some(expected));
    let page = connect(&server, PATH, &[("origin", "https://elsewhere.example")]).await;
    assert_eq!(page.err(), Some(403));
}

#[tokio::test]
async fn a_server_out_of_reach_tells_nothing() {
    assert_eq!(answer("http://127.0.0.1:9").await, None);
    assert!(Question::ask("127.0.0.1:9").is_err());
}
