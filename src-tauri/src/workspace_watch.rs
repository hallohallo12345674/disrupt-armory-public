use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Mutex;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use notify::{
    event::{EventKind, ModifyKind, RenameMode},
    Config, Event, RecommendedWatcher, RecursiveMode, Watcher,
};
use tauri::{AppHandle, Emitter};

use crate::models::{WorkspaceFileRenameHint, WorkspaceFilesChangedEvent};

pub const WORKSPACE_FILES_CHANGED_EVENT: &str = "workspace-files-changed";
const DEBOUNCE_MS: u64 = 400;

enum DebouncerMessage {
    Activity(Vec<WorkspaceFileRenameHint>),
    Shutdown,
}

pub struct WorkspaceWatchControl {
    generation: AtomicU64,
    session: Mutex<Option<WatchSession>>,
}

struct WatchSession {
    _watcher: RecommendedWatcher,
    _raw_sender: Sender<Vec<WorkspaceFileRenameHint>>,
    _forwarder: JoinHandle<()>,
    debouncer: JoinHandle<()>,
    shutdown: Sender<DebouncerMessage>,
}

impl WorkspaceWatchControl {
    pub fn new() -> Self {
        Self {
            generation: AtomicU64::new(0),
            session: Mutex::new(None),
        }
    }

    pub fn start(&self, app: AppHandle, workspace_root: String) -> Result<u64, String> {
        self.stop_internal()?;

        let root = PathBuf::from(&workspace_root);
        if !root.is_dir() {
            return Err(format!("workspace does not exist: {workspace_root}"));
        }

        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let (activity_tx, activity_rx) = mpsc::channel::<DebouncerMessage>();
        let (raw_tx, raw_rx) = mpsc::channel::<Vec<WorkspaceFileRenameHint>>();

        let debouncer_app = app.clone();
        let debouncer_root = workspace_root.clone();
        let debouncer = thread::spawn(move || {
            run_debouncer(
                debouncer_app,
                debouncer_root,
                generation,
                activity_rx,
                DEBOUNCE_MS,
            );
        });

        let forwarder_activity_tx = activity_tx.clone();
        let forwarder = thread::spawn(move || {
            while let Ok(renames) = raw_rx.recv() {
                if forwarder_activity_tx
                    .send(DebouncerMessage::Activity(renames))
                    .is_err()
                {
                    break;
                }
            }
        });

        let watcher_root = root.clone();
        let watcher_tx = raw_tx.clone();
        let mut watcher = RecommendedWatcher::new(
            move |result| {
                if let Ok(event) = result {
                    if let Some(renames) = extract_rename_hints(&event, &watcher_root) {
                        let _ = watcher_tx.send(renames);
                    } else if event_has_relevant_xml_change(&event) {
                        let _ = watcher_tx.send(Vec::new());
                    }
                }
            },
            Config::default(),
        )
        .map_err(|error| format!("failed to create workspace watcher: {error}"))?;

        watcher
            .watch(&root, RecursiveMode::Recursive)
            .map_err(|error| format!("failed to watch workspace: {error}"))?;

        *self.session.lock().expect("workspace watch mutex poisoned") = Some(WatchSession {
            _watcher: watcher,
            _raw_sender: raw_tx,
            _forwarder: forwarder,
            debouncer,
            shutdown: activity_tx,
        });

        Ok(generation)
    }

    pub fn stop(&self) -> Result<(), String> {
        self.stop_internal()
    }

    fn stop_internal(&self) -> Result<(), String> {
        let mut guard = self
            .session
            .lock()
            .map_err(|_| "workspace watch mutex poisoned".to_string())?;
        if let Some(session) = guard.take() {
            let _ = session.shutdown.send(DebouncerMessage::Shutdown);
            let _ = session.debouncer.join();
            let _ = session._forwarder.join();
        }
        Ok(())
    }
}

