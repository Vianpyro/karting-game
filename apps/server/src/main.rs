//! The home server's program. It delivers the phone page and pairs phones with stations.
//!
//! `KARTING_ORIGIN` is the public address, such as `https://karts.example`. `KARTING_PAGE` is the
//! folder of the built page, and `KARTING_LISTEN` the address to listen on.
//!
//! Races are played over UDP, on `KARTING_PLAY_LISTEN`. `KARTING_PLAY` is where stations reach it,
//! such as `karts.example:53281`.
//!
//! `karting-server front` holds these two ports for several servers, so that a new one replaces
//! another without cutting its races. `KARTING_FRONT` tells each server where the front is, such
//! as `front:53282`, and the front listens there on `KARTING_FRONT_LISTEN`.

use std::process::ExitCode;

use net::front::Front;
use net::server::{Access, Config, Play, serve};
use tokio::net::TcpListener;
use track::{Catalog, Drafts};

/// Where players get the game.
const RELEASES: &str = "https://github.com/Vianpyro/karting-game/releases/latest";

/// The workflow that publishes the image gives the number, since it builds before the manifest has it.
const VERSION: &str = match option_env!("KARTING_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

/// Where races are played.
const PLAY: &str = "0.0.0.0:53281";

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    tracing_subscriber::fmt().init();
    let result = match std::env::args().nth(1).as_deref() {
        None => run_server().await,
        Some("front") => run_front().await,
        Some(other) => Err(format!("{other}: only `front` is known")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn variable(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// The address that `name` asks for, given to `bind`. An error says which address it is about.
async fn bound<T>(
    name: &str,
    default: &str,
    bind: impl AsyncFnOnce(&str) -> std::io::Result<T>,
) -> Result<T, String> {
    let address = variable(name).unwrap_or(default.into());
    let bound = bind(&address).await;
    bound.map_err(|e| format!("{name}, {address}: {e}"))
}

async fn web() -> Result<TcpListener, String> {
    bound("KARTING_LISTEN", "0.0.0.0:8080", async |address| {
        TcpListener::bind(address).await
    })
    .await
}

async fn run_server() -> Result<(), String> {
    let origin = variable("KARTING_ORIGIN").ok_or("KARTING_ORIGIN is not set")?;
    let host = origin.split_once("://").map_or(&*origin, |(_, host)| host);
    let host = host.split(['/', ':']).next().unwrap_or(host);
    let access = match variable("KARTING_FRONT") {
        Some(front) => Access::Front(front),
        None => {
            let socket = async |address: &str| std::net::UdpSocket::bind(address);
            Access::Port(bound("KARTING_PLAY_LISTEN", PLAY, socket).await?)
        }
    };
    let catalog = Catalog::of_the_game(Drafts::Left).map_err(|e| e.to_string())?;
    let play = Play {
        access,
        public: variable("KARTING_PLAY").unwrap_or(format!("{host}:53281")),
        catalog,
    };
    let config = Config {
        play,
        origin,
        page: variable("KARTING_PAGE").unwrap_or("page".into()).into(),
        version: VERSION.parse().ok(),
        releases: RELEASES.into(),
    };
    let served = serve(web().await?, config, stopped()).await;
    served.map_err(|e| e.to_string())
}

async fn run_front() -> Result<(), String> {
    let socket = async |address: &str| tokio::net::UdpSocket::bind(address).await;
    let front = Front {
        web: web().await?,
        play: bound("KARTING_PLAY_LISTEN", PLAY, socket).await?,
        servers: bound("KARTING_FRONT_LISTEN", "0.0.0.0:53282", socket).await?,
    };
    front.run(stopped()).await;
    Ok(())
}

async fn stopped() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut terminate) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = terminate.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}
