use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ngworkbench_lib::core::build_watch::{
    classify_watch_path, BuildRepoChangedEvent, BuildWatchState, WatchPathClass,
};

#[test]
fn classify_watch_path_filters_heavy_git_objects_and_temp_files() {
    let root = Path::new("/tmp/sample-repo");
    assert_eq!(
        classify_watch_path(root, Path::new("/tmp/sample-repo/src/main.rs")),
        WatchPathClass::File("src/main.rs".to_string())
    );
    assert_eq!(
        classify_watch_path(root, Path::new("/tmp/sample-repo/.git/HEAD")),
        WatchPathClass::GitMeta
    );
    assert_eq!(
        classify_watch_path(root, Path::new("/tmp/sample-repo/.git/index")),
        WatchPathClass::GitMeta
    );
    assert_eq!(
        classify_watch_path(root, Path::new("/tmp/sample-repo/.git/refs/heads/main")),
        WatchPathClass::GitMeta
    );
    for ignored in [
        "/tmp/other-repo/src/main.rs",
        "/tmp/sample-repo/.git/objects/ab/1234",
        "/tmp/sample-repo/.git/index.lock",
        "/tmp/sample-repo/node_modules/pkg/index.js",
        "/tmp/sample-repo/target/debug/app",
        "/tmp/sample-repo/src/.ngw-tmp-123",
        "/tmp/sample-repo/src/foo.rs~",
        "/tmp/sample-repo/.DS_Store",
    ] {
        assert_eq!(
            classify_watch_path(root, Path::new(ignored)),
            WatchPathClass::Ignore,
            "expected Ignore for {ignored}"
        );
    }
}

#[test]
fn watch_state_debounces_real_file_changes_and_ref_counts() {
    let tmp = std::env::temp_dir().join(format!(
        "ngw-watch-test-{}",
        ngworkbench_lib::core::domain::new_id()
    ));
    std::fs::create_dir_all(tmp.join("src")).unwrap();
    std::fs::create_dir_all(tmp.join("target")).unwrap();

    let events: Arc<Mutex<Vec<BuildRepoChangedEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let collector = Arc::clone(&events);
    let state = BuildWatchState::default();

    state
        .watch("repo-1", &tmp, move |ev| {
            collector.lock().unwrap().push(ev);
        })
        .unwrap();
    // Second watch increments refcount without creating a duplicate watcher.
    state.watch("repo-1", &tmp, |_| {}).unwrap();
    assert_eq!(state.watched_count(), 1);

    // Give FSEvents a brief moment to register before modifying files.
    std::thread::sleep(Duration::from_millis(120));
    std::fs::write(tmp.join("target/ignored.o"), "bin").unwrap();
    std::fs::write(tmp.join("src/hello.rs"), "fn main() {}\n").unwrap();

    let deadline = Instant::now() + Duration::from_secs(4);
    let mut saw_hello = false;
    while Instant::now() < deadline {
        let locked = events.lock().unwrap();
        if locked.iter().any(|e| e.paths.iter().any(|p| p == "src/hello.rs")) {
            assert!(
                locked
                    .iter()
                    .all(|e| e.paths.iter().all(|p| !p.starts_with("target/"))),
                "heavy directory should never be emitted"
            );
            saw_hello = true;
            break;
        }
        drop(locked);
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(saw_hello, "expected debounced event containing src/hello.rs");

    // First unwatch keeps watcher alive; second unwatch tears it down.
    state.unwatch("repo-1");
    assert_eq!(state.watched_count(), 1);
    state.unwatch("repo-1");
    assert_eq!(state.watched_count(), 0);

    let _ = std::fs::remove_dir_all(&tmp);
}
