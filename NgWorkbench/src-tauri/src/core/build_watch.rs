//! Debounced filesystem watcher for linked Build Studio repositories (BI-2).
//!
//! Reference-counted per `repo_id` so multiple open views/tabs can watch the
//! same repository without duplicating OS watchers. Heavy build/dependency
//! directories and noisy `.git/objects` traffic are ignored; `.git/HEAD`,
//! `.git/index`, and `.git/refs` trigger `git_changed = true` so Git status
//! refreshes automatically after external commits or branch switches.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;

use crate::core::build::repo_path_is_heavy;
use crate::error::{AppError, AppResult, ErrorKind};

/// Tauri event name emitted when watched repository files or Git metadata change.
pub const BUILD_REPO_CHANGED_EVENT: &str = "build-repo-changed";

const DEBOUNCE_WINDOW: Duration = Duration::from_millis(200);
const POLL_TICK: Duration = Duration::from_millis(50);
const MAX_PATHS_PER_EVENT: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BuildRepoChangedEvent {
    pub repo_id: String,
    pub paths: Vec<String>,
    pub git_changed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchPathClass {
    Ignore,
    GitMeta,
    File(String),
}

/// Pure classifier for filesystem events under a repository root.
pub fn classify_watch_path(root: &Path, abs_path: &Path) -> WatchPathClass {
    let Ok(rel) = abs_path.strip_prefix(root) else {
        return WatchPathClass::Ignore;
    };
    let mut segs: Vec<String> = Vec::new();
    for comp in rel.components() {
        let s = comp.as_os_str().to_string_lossy();
        if s.is_empty() {
            continue;
        }
        segs.push(s.to_string());
    }
    if segs.is_empty() {
        return WatchPathClass::Ignore;
    }
    if segs[0].eq_ignore_ascii_case(".git") {
        let joined = segs.join("/");
        if joined == ".git/HEAD"
            || joined == ".git/index"
            || joined == ".git/MERGE_HEAD"
            || joined == ".git/packed-refs"
            || joined.starts_with(".git/refs/")
        {
            return WatchPathClass::GitMeta;
        }
        return WatchPathClass::Ignore;
    }
    let rel_str = segs.join("/");
    if repo_path_is_heavy(&rel_str) {
        return WatchPathClass::Ignore;
    }
    let last = &segs[segs.len() - 1];
    if last.starts_with(".ngw-tmp-")
        || last.starts_with(".#")
        || last.ends_with(".swp")
        || last.ends_with('~')
        || last == ".DS_Store"
    {
        return WatchPathClass::Ignore;
    }
    // Skip other hidden dot-directories (e.g. .cache, .venv) except top-level dotfiles like .env.
    if segs.len() > 1 && segs[..segs.len() - 1].iter().any(|s| s.starts_with('.')) {
        return WatchPathClass::Ignore;
    }
    WatchPathClass::File(rel_str)
}

struct WatchedRepo {
    refs: usize,
    _watcher: RecommendedWatcher,
    stop: Arc<AtomicBool>,
}

/// Thread-safe, ref-counted repository watcher registry managed by Tauri.
#[derive(Default)]
pub struct BuildWatchState {
    inner: Mutex<HashMap<String, WatchedRepo>>,
}

impl BuildWatchState {
    pub fn watch<F>(&self, repo_id: &str, repo_root: &Path, emit: F) -> AppResult<()>
    where
        F: Fn(BuildRepoChangedEvent) + Send + Sync + 'static,
    {
        let mut map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = map.get_mut(repo_id) {
            existing.refs += 1;
            return Ok(());
        }

        let canonical_root = repo_root.canonicalize().map_err(|e| {
            AppError::new(
                ErrorKind::Io,
                format!("could not resolve repository root for watcher: {e}"),
            )
        })?;
        let raw_root: PathBuf = repo_root.to_path_buf();

        let (tx, rx) = mpsc::channel::<Vec<PathBuf>>();
        let mut watcher = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
            if let Ok(event) = res {
                if !event.paths.is_empty() {
                    let _ = tx.send(event.paths);
                }
            }
        })
        .map_err(|e| {
            AppError::new(
                ErrorKind::Io,
                format!("could not start filesystem watcher: {e}"),
            )
        })?;

        watcher
            .watch(&canonical_root, RecursiveMode::Recursive)
            .map_err(|e| {
                AppError::new(
                    ErrorKind::Io,
                    format!("could not watch repository folder: {e}"),
                )
            })?;

        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop);
        let id = repo_id.to_string();
        std::thread::spawn(move || {
            let mut pending_paths: BTreeSet<String> = BTreeSet::new();
            let mut pending_git = false;
            let mut last_event: Option<Instant> = None;

            loop {
                if stop_thread.load(Ordering::Relaxed) {
                    break;
                }
                match rx.recv_timeout(POLL_TICK) {
                    Ok(paths) => {
                        for p in paths {
                            let class = match classify_watch_path(&canonical_root, &p) {
                                WatchPathClass::Ignore => classify_watch_path(&raw_root, &p),
                                other => other,
                            };
                            match class {
                                WatchPathClass::Ignore => {}
                                WatchPathClass::GitMeta => {
                                    pending_git = true;
                                    last_event = Some(Instant::now());
                                }
                                WatchPathClass::File(rel) => {
                                    if pending_paths.len() < MAX_PATHS_PER_EVENT {
                                        pending_paths.insert(rel);
                                    }
                                    last_event = Some(Instant::now());
                                }
                            }
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }

                if let Some(ts) = last_event {
                    if ts.elapsed() >= DEBOUNCE_WINDOW {
                        let paths: Vec<String> = std::mem::take(&mut pending_paths)
                            .into_iter()
                            .collect();
                        let git_changed = std::mem::take(&mut pending_git);
                        last_event = None;
                        if !paths.is_empty() || git_changed {
                            emit(BuildRepoChangedEvent {
                                repo_id: id.clone(),
                                paths,
                                git_changed,
                            });
                        }
                    }
                }
            }
        });

        map.insert(
            repo_id.to_string(),
            WatchedRepo {
                refs: 1,
                _watcher: watcher,
                stop,
            },
        );
        Ok(())
    }

    pub fn unwatch(&self, repo_id: &str) {
        let mut map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let remove = if let Some(entry) = map.get_mut(repo_id) {
            if entry.refs > 1 {
                entry.refs -= 1;
                false
            } else {
                entry.stop.store(true, Ordering::Relaxed);
                true
            }
        } else {
            false
        };
        if remove {
            map.remove(repo_id);
        }
    }

    pub fn watched_count(&self) -> usize {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).len()
    }
}

impl Drop for BuildWatchState {
    fn drop(&mut self) {
        let mut map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        for (_, entry) in map.drain() {
            entry.stop.store(true, Ordering::Relaxed);
        }
    }
}
