//! Pure Create studio container rules (Stage B): container kinds, starter
//! files, file-name slugs and default paths, collision-free path picking,
//! the OS open command builder, and the built-in template catalogue.
//! No I/O — unit testable.
//!
//! Stage B gate: containers only. Starter files are plain Markdown, CSV, and
//! JSON — there are no editors and no format/fidelity claims in this stage.

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult, ErrorKind};

/// Maximum characters in a container title (after trimming).
pub const MAX_TITLE_CHARS: usize = 120;
/// Maximum characters of the title-derived slug part of a file name.
pub const MAX_SLUG_CHARS: usize = 48;

/// The four Create studio container kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContainerKind {
    Document,
    Slides,
    Spreadsheet,
    Canvas,
}

impl ContainerKind {
    /// Every kind, in UI display order.
    pub const ALL: [ContainerKind; 4] = [
        ContainerKind::Document,
        ContainerKind::Slides,
        ContainerKind::Spreadsheet,
        ContainerKind::Canvas,
    ];

    /// Stable wire/DB name.
    pub fn as_str(self) -> &'static str {
        match self {
            ContainerKind::Document => "document",
            ContainerKind::Slides => "slides",
            ContainerKind::Spreadsheet => "spreadsheet",
            ContainerKind::Canvas => "canvas",
        }
    }

    /// Parse a wire/DB name; unknown values are a validation error.
    pub fn parse(value: &str) -> AppResult<Self> {
        match value {
            "document" => Ok(ContainerKind::Document),
            "slides" => Ok(ContainerKind::Slides),
            "spreadsheet" => Ok(ContainerKind::Spreadsheet),
            "canvas" => Ok(ContainerKind::Canvas),
            other => Err(AppError::new(
                ErrorKind::Validation,
                format!("unknown container kind: {other}"),
            )),
        }
    }

    /// Default folder for this kind, relative to the project root.
    pub fn folder(self) -> &'static str {
        match self {
            ContainerKind::Document => "documents",
            ContainerKind::Slides => "slides",
            ContainerKind::Spreadsheet => "spreadsheets",
            ContainerKind::Canvas => "canvases",
        }
    }

    /// File extension of the starter file (without the dot).
    pub fn extension(self) -> &'static str {
        match self {
            ContainerKind::Document => "md",
            ContainerKind::Slides => "md",
            ContainerKind::Spreadsheet => "csv",
            ContainerKind::Canvas => "canvas",
        }
    }

    /// Starter file content written when the container is created. Plain
    /// text only: Markdown for documents and slides, CSV for spreadsheets,
    /// and a JSON node/edge skeleton for canvases.
    pub fn starter_content(self, title: &str) -> String {
        match self {
            ContainerKind::Document => format!("# {title}\n\n"),
            ContainerKind::Slides => format!("# {title}\n\n## Slide 1\n\n- Point one\n"),
            ContainerKind::Spreadsheet => format!("Item,Notes\n\"{}\",\n", csv_escape(title)),
            ContainerKind::Canvas => "{\"nodes\":[],\"edges\":[]}\n".to_string(),
        }
    }
}

fn csv_escape(value: &str) -> String {
    value.replace('"', "\"\"")
}

