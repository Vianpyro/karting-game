//! Which versions there are: of this game, of its server, and the one players can get.

use std::task::Poll;
use std::time::Duration;

use bevy::prelude::*;
use net::station::Question;
use protocol::invitation;
use protocol::versions::Versions as Told;

use crate::table::Server;
use crate::{Screen, VERSION};

/// Where players get the game.
pub(crate) const DOWNLOAD: &str = "https://github.com/Vianpyro/karting-game/releases/latest";

/// As long as the server keeps what GitHub said.
const LIFE: Duration = Duration::from_secs(30 * 60);

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Versions>().add_systems(
        Update,
        ask.run_if(in_state(Screen::Lobby).and_then(resource_exists::<Server>)),
    );
}

#[derive(Default, Resource)]
pub(crate) struct Versions {
    /// The last answer.
    told: Option<Told>,
    question: Option<Question>,
    /// When to ask again.
    due: Duration,
}

/// Who has to get a newer version before they can play together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Late {
    Game,
    Server,
}

impl Versions {
    /// The newer release that players can get.
    pub(crate) fn update(&self) -> Option<String> {
        let update = self.told.as_ref()?.update_of(VERSION)?;
        Some(update.to_string())
    }

    pub(crate) fn server(&self) -> Option<String> {
        Some(self.told.as_ref()?.server.as_ref()?.to_string())
    }

    pub(crate) fn late(&self) -> Option<Late> {
        match self.told.as_ref()?.room.cmp(&invitation::VERSION) {
            std::cmp::Ordering::Less => Some(Late::Server),
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(Late::Game),
        }
    }

    #[cfg(test)]
    pub(crate) fn told(told: Told) -> Self {
        Self {
            told: Some(told),
            due: Duration::MAX,
            ..Self::default()
        }
    }
}

fn ask(mut versions: ResMut<Versions>, server: Res<Server>, time: Res<Time<Real>>) {
    let now = time.elapsed();
    let versions = versions.bypass_change_detection();
    if let Some(question) = &mut versions.question {
        if let Poll::Ready(told) = question.read() {
            versions.question = None;
            versions.told = told.or(versions.told.take());
        }
    } else if now >= versions.due {
        versions.due = now + LIFE;
        match Question::ask(&server.0) {
            Ok(question) => versions.question = Some(question),
            Err(e) => error!("the server cannot tell its version: {e}"),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::time::Instant;

    use net::testing::{SERVER_VERSION, start_server};

    use super::*;

    fn versions(room: u8, latest: &str) -> Versions {
        Versions::told(Told {
            server: None,
            room,
            latest: latest.parse().ok(),
        })
    }

    #[test]
    fn whoever_has_the_older_rooms_is_late() {
        let known = invitation::VERSION;
        for (room, late) in [
            (known - 1, Some(Late::Server)),
            (known, None),
            (known + 1, Some(Late::Game)),
        ] {
            assert_eq!(versions(room, "").late(), late);
        }
        assert_eq!(Versions::default().late(), None);
    }

    #[test]
    fn a_newer_release_is_an_update() {
        assert_eq!(versions(1, "999.0.0").update().unwrap(), "999.0.0");
        assert_eq!(versions(1, VERSION).update(), None);
        assert_eq!(versions(1, "0.0.1").update(), None);
    }

    #[tokio::test]
    async fn the_server_is_asked_once() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .init_state::<Screen>()
            .insert_resource(Server(start_server().await))
            .add_plugins(plugin);
        let start = Instant::now();
        let server = loop {
            app.update();
            if let Some(server) = app.world().resource::<Versions>().server() {
                break server;
            }
            assert!(start.elapsed() < Duration::from_secs(20));
            tokio::time::sleep(Duration::from_millis(10)).await;
        };
        assert_eq!(server, SERVER_VERSION.to_string());
        app.update();
        let versions = app.world().resource::<Versions>();
        assert!(versions.question.is_none() && versions.due > Duration::from_secs(60));
    }
}
