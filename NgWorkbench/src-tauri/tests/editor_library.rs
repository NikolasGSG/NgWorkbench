//! Create studio library tests (E8, C15): recorded opens, pins, ordering,
//! pruning, exclusions, and the combined library listing.

use std::path::PathBuf;

use ngworkbench_lib::core::create_studio;
use ngworkbench_lib::core::domain::Project;
use ngworkbench_lib::core::editor_library;
use ngworkbench_lib::core::persistence::open_cache;
use ngworkbench_lib::core::repositories::{
    self, create_project, list_container_activity, soft_delete_project,
};
use ngworkbench_lib::error::ErrorKind;
use rusqlite::Connection;

const KEY: [u8; 32] = [41u8; 32];

struct Fixture {
    dir: PathBuf,
    app_data: PathBuf,
    conn: Connection,
    project: Project,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ngw-library-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("project");
        let app_data = dir.join("appdata");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&app_data).unwrap();
        let conn = open_cache(&dir.join("cache.db"), &KEY).unwrap();
        let project = Project::new("Studio", root.to_str().unwrap()).unwrap();
        create_project(&conn, &project).unwrap();
        Self {
            dir,
            app_data,
            conn,
            project,
        }
    }

    fn container(&self, title: &str) -> create_studio::ContainerInfo {
        create_studio::create_container(&self.conn, &self.project, "document", title).unwrap()
    }

    fn cleanup(self) {
        drop(self.conn);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn titles(lib: &editor_library::ContainerLibrary) -> Vec<String> {
    lib.entries
        .iter()
        .map(|e| e.container.title.clone())
        .collect()
}

fn pause() {
    std::thread::sleep(std::time::Duration::from_millis(3));
}

#[test]
fn record_open_upserts_counts_and_orders_newest_first() {
    let f = Fixture::new("record");
    let a = f.container("Alpha");
    let b = f.container("Beta");
    let c = f.container("Gamma");

    editor_library::record_container_opened(&f.conn, &a.id, Some("main")).unwrap();
    pause();
    editor_library::record_container_opened(&f.conn, &b.id, Some("main")).unwrap();
    pause();
    editor_library::record_container_opened(&f.conn, &c.id, Some("main")).unwrap();
    let recent = repositories::list_container_recent(&f.conn, 50).unwrap();
    assert_eq!(
        recent.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
        vec![c.id.as_str(), b.id.as_str(), a.id.as_str()]
    );
    assert!(recent.iter().all(|r| r.2 == 1));

    // Opening the same container again updates the row instead of adding one.
    pause();
    editor_library::record_container_opened(&f.conn, &a.id, Some("second")).unwrap();
    let recent = repositories::list_container_recent(&f.conn, 50).unwrap();
    assert_eq!(recent.len(), 3, "recent duplicates update time, never add rows");
    assert_eq!(recent[0].0, a.id);
    assert_eq!(recent[0].2, 2, "open count increments");
    let label: Option<String> = f
        .conn
        .query_row(
            "SELECT window_label FROM container_recent WHERE container_id=?1",
            [&a.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(label.as_deref(), Some("second"));

    // Opening is not an activity event (C16 list has no open/pin events).
    assert!(list_container_activity(&f.conn, &a.id, 50).unwrap().is_empty());

    // Window label without a value is allowed; an invalid label is refused.
    editor_library::record_container_opened(&f.conn, &b.id, None).unwrap();
    let err = editor_library::record_container_opened(&f.conn, &b.id, Some("bad label!")).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);

    // Unknown or trashed containers cannot be recorded.
    let err = editor_library::record_container_opened(&f.conn, "nope", None).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    create_studio::trash_container(&f.conn, &f.app_data, &c.id).unwrap();
    let err = editor_library::record_container_opened(&f.conn, &c.id, None).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    f.cleanup();
}

#[test]
fn recent_cap_prunes_oldest_rows() {
    let f = Fixture::new("prune");
    let mut ids = Vec::new();
    for i in 0..52 {
        let info = f.container(&format!("Doc {i:02}"));
        editor_library::record_container_opened(&f.conn, &info.id, None).unwrap();
        ids.push(info.id);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let recent = repositories::list_container_recent(&f.conn, 500).unwrap();
    assert_eq!(recent.len(), editor_library::RECENT_KEEP);
    assert_eq!(recent.len(), 50);
    let kept: Vec<&str> = recent.iter().map(|r| r.0.as_str()).collect();
    assert!(!kept.contains(&ids[0].as_str()), "oldest row is pruned");
    assert!(!kept.contains(&ids[1].as_str()), "second oldest row is pruned");
    assert_eq!(kept[0], ids[51], "newest row is first");
    assert_eq!(kept[kept.len() - 1], ids[2], "oldest kept row is last");
    // The limit argument is bounded.
    assert_eq!(repositories::list_container_recent(&f.conn, 1).unwrap().len(), 1);
    f.cleanup();
}

#[test]
fn pins_lead_the_library_and_survive_trash_and_restore() {
    let f = Fixture::new("pins");
    let a = f.container("Alpha");
    let b = f.container("Beta");
    let c = f.container("Gamma");

    let lib = editor_library::list_container_library(&f.conn, Some(&f.project.id)).unwrap();
    assert_eq!(titles(&lib), vec!["Alpha", "Beta", "Gamma"]);
    assert!(lib.entries.iter().all(|e| !e.pinned && e.last_opened_at.is_none() && e.open_count == 0));

    // Pin Beta first, then Alpha: the newest pin comes first.
    editor_library::set_container_pinned(&f.conn, &b.id, true).unwrap();
    pause();
    editor_library::set_container_pinned(&f.conn, &a.id, true).unwrap();
    let lib = editor_library::list_container_library(&f.conn, Some(&f.project.id)).unwrap();
    assert_eq!(titles(&lib), vec!["Alpha", "Beta", "Gamma"]);
    assert!(lib.entries[0].pinned && lib.entries[1].pinned && !lib.entries[2].pinned);
    assert!(lib.entries[0].pinned_at.unwrap() > lib.entries[1].pinned_at.unwrap());
    let alpha_pin_time = lib.entries[0].pinned_at;

    // Pinning an already pinned container keeps its first pin time.
    pause();
    editor_library::set_container_pinned(&f.conn, &a.id, true).unwrap();
    let lib = editor_library::list_container_library(&f.conn, Some(&f.project.id)).unwrap();
    assert_eq!(lib.entries[0].pinned_at, alpha_pin_time);

    // A recent open sorts after every pinned entry.
    pause();
    editor_library::record_container_opened(&f.conn, &c.id, None).unwrap();
    let lib = editor_library::list_container_library(&f.conn, Some(&f.project.id)).unwrap();
    assert_eq!(titles(&lib), vec!["Alpha", "Beta", "Gamma"]);
    assert_eq!(lib.entries[2].open_count, 1);

    // Trash a pinned container: hidden from the library, pin row kept.
    create_studio::trash_container(&f.conn, &f.app_data, &b.id).unwrap();
    let lib = editor_library::list_container_library(&f.conn, Some(&f.project.id)).unwrap();
    assert_eq!(titles(&lib), vec!["Alpha", "Gamma"]);
    assert!(repositories::list_container_pins(&f.conn)
        .unwrap()
        .iter()
        .any(|(id, _)| id == &b.id));

    // Restore brings the pin back.
    create_studio::restore_container(&f.conn, &f.app_data, &b.id).unwrap();
    let lib = editor_library::list_container_library(&f.conn, Some(&f.project.id)).unwrap();
    assert_eq!(titles(&lib), vec!["Alpha", "Beta", "Gamma"]);
    let beta = lib.entries.iter().find(|e| e.container.id == b.id).unwrap();
    assert!(beta.pinned);

    // Unpin Alpha: Beta stays pinned, then the recent Gamma, then Alpha.
    editor_library::set_container_pinned(&f.conn, &a.id, false).unwrap();
    let lib = editor_library::list_container_library(&f.conn, Some(&f.project.id)).unwrap();
    assert_eq!(titles(&lib), vec!["Beta", "Gamma", "Alpha"]);
    assert!(!lib.entries[2].pinned);

    // Refusals: unknown and trashed containers cannot be pinned or unpinned.
    let err = editor_library::set_container_pinned(&f.conn, "nope", true).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    create_studio::trash_container(&f.conn, &f.app_data, &c.id).unwrap();
    let err = editor_library::set_container_pinned(&f.conn, &c.id, true).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    let err = editor_library::set_container_pinned(&f.conn, &c.id, false).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    f.cleanup();
}

#[test]
fn library_excludes_trashed_and_deleted_projects_and_scopes_by_project() {
    let f = Fixture::new("scope");
    let second_root = f.dir.join("project-two");
    std::fs::create_dir_all(&second_root).unwrap();
    let second = Project::new("Second", second_root.to_str().unwrap()).unwrap();
    create_project(&f.conn, &second).unwrap();

    let a = f.container("Alpha");
    let b = f.container("Beta");
    let c = create_studio::create_container(&f.conn, &second, "document", "Charlie").unwrap();
    create_studio::create_container(&f.conn, &second, "document", "Delta").unwrap();

    let all = editor_library::list_container_library(&f.conn, None).unwrap();
    assert_eq!(titles(&all), vec!["Alpha", "Beta", "Charlie", "Delta"]);
    let first_only = editor_library::list_container_library(&f.conn, Some(&f.project.id)).unwrap();
    assert_eq!(titles(&first_only), vec!["Alpha", "Beta"]);
    let second_only = editor_library::list_container_library(&f.conn, Some(&second.id)).unwrap();
    assert_eq!(titles(&second_only), vec!["Charlie", "Delta"]);

    // Trashed containers are excluded in every scope.
    create_studio::trash_container(&f.conn, &f.app_data, &a.id).unwrap();
    let all = editor_library::list_container_library(&f.conn, None).unwrap();
    assert_eq!(titles(&all), vec!["Beta", "Charlie", "Delta"]);
    let first_only = editor_library::list_container_library(&f.conn, Some(&f.project.id)).unwrap();
    assert_eq!(titles(&first_only), vec!["Beta"]);

    // A deleted project hides its containers and pins everywhere.
    editor_library::set_container_pinned(&f.conn, &c.id, true).unwrap();
    soft_delete_project(&f.conn, &second.id).unwrap();
    let all = editor_library::list_container_library(&f.conn, None).unwrap();
    assert_eq!(titles(&all), vec!["Beta"]);
    let hidden_scope = editor_library::list_container_library(&f.conn, Some(&second.id)).unwrap();
    assert!(hidden_scope.entries.is_empty());

    // Restoring the trashed container returns it to the listing.
    create_studio::restore_container(&f.conn, &f.app_data, &a.id).unwrap();
    let all = editor_library::list_container_library(&f.conn, None).unwrap();
    assert_eq!(titles(&all), vec!["Alpha", "Beta"]);

    // Unknown project scope is simply empty at the service level.
    let none = editor_library::list_container_library(&f.conn, Some("no-such-project")).unwrap();
    assert!(none.entries.is_empty());

    // Every entry carries the container facts the UI needs.
    let entry = all
        .entries
        .iter()
        .find(|e| e.container.id == b.id)
        .unwrap();
    assert_eq!(entry.container.relative_path, "documents/beta.md");
    assert!(entry.container.exists);
    f.cleanup();
}