/// Lowercase ASCII/Unicode-alphanumeric slug: runs of other characters become
/// one '-', leading/trailing '-' are trimmed, length is capped at
/// `MAX_SLUG_CHARS` (a cut never ends with '-'), and an empty result becomes
/// "untitled".
pub fn slugify(title: &str) -> String {
    let mut out = String::new();
    let mut pending_separator = false;
    for ch in title.trim().chars() {
        if ch.is_alphanumeric() {
            if pending_separator && !out.is_empty() {
                out.push('-');
            }
            pending_separator = false;
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
            if out.chars().count() >= MAX_SLUG_CHARS {
                break;
            }
        } else {
            pending_separator = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    let capped: String = out.chars().take(MAX_SLUG_CHARS).collect();
    let capped = capped.trim_end_matches('-').to_string();
    if capped.is_empty() {
        "untitled".to_string()
    } else {
        capped
    }
}

/// Default relative path for a new container: `<folder>/<slug>.<ext>`.
pub fn default_relative_path(kind: ContainerKind, title: &str) -> String {
    format!(
        "{}/{}.{}",
        kind.folder(),
        slugify(title),
        kind.extension()
    )
}

fn split_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

/// Pick the first free variant of `base`: `base`, then `<dir>/<stem>-2.<ext>`,
/// `<stem>-3.<ext>`, … The `exists` callback decides whether a candidate
/// relative path is taken.
pub fn collision_free_relative_path(base: &str, mut exists: impl FnMut(&str) -> bool) -> String {
    if !exists(base) {
        return base.to_string();
    }
    let (dir, name) = match base.rsplit_once('/') {
        Some((d, n)) => (Some(d), n),
        None => (None, base),
    };
    let (stem, ext) = split_ext(name);
    let mut n = 2u32;
    loop {
        let candidate_name = format!("{stem}-{n}{ext}");
        let candidate = match dir {
            Some(d) => format!("{d}/{candidate_name}"),
            None => candidate_name,
        };
        if !exists(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// Plain file name of a relative path: the part after the last '/'.
pub fn file_name_of(relative_path: &str) -> Option<String> {
    relative_path
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .map(str::to_string)
}

/// Title for a duplicate: `<title> copy`, capped at `MAX_TITLE_CHARS`.
pub fn copy_title(title: &str) -> String {
    let candidate = format!("{} copy", title.trim());
    let capped: String = candidate.chars().take(MAX_TITLE_CHARS).collect();
    let trimmed = capped.trim_end();
    if trimmed.is_empty() {
        "copy".to_string()
    } else {
        trimmed.to_string()
    }
}

/// New relative path next to `current_relative`: same folder, new title slug,
/// same extension (the current file's extension, or the kind's default when
/// the current name has none).
pub fn sibling_relative_path(current_relative: &str, kind: ContainerKind, title: &str) -> String {
    let (folder, name) = match current_relative.rsplit_once('/') {
        Some((dir, name)) => (Some(dir), name),
        None => (None, current_relative),
    };
    let ext = match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => &name[i + 1..],
        _ => kind.extension(),
    };
    let stem = slugify(title);
    match folder {
        Some(dir) => format!("{dir}/{stem}.{ext}"),
        None => format!("{stem}.{ext}"),
    }
}

/// Build the OS command that opens `target` with the user's default
/// application. macOS: `open <target>`; Windows: `cmd /C start "" <target>`;
/// anything else: `xdg-open <target>`. Pure: the service spawns the result.
pub fn open_command(os: &str, target: &str) -> (String, Vec<String>) {
    match os {
        "macos" => ("open".to_string(), vec![target.to_string()]),
        "windows" => (
            "cmd".to_string(),
            vec![
                "/C".to_string(),
                "start".to_string(),
                String::new(),
                target.to_string(),
            ],
        ),
        _ => ("xdg-open".to_string(), vec![target.to_string()]),
    }
}

/// The OS key used with `open_command` for the build target.
pub fn current_os() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    }
}

/// One container created by a template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TemplateItem {
    pub kind: ContainerKind,
    pub title: &'static str,
}

/// A built-in Create studio template (fixed set, no user templates in Stage B).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContainerTemplate {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub items: &'static [TemplateItem],
}

/// Built-in templates: reusable starting structures made of containers.
pub const TEMPLATES: &[ContainerTemplate] = &[
    ContainerTemplate {
        id: "project-kickoff",
        name: "Project kickoff",
        description: "Brief, kickoff notes, action register, and a planning canvas.",
        items: &[
            TemplateItem {
                kind: ContainerKind::Document,
                title: "Project brief",
            },
            TemplateItem {
                kind: ContainerKind::Document,
                title: "Kickoff notes",
            },
            TemplateItem {
                kind: ContainerKind::Spreadsheet,
                title: "Action register",
            },
            TemplateItem {
                kind: ContainerKind::Canvas,
                title: "Kickoff canvas",
            },
        ],
    },
    ContainerTemplate {
        id: "documentation-pack",
        name: "Documentation pack",
        description: "README, getting-started guide, decision log, and an overview deck.",
        items: &[
            TemplateItem {
                kind: ContainerKind::Document,
                title: "README",
            },
            TemplateItem {
                kind: ContainerKind::Document,
                title: "Getting started",
            },
            TemplateItem {
                kind: ContainerKind::Document,
                title: "Decision log",
            },
            TemplateItem {
                kind: ContainerKind::Slides,
                title: "Overview deck",
            },
        ],
    },
    ContainerTemplate {
        id: "study-pack",
        name: "Study pack",
        description: "Lecture notes, summary, flashcard sheet, and a concept map.",
        items: &[
            TemplateItem {
                kind: ContainerKind::Document,
                title: "Lecture notes",
            },
            TemplateItem {
                kind: ContainerKind::Document,
                title: "Summary",
            },
            TemplateItem {
                kind: ContainerKind::Spreadsheet,
                title: "Flashcards",
            },
            TemplateItem {
                kind: ContainerKind::Canvas,
                title: "Concept map",
            },
        ],
    },
];

/// Find a built-in template by id.
pub fn template_by_id(id: &str) -> Option<&'static ContainerTemplate> {
    TEMPLATES.iter().find(|t| t.id == id)
}