fn run_debouncer(
    app: AppHandle,
    workspace_root: String,
    generation: u64,
    receiver: Receiver<DebouncerMessage>,
    debounce_ms: u64,
) {
    loop {
        let first = match receiver.recv() {
            Ok(DebouncerMessage::Shutdown) | Err(_) => break,
            Ok(DebouncerMessage::Activity(renames)) => renames,
        };

        let mut merged_renames = first;
        let debounce = Duration::from_millis(debounce_ms);
        loop {
            match receiver.recv_timeout(debounce) {
                Ok(DebouncerMessage::Shutdown) => return,
                Ok(DebouncerMessage::Activity(renames)) => {
                    merged_renames.extend(renames);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }

        let payload = WorkspaceFilesChangedEvent {
            watch_generation: generation,
            workspace_root: workspace_root.clone(),
            renames: dedupe_rename_hints(merged_renames),
        };
        let _ = app.emit(WORKSPACE_FILES_CHANGED_EVENT, payload);
    }
}

pub fn is_relevant_xml_path(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()) == Some("xml")
}

pub fn event_has_relevant_xml_change(event: &Event) -> bool {
    match &event.kind {
        EventKind::Create(_) | EventKind::Remove(_) => event
            .paths
            .iter()
            .any(|path| is_relevant_xml_path(path)),
        EventKind::Modify(modify_kind) => match modify_kind {
            ModifyKind::Name(_) => event
                .paths
                .iter()
                .any(|path| is_relevant_xml_path(path)),
            _ => event.paths.iter().any(|path| is_relevant_xml_path(path)),
        },
        _ => false,
    }
}

pub fn extract_rename_hints(
    event: &Event,
    workspace_root: &Path,
) -> Option<Vec<WorkspaceFileRenameHint>> {
    let EventKind::Modify(ModifyKind::Name(rename_mode)) = &event.kind else {
        return None;
    };

    if !matches!(rename_mode, RenameMode::Both) {
        return None;
    }

    let old_path = event.paths.first()?;
    let new_path = event.paths.get(1)?;

    if !is_relevant_xml_path(old_path) && !is_relevant_xml_path(new_path) {
        return None;
    }

    if !path_is_under_root(old_path, workspace_root)
        && !path_is_under_root(new_path, workspace_root)
    {
        return None;
    }

    Some(vec![WorkspaceFileRenameHint {
        old_path: old_path.to_string_lossy().to_string(),
        new_path: new_path.to_string_lossy().to_string(),
    }])
}

pub fn dedupe_rename_hints(hints: Vec<WorkspaceFileRenameHint>) -> Vec<WorkspaceFileRenameHint> {
    let mut seen = HashSet::new();
    hints
        .into_iter()
        .filter(|hint| {
            let key = format!("{}|{}", hint.old_path, hint.new_path);
            seen.insert(key)
        })
        .collect()
}

pub fn path_is_under_root(path: &Path, root: &Path) -> bool {
    path.starts_with(root)
}

pub fn is_stale_watch_generation(current: u64, event_generation: u64) -> bool {
    event_generation != current
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_relevant_xml_path_accepts_spk_xml() {
        assert!(is_relevant_xml_path(Path::new("0004ea64.spk.xml")));
        assert!(is_relevant_xml_path(Path::new("libraries/Weapons.xml")));
    }

    #[test]
    fn is_relevant_xml_path_rejects_non_xml() {
        assert!(!is_relevant_xml_path(Path::new("0004ea64.spk")));
        assert!(!is_relevant_xml_path(Path::new("notes.txt")));
    }

    #[test]
    fn dedupe_rename_hints_removes_duplicates() {
        let hints = vec![
            WorkspaceFileRenameHint {
                old_path: "a.xml".to_string(),
                new_path: "b.xml".to_string(),
            },
            WorkspaceFileRenameHint {
                old_path: "a.xml".to_string(),
                new_path: "b.xml".to_string(),
            },
        ];
        assert_eq!(dedupe_rename_hints(hints).len(), 1);
    }

    #[test]
    fn is_stale_watch_generation_detects_mismatch() {
        assert!(is_stale_watch_generation(2, 1));
        assert!(!is_stale_watch_generation(2, 2));
    }
}
