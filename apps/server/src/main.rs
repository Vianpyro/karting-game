//! The home server's program. It delivers the phone page and pairs phones with stations.
//!
//! `KARTING_ORIGIN` is the public address, such as `https://karts.example`. `KARTING_PAGE` is the
//! folder of the built page, and `KARTING_LISTEN` the address to listen on.

use std::process::ExitCode;

use net::server::{Config, serve};
use tokio::net::TcpListener;

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    tracing_subscriber::fmt().init();
    let variable = |name: &str| std::env::var(name).ok();
    let Some(origin) = variable("KARTING_ORIGIN") else {
        eprintln!("KARTING_ORIGIN is not set");
        return ExitCode::FAILURE;
    };
    let config = Config {
        origin,
        page: variable("KARTING_PAGE").unwrap_or("page".into()).into(),
    };
    let address = variable("KARTING_LISTEN").unwrap_or("0.0.0.0:8080".into());
    let result = async { serve(TcpListener::bind(&address).await?, config, stopped()).await };
    match result.await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{address}: {e}");
            ExitCode::FAILURE
        }
    }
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
