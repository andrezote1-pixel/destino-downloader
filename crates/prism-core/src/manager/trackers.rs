//! Destino: the community's list of working torrent trackers (ngosang/trackerslist), fetched
//! once a day and added to every torrent next to the user's own extra trackers.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use super::Core;

const LISTS: &[&str] = &[
    "https://raw.githubusercontent.com/ngosang/trackerslist/master/trackers_best.txt",
    "https://ngosang.github.io/trackerslist/trackers_best.txt",
];
/// Refreshed after this long.
const MAX_AGE: Duration = Duration::from_secs(24 * 3600);
/// No more than this many from the list (the best ones come first).
const MAX_TRACKERS: usize = 40;

impl Core {
    fn trackers_file(&self) -> PathBuf {
        self.0.data_dir.join("trackers.txt")
    }

    /// The community trackers saved last time (empty before the first fetch).
    pub(crate) fn community_trackers(&self) -> Vec<String> {
        std::fs::read_to_string(self.trackers_file())
            .map(|s| parse_list(&s))
            .unwrap_or_default()
    }

    /// The user's extra trackers, then the community's (when the setting is on), each once.
    pub(crate) fn torrent_extra_trackers(&self) -> Vec<String> {
        let s = self.settings();
        let mut all = s.connection.extra_trackers();
        if s.torrent.auto_trackers {
            for t in self.community_trackers() {
                if !all.contains(&t) {
                    all.push(t);
                }
            }
        }
        all
    }

    /// Fetches the list when it is missing or a day old, now and then once a day.
    pub(crate) fn keep_trackers_fresh(&self) {
        let weak = Arc::downgrade(&self.0);
        tokio::spawn(async move {
            // After the window and the list are up.
            tokio::time::sleep(Duration::from_secs(20)).await;
            loop {
                let Some(inner) = weak.upgrade() else { break };
                let core = Core(inner);
                if core.settings().torrent.auto_trackers && core.trackers_age() > MAX_AGE {
                    match fetch_list().await {
                        Ok(list) => {
                            let _ = std::fs::write(core.trackers_file(), list.join("\n"));
                            tracing::info!(count = list.len(), "torrent trackers updated");
                            if let Some(t) = core.0.torrent.get() {
                                t.set_extra_trackers(core.torrent_extra_trackers());
                            }
                        }
                        Err(e) => tracing::warn!("could not update the torrent trackers: {e:#}"),
                    }
                }
                drop(core);
                tokio::time::sleep(Duration::from_secs(3600)).await;
            }
        });
    }

    fn trackers_age(&self) -> Duration {
        std::fs::metadata(self.trackers_file())
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .unwrap_or(Duration::MAX)
    }
}

async fn fetch_list() -> anyhow::Result<Vec<String>> {
    let client = reqwest::Client::builder()
        .user_agent(concat!("DestinoDownloader/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(20))
        .build()?;
    let mut last = anyhow::anyhow!("nenhuma lista");
    for url in LISTS {
        match client.get(*url).send().await.and_then(|r| r.error_for_status()) {
            Ok(r) => {
                let list = parse_list(&r.text().await?);
                if !list.is_empty() {
                    return Ok(list);
                }
                last = anyhow::anyhow!("lista vazia em {url}");
            }
            Err(e) => last = e.into(),
        }
    }
    Err(last)
}

/// One tracker per line (blank lines between them); only tracker addresses, each once.
pub(crate) fn parse_list(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        let ok = url::Url::parse(t).is_ok_and(|u| {
            matches!(u.scheme(), "udp" | "http" | "https" | "ws" | "wss") && u.host().is_some()
        });
        if ok && !out.iter().any(|o| o == t) {
            out.push(t.to_string());
        }
        if out.len() >= MAX_TRACKERS {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_keeps_tracker_addresses_once() {
        let text = "udp://tracker.opentrackr.org:1337/announce\n\nudp://open.demonii.com:1337/announce\n\nnot a tracker\nudp://tracker.opentrackr.org:1337/announce\nhttps://tracker.example.org:443/announce\n";
        assert_eq!(
            parse_list(text),
            vec![
                "udp://tracker.opentrackr.org:1337/announce",
                "udp://open.demonii.com:1337/announce",
                "https://tracker.example.org:443/announce"
            ]
        );
        let many: String = (0..100).map(|i| format!("udp://t{i}.example.org:80/announce\n\n")).collect();
        assert_eq!(parse_list(&many).len(), MAX_TRACKERS);
    }

    #[tokio::test]
    async fn the_community_trackers_join_the_users_own() {
        let tmp = tempfile::tempdir().unwrap();
        let core = Core::start(crate::manager::CoreOptions { data_dir: tmp.path().into(), ipc: false, clipboard: false }).await.unwrap();
        core.update_settings(&serde_json::json!({"connection": {"torrentTrackers": ["udp://meu.tracker.org:80/announce"]}})).unwrap();
        std::fs::write(core.trackers_file(), "udp://a.org:1/announce\n\nudp://meu.tracker.org:80/announce\n").unwrap();
        assert_eq!(core.torrent_extra_trackers(), vec!["udp://meu.tracker.org:80/announce", "udp://a.org:1/announce"]);
        core.update_settings(&serde_json::json!({"torrent": {"autoTrackers": false}})).unwrap();
        assert_eq!(core.torrent_extra_trackers(), vec!["udp://meu.tracker.org:80/announce"]);
        core.shutdown().await;
    }
}
