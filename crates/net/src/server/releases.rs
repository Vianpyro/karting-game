//! The newest release, which GitHub is asked for on behalf of every game.

use std::time::Duration;

use reqwest::redirect::Policy;
use semver::Version;
use tokio::sync::Mutex;
use tokio::time::Instant;
use tracing::warn;

/// A release takes twice as long.
const LIFE: Duration = Duration::from_secs(30 * 60);
/// After a request that failed.
const RETRY: Duration = Duration::from_secs(60);
const PATIENCE: Duration = Duration::from_secs(5);

pub(super) struct Releases {
    client: reqwest::Client,
    /// Leads to the page of the newest release.
    page: String,
    known: Mutex<Known>,
}

#[derive(Default)]
struct Known {
    latest: Option<Version>,
    /// None until someone asks.
    until: Option<Instant>,
}

impl Releases {
    pub(super) fn new(page: String) -> reqwest::Result<Self> {
        let client = reqwest::Client::builder()
            .redirect(Policy::none())
            .timeout(PATIENCE);
        Ok(Self {
            client: client.build()?,
            page,
            known: Mutex::default(),
        })
    }

    /// The last one known when GitHub does not answer. Whoever asks meanwhile waits for the same
    /// request.
    pub(super) async fn latest(&self) -> Option<Version> {
        let mut known = self.known.lock().await;
        if known.until.is_none_or(|until| Instant::now() >= until) {
            let life = match self.ask().await {
                Ok(latest) => {
                    known.latest = Some(latest);
                    LIFE
                }
                Err(e) => {
                    warn!("the newest release is unknown: {e}");
                    RETRY
                }
            };
            known.until = Some(Instant::now() + life);
        }
        known.latest.clone()
    }

    async fn ask(&self) -> Result<Version, Box<dyn std::error::Error + Send + Sync>> {
        let answer = self.client.head(&self.page).send().await?;
        let location = answer.headers().get(reqwest::header::LOCATION);
        let location = location.ok_or("it leads nowhere")?.to_str()?;
        let tag = location.rsplit('/').next().unwrap_or(location);
        Ok(tag.trim_start_matches('v').parse()?)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::Router;
    use axum::http::StatusCode;
    use axum::http::header::LOCATION;
    use axum::response::IntoResponse;
    use axum::routing::get;

    use super::*;

    /// Answers the first requests with these tags, then fails.
    async fn github(tags: &'static [&'static str]) -> (Releases, Arc<AtomicUsize>) {
        let asked = Arc::new(AtomicUsize::new(0));
        let count = asked.clone();
        let latest = get(
            async move || match tags.get(count.fetch_add(1, Ordering::Relaxed)) {
                Some(tag) => {
                    let page = format!("https://example.com/releases/tag/{tag}");
                    (StatusCode::FOUND, [(LOCATION, page)]).into_response()
                }
                None => StatusCode::BAD_GATEWAY.into_response(),
            },
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let page = format!("http://{}/latest", listener.local_addr().unwrap());
        let app = Router::new().route("/latest", latest);
        tokio::spawn(async { axum::serve(listener, app).await });
        (Releases::new(page).unwrap(), asked)
    }

    async fn forget(releases: &Releases) {
        releases.known.lock().await.until = Some(Instant::now());
    }

    #[tokio::test]
    async fn github_is_asked_once_for_every_game() {
        let (releases, asked) = github(&["v0.9.0", "v0.10.0"]).await;
        let asks = futures_util::future::join_all((0..5).map(|_| releases.latest()));
        for latest in asks.await {
            assert_eq!(latest, Some(Version::new(0, 9, 0)));
        }
        assert_eq!(asked.load(Ordering::Relaxed), 1);
        let until = releases.known.lock().await.until.unwrap();
        let left = until - Instant::now();
        let half_an_hour = Duration::from_mins(30);
        assert!(
            left > half_an_hour - PATIENCE && left <= half_an_hour,
            "{left:?}"
        );

        forget(&releases).await;
        assert_eq!(releases.latest().await, Some(Version::new(0, 10, 0)));
        forget(&releases).await;
        assert_eq!(
            releases.latest().await,
            Some(Version::new(0, 10, 0)),
            "it failed"
        );
        let until = releases.known.lock().await.until.unwrap();
        assert!(until - Instant::now() <= RETRY, "it is asked again soon");
        assert_eq!(asked.load(Ordering::Relaxed), 3);
    }

    #[tokio::test]
    async fn what_is_no_version_is_unknown() {
        let (releases, _) = github(&["releases"]).await;
        assert_eq!(releases.latest().await, None);
    }
}
