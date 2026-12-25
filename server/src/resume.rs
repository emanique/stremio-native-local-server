//! Which source to open when a title is continued, on any device that uses this server.
//!
//! Each player remembers its last source only on its own device. This server knows which
//! file was opened last for a title, whatever the device, and what it has of each source.

use crate::state::AppState;
use axum::{
    Json,
    extract::{Path, Query, State},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path as FsPath, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const OPENED_FILE: &str = "last-opened.json";
/// Titles kept in OPENED_FILE; the oldest leave first.
const MAX_TITLES: usize = 500;

/// One writer at a time for OPENED_FILE.
static OPENED_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Opened {
    info_hash: String,
    file_idx: usize,
    at: u64,
}

/// How much of a file this server has. The order matters: more is better.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
enum Kept {
    Nothing,
    Part,
    All,
}

#[derive(Clone, Debug)]
struct Source {
    info_hash: String,
    file_idx: usize,
    kept: Kept,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct ResumeQuery {
    /// Info hash of the source that the player remembers, when it has one.
    remembered: Option<String>,
}

fn load(config_dir: &FsPath) -> HashMap<String, Opened> {
    std::fs::read(config_dir.join(OPENED_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// A player opened this file for the title `id` (with season:episode for series).
pub(crate) async fn opened(state: &AppState, type_: &str, id: &str, (hash, idx): &(String, usize)) {
    let at = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or_default();
    let _guard = OPENED_LOCK.lock().await;
    let mut titles = load(&state.config_dir);
    titles.insert(format!("{type_}|{id}"), Opened { info_hash: hash.to_lowercase(), file_idx: *idx, at });
    while titles.len() > MAX_TITLES {
        let Some(oldest) = titles.iter().min_by_key(|(_, o)| o.at).map(|(key, _)| key.clone()) else { break };
        titles.remove(&oldest);
    }
    if let Ok(bytes) = serde_json::to_vec_pretty(&titles)
        && let Err(err) = std::fs::write(state.config_dir.join(OPENED_FILE), bytes)
    {
        tracing::warn!(%err, "last opened source not saved");
    }
}

/// The source with most of the title in the cache. Between equals, the one opened last on this
/// server, then the one the player remembers. None when this server has nothing of the title.
fn choose<'a>(sources: &'a [Source], last: Option<&Opened>, remembered: Option<&str>) -> Option<&'a Source> {
    let most = sources.iter().map(|s| s.kept).max().filter(|kept| *kept > Kept::Nothing)?;
    let equals = || sources.iter().filter(|s| s.kept == most);
    equals()
        .find(|s| last.is_some_and(|l| l.info_hash.eq_ignore_ascii_case(&s.info_hash) && l.file_idx == s.file_idx))
        .or_else(|| equals().find(|s| remembered.is_some_and(|hash| hash.eq_ignore_ascii_case(&s.info_hash))))
        .or_else(|| equals().next())
}

fn kept(length: u64, path: PathBuf) -> Kept {
    match crate::cache_admin::disk_usage(&[path]).0 {
        0 => Kept::Nothing,
        bytes if bytes as f64 >= length as f64 * 0.995 => Kept::All,
        _ => Kept::Part,
    }
}

/// GET /myplaylist/resume/{type}/{id}.json?remembered={info hash}
pub(crate) async fn handle_resume(
    State(state): State<AppState>,
    Path((type_, id_ext)): Path<(String, String)>,
    Query(query): Query<ResumeQuery>,
) -> Json<Value> {
    let id = id_ext.strip_suffix(".json").unwrap_or(&id_ext);
    let files = crate::myplaylist::files_for(&state, &type_, id).await;
    let root = PathBuf::from(state.settings.read().await.cache_root.clone());
    let sources = tokio::task::spawn_blocking(move || {
        files
            .into_iter()
            .filter_map(|(info_hash, file_idx)| {
                let (_, _, length, path) = crate::cache_admin::torrent_files(&root, &info_hash).into_iter().nth(file_idx)?;
                Some(Source { info_hash, file_idx, kept: kept(length, path) })
            })
            .collect::<Vec<_>>()
    })
    .await
    .unwrap_or_default();
    let last = load(&state.config_dir).remove(&format!("{type_}|{id}"));
    let source = choose(&sources, last.as_ref(), query.remembered.as_deref())
        .map(|s| json!({ "infoHash": s.info_hash, "fileIdx": s.file_idx, "kept": s.kept }));
    Json(json!({ "source": source }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(hash: &str, kept: Kept) -> Source {
        Source { info_hash: hash.to_string(), file_idx: 0, kept }
    }

    fn last(hash: &str) -> Opened {
        Opened { info_hash: hash.to_string(), file_idx: 0, at: 1 }
    }

    fn chosen(sources: &[Source], last: Option<Opened>, remembered: Option<&str>) -> Option<String> {
        choose(sources, last.as_ref(), remembered).map(|s| s.info_hash.clone())
    }

    #[test]
    fn a_complete_film_wins_over_the_last_opened() {
        let sources = [source("new", Kept::Part), source("whole", Kept::All)];
        assert_eq!(chosen(&sources, Some(last("new")), Some("new")).as_deref(), Some("whole"));
    }

    #[test]
    fn another_device_opens_the_source_opened_last() {
        let sources = [source("a", Kept::Part), source("b", Kept::Part)];
        assert_eq!(chosen(&sources, Some(last("B")), Some("a")).as_deref(), Some("b"));
        assert_eq!(chosen(&sources, Some(last("b")), None).as_deref(), Some("b"));
        assert_eq!(chosen(&sources, None, Some("B")).as_deref(), Some("b"));
        assert_eq!(chosen(&sources, None, None).as_deref(), Some("a"));
    }

    #[test]
    fn nothing_in_the_cache_leaves_the_choice_to_the_player() {
        assert_eq!(chosen(&[], Some(last("a")), Some("a")), None);
        assert_eq!(chosen(&[source("a", Kept::Nothing)], Some(last("a")), None), None);
    }
}
