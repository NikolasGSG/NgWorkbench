//! Pure Research studio rules: note slugs/paths, title and tag validation,
//! note starter templates, source field validation, the OS open-command
//! builder, and the literal text search matcher. No I/O — unit testable
//! through the service tests in `tests/research_studio.rs`.

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult, ErrorKind};

/// Maximum characters in a note/source title (after trimming).
pub const MAX_TITLE_CHARS: usize = 120;
/// Maximum characters of the title-derived slug part of a file name.
pub const MAX_SLUG_CHARS: usize = 48;
/// Maximum characters in a tag name (after trimming).
pub const MAX_TAG_CHARS: usize = 48;
/// Folder under the project root holding research note files.
pub const NOTES_FOLDER: &str = "notes";

/// Lowercase alphanumeric slug: runs of other characters become one '-',
/// leading/trailing '-' trimmed, capped at `MAX_SLUG_CHARS` (a cut never
/// ends with '-'), empty result becomes "untitled".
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
    let trimmed = out.trim_end_matches('-');
    if trimmed.is_empty() {
        "untitled".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Default relative path for a new note: `notes/<slug>.md`.
pub fn default_note_path(title: &str) -> String {
    format!("{NOTES_FOLDER}/{}.md", slugify(title))
}

/// Default relative path for a source's reading note:
/// `notes/<slug>-reading.md`.
pub fn default_reading_note_path(source_title: &str) -> String {
    format!("{NOTES_FOLDER}/{}-reading.md", slugify(source_title))
}

/// First collision-free variant of `base`: itself, then `<stem>-2<ext>`, …
fn collision_free_with(base: &str, exists: impl Fn(&str) -> bool) -> String {
    if !exists(base) {
        return base.to_string();
    }
    let (stem, ext) = match base.rfind('.') {
        Some(i) if i > 0 && !base[..i].ends_with('/') => (&base[..i], &base[i..]),
        _ => (base, ""),
    };
    let mut n = 2u32;
    loop {
        let candidate = format!("{stem}-{n}{ext}");
        if !exists(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// Collision-free variant of `base` against a predicate (live DB rows + disk).
pub fn collision_free_path(base: &str, taken: impl Fn(&str) -> bool) -> String {
    collision_free_with(base, taken)
}

/// Validate and trim a note/source title.
pub fn validate_title(title: &str) -> AppResult<String> {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return Err(AppError::new(
            ErrorKind::Validation,
            "title must not be empty",
        ));
    }
    if trimmed.chars().count() > MAX_TITLE_CHARS {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!("title is too long (max {MAX_TITLE_CHARS} characters)"),
        ));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(AppError::new(
            ErrorKind::Validation,
            "title must not contain control characters",
        ));
    }
    Ok(trimmed.to_string())
}

/// Validate and trim a tag name.
pub fn validate_tag_name(name: &str) -> AppResult<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(AppError::new(
            ErrorKind::Validation,
            "tag name must not be empty",
        ));
    }
    if trimmed.chars().count() > MAX_TAG_CHARS {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!("tag name is too long (max {MAX_TAG_CHARS} characters)"),
        ));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(AppError::new(
            ErrorKind::Validation,
            "tag name must not contain control characters",
        ));
    }
    Ok(trimmed.to_string())
}

/// Valid `research_source.source_type` values (mirrors the migration CHECK).
pub const SOURCE_TYPES: &[&str] = &["web", "book", "paper", "article", "video", "other"];
/// Valid `research_source.status` values (mirrors the migration CHECK).
pub const SOURCE_STATUSES: &[&str] = &["to_read", "reading", "read"];

pub fn validate_source_type(value: &str) -> AppResult<String> {
    let v = value.trim();
    if SOURCE_TYPES.contains(&v) {
        Ok(v.to_string())
    } else {
        Err(AppError::new(
            ErrorKind::Validation,
            format!(
                "unknown source type '{value}' (valid: {})",
                SOURCE_TYPES.join(", ")
            ),
        ))
    }
}

pub fn validate_source_status(value: &str) -> AppResult<String> {
    let v = value.trim();
    if SOURCE_STATUSES.contains(&v) {
        Ok(v.to_string())
    } else {
        Err(AppError::new(
            ErrorKind::Validation,
            format!(
                "unknown source status '{value}' (valid: {})",
                SOURCE_STATUSES.join(", ")
            ),
        ))
    }
}

pub fn validate_year(year: Option<i64>) -> AppResult<Option<i64>> {
    match year {
        Some(y) if !(0..=9999).contains(&y) => Err(AppError::new(
            ErrorKind::Validation,
            "year must be between 0 and 9999",
        )),
        other => Ok(other),
    }
}

/// One built-in note starter template (fixed catalogue, no user templates).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteTemplate {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
}

/// The built-in note templates offered when creating a research note.
pub const NOTE_TEMPLATES: &[NoteTemplate] = &[
    NoteTemplate {
        id: "research",
        label: "Research note",
        description: "Question, sources, findings, summary",
    },
    NoteTemplate {
        id: "reading",
        label: "Reading note",
        description: "Excerpt (source words), my notes, summary",
    },
    NoteTemplate {
        id: "idea",
        label: "Idea",
        description: "Idea, why it matters, next steps",
    },
    NoteTemplate {
        id: "meeting",
        label: "Meeting note",
        description: "Agenda, notes, decisions, actions (planning lives in Operate)",
    },
];

/// Starter Markdown for a template id and title. `None`, `""` and `"none"`
/// get the plain `# Title` starter. Unknown ids are a Validation error.
pub fn template_starter(template_id: Option<&str>, title: &str) -> AppResult<String> {
    match template_id {
        None | Some("") | Some("none") => Ok(format!("# {title}\n\n")),
        Some("research") => Ok(format!(
            "# {title}\n\n## Question\n\n## Sources\n\n## Findings\n\n## Summary\n"
        )),
        Some("reading") => Ok(format!(
            "# {title}\n\n## Excerpt (source words)\n\n## My notes\n\n## Summary\n"
        )),
        Some("idea") => Ok(format!(
            "# {title}\n\n## Idea\n\n## Why it matters\n\n## Next steps\n"
        )),
        Some("meeting") => Ok(format!(
            "# {title}\n\n## Agenda\n\n## Notes\n\n## Decisions\n\n## Actions\n"
        )),
        Some(other) => Err(AppError::new(
            ErrorKind::Validation,
            format!(
                "unknown note template: {other} (valid: none, research, reading, idea, meeting)"
            ),
        )),
    }
}

/// Starter Markdown for a source's auto-created reading note. The citation
/// line is generated text in the new file only; excerpts stay user-pasted.
pub fn reading_note_starter(source_title: &str, citation_line: &str) -> String {
    let citation = if citation_line.trim().is_empty() {
        String::new()
    } else {
        format!("Citation: {}\n\n", citation_line.trim())
    };
    format!(
        "# {source_title} — reading notes\n\n{citation}## Excerpt (source words)\n\nPaste the excerpt here.\n\n## My notes\n\n## Summary\n"
    )
}

/// The OS default-app open command for a target path: program + args.
/// Pure builder so the service only spawns; `os` is injectable for tests.
pub fn open_command(os: &str, target: &str) -> (String, Vec<String>) {
    match os {
        "windows" => (
            "cmd".to_string(),
            vec!["/C".to_string(), "start".to_string(), "".to_string(), target.to_string()],
        ),
        "linux" => ("xdg-open".to_string(), vec![target.to_string()]),
        _ => ("open".to_string(), vec![target.to_string()]),
    }
}

/// Current OS name for `open_command` ("macos" falls through to `open`).
pub fn current_os() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        "macos"
    }
}

/// One literal-search match inside a text file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TextMatch {
    /// 1-based line number of the first line containing every token.
    pub line: usize,
    /// The matching line, trimmed and capped for display.
    pub snippet: String,
}

/// Query tokens: whitespace-split, lowercased, empties dropped.
pub fn search_tokens(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .map(|t| t.to_lowercase())
        .filter(|t| !t.is_empty())
        .collect()
}

/// Case-insensitive literal AND search: a line matches when it contains
/// every token. Returns at most `limit` matches (first match per file is
/// what callers normally use). Pure text in, no regex/FTS syntax.
pub fn find_matches(content: &str, query: &str, limit: usize) -> Vec<TextMatch> {
    let tokens = search_tokens(query);
    if tokens.is_empty() || limit == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (idx, line) in content.lines().enumerate() {
        let lower = line.to_lowercase();
        if tokens.iter().all(|t| lower.contains(t.as_str())) {
            out.push(TextMatch {
                line: idx + 1,
                snippet: snippet_of(line),
            });
            if out.len() >= limit {
                break;
            }
        }
    }
    out
}

fn snippet_of(line: &str) -> String {
    let trimmed = line.trim();
    const MAX_SNIPPET_CHARS: usize = 160;
    if trimmed.chars().count() <= MAX_SNIPPET_CHARS {
        trimmed.to_string()
    } else {
        let cut: String = trimmed.chars().take(MAX_SNIPPET_CHARS).collect();
        format!("{cut}…")
    }
}

/// True when every query token appears (case-insensitively) in `haystack`.
pub fn contains_all_tokens(haystack: &str, tokens: &[String]) -> bool {
    if tokens.is_empty() {
        return false;
    }
    let lower = haystack.to_lowercase();
    tokens.iter().all(|t| lower.contains(t.as_str()))
}

/// Validate a single path segment (note id / window label) before it is
/// joined under an app-data directory. Rejects separators and traversal.
pub fn validate_path_segment(segment: &str, field: &str) -> AppResult<String> {
    let trimmed = segment.trim();
    let ok = !trimmed.is_empty()
        && trimmed.len() <= 128
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if ok {
        Ok(trimmed.to_string())
    } else {
        Err(AppError::new(
            ErrorKind::Validation,
            format!("{field} is not a valid name: {segment}"),
        ))
    }
}

// ---------- BibTeX import/export (U4) ----------

/// One parsed BibTeX entry: type + cite key + lowercased fields.
#[derive(Debug, Clone, PartialEq)]
pub struct BibEntry {
    pub entry_type: String,
    pub key: String,
    pub fields: Vec<(String, String)>,
    pub line: usize,
}

impl BibEntry {
    pub fn field(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

/// Fields needed to format one source as a BibTeX entry.
#[derive(Debug, Clone, PartialEq)]
pub struct BibSource {
    pub title: String,
    pub authors: String,
    pub year: Option<i64>,
    pub source_type: String,
    pub url: String,
    pub doi: String,
    pub publisher: String,
}

fn bib_escape(value: &str) -> String {
    value
        .replace('\\', "")
        .replace(['{', '}'], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn bib_key(authors: &str, year: Option<i64>) -> String {
    let first = authors.split(';').next().unwrap_or("").trim();
    let surname_raw = if let Some((before, _)) = first.split_once(',') {
        before.trim()
    } else {
        first.split_whitespace().last().unwrap_or("")
    };
    let surname: String = surname_raw
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let base = if surname.is_empty() { "anon".to_string() } else { surname };
    match year {
        Some(y) => format!("{base}{y}"),
        None => format!("{base}nd"),
    }
}

/// Format one source as a BibTeX entry (mirrors the TS formatter).
pub fn format_bibtex_entry(source: &BibSource) -> String {
    let entry_type = match source.source_type.as_str() {
        "paper" | "article" => "article",
        "book" => "book",
        _ => "misc",
    };
    fn push_field(lines: &mut Vec<String>, name: &str, value: &str) {
        let escaped = bib_escape(value);
        if !escaped.is_empty() {
            lines.push(format!("  {name} = {{{escaped}}}"));
        }
    }
    let mut lines: Vec<String> = Vec::new();
    push_field(&mut lines, "author", &source.authors);
    push_field(&mut lines, "title", &source.title);
    if let Some(year) = source.year {
        lines.push(format!("  year = {{{year}}}"));
    }
    push_field(&mut lines, "publisher", &source.publisher);
    push_field(&mut lines, "url", &source.url);
    push_field(&mut lines, "doi", &source.doi);
    format!(
        "@{entry_type}{{{},\n{}\n}}",
        bib_key(&source.authors, source.year),
        lines.join(",\n")
    )
}

/// Format a whole bibliography file body.
pub fn format_bibtex(sources: &[BibSource]) -> String {
    let mut out = String::from("% NgWorkbench research bibliography\n");
    for source in sources {
        out.push('\n');
        out.push_str(&format_bibtex_entry(source));
        out.push('\n');
    }
    out
}

struct BibScanner {
    chars: Vec<char>,
    pos: usize,
    line: usize,
}

impl BibScanner {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }
    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += 1;
        if c == '\n' {
            self.line += 1;
        }
        Some(c)
    }
    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(c) if c.is_whitespace()) {
            self.bump();
        }
    }
    fn err(&self, what: &str) -> AppError {
        AppError::new(
            ErrorKind::Validation,
            format!("BibTeX line {}: {what}", self.line),
        )
    }
}

/// Parse BibTeX entries. Conservative grammar: `@type{key, field = value, …}`
/// with brace-balanced, double-quoted, or bare values. `@comment`/`@string`/
/// `@preamble` entries and `%` comments are skipped. Any structural error is
/// a Validation error naming its 1-based line; nothing is partially returned.
pub fn parse_bibtex(content: &str) -> AppResult<Vec<BibEntry>> {
    let mut scanner = BibScanner {
        chars: content.chars().collect(),
        pos: 0,
        line: 1,
    };
    let mut entries = Vec::new();
    loop {
        // Skip inter-entry text (comments and whitespace).
        match scanner.peek() {
            None => break,
            Some('%') => {
                while let Some(c) = scanner.peek() {
                    if c == '\n' {
                        break;
                    }
                    scanner.bump();
                }
            }
            Some('@') => {
                scanner.bump();
                let entry_line = scanner.line;
                let mut entry_type = String::new();
                while matches!(scanner.peek(), Some(c) if c.is_ascii_alphabetic()) {
                    entry_type.push(scanner.bump().unwrap_or_default());
                }
                let entry_type = entry_type.to_lowercase();
                scanner.skip_ws();
                let open = scanner.peek();
                if open != Some('{') && open != Some('(') {
                    return Err(scanner.err(&format!("expected '{{' after @{entry_type}")));
                }
                let close = if open == Some('{') { '}' } else { ')' };
                scanner.bump();
                if entry_type == "comment" || entry_type == "string" || entry_type == "preamble" {
                    skip_balanced(&mut scanner, close)?;
                    continue;
                }
                // Cite key up to ',' or the closing delimiter.
                let mut key = String::new();
                loop {
                    match scanner.peek() {
                        None => return Err(scanner.err("unterminated BibTeX entry")),
                        Some(',') => {
                            scanner.bump();
                            break;
                        }
                        Some(c) if c == close => {
                            scanner.bump();
                            break;
                        }
                        Some(c) => {
                            key.push(c);
                            scanner.bump();
                        }
                    }
                }
                let mut fields = Vec::new();
                loop {
                    scanner.skip_ws();
                    match scanner.peek() {
                        None => return Err(scanner.err("unterminated BibTeX entry")),
                        Some(c) if c == close => {
                            scanner.bump();
                            break;
                        }
                        Some(',') => {
                            scanner.bump();
                        }
                        Some(_) => {
                            let mut name = String::new();
                            while matches!(scanner.peek(), Some(c) if c.is_ascii_alphanumeric() || c == '_' || c == '-') {
                                name.push(scanner.bump().unwrap_or_default());
                            }
                            if name.is_empty() {
                                return Err(scanner.err("expected a field name"));
                            }
                            scanner.skip_ws();
                            if scanner.bump() != Some('=') {
                                return Err(scanner.err(&format!("expected '=' after field '{name}'")));
                            }
                            scanner.skip_ws();
                            let value = parse_bib_value(&mut scanner)?;
                            fields.push((name.to_lowercase(), value));
                            scanner.skip_ws();
                            match scanner.peek() {
                                Some(',') => {
                                    scanner.bump();
                                }
                                Some(c) if c == close => {}
                                _ => return Err(scanner.err("expected ',' or closing delimiter after field value")),
                            }
                        }
                    }
                }
                entries.push(BibEntry {
                    entry_type,
                    key: key.trim().to_string(),
                    fields,
                    line: entry_line,
                });
            }
            Some(_) => {
                scanner.bump();
            }
        }
    }
    Ok(entries)
}

fn skip_balanced(scanner: &mut BibScanner, close: char) -> AppResult<()> {
    let open = if close == '}' { '{' } else { '(' };
    let mut depth = 1usize;
    while let Some(c) = scanner.bump() {
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return Ok(());
            }
        }
    }
    Err(scanner.err("unterminated BibTeX entry"))
}

fn parse_bib_value(scanner: &mut BibScanner) -> AppResult<String> {
    match scanner.peek() {
        Some('{') => {
            scanner.bump();
            let mut depth = 1usize;
            let mut out = String::new();
            while let Some(c) = scanner.bump() {
                if c == '{' {
                    depth += 1;
                    out.push(c);
                } else if c == '}' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    out.push(c);
                } else {
                    out.push(c);
                }
            }
            if depth != 0 {
                return Err(scanner.err("unterminated braced BibTeX value"));
            }
            Ok(clean_bib_value(&out))
        }
        Some('"') => {
            scanner.bump();
            let mut out = String::new();
            let mut brace_depth = 0usize;
            loop {
                match scanner.bump() {
                    None => return Err(scanner.err("unterminated quoted BibTeX value")),
                    Some('"') if brace_depth == 0 => break,
                    Some('{') => {
                        brace_depth += 1;
                        out.push('{');
                    }
                    Some('}') => {
                        brace_depth = brace_depth.saturating_sub(1);
                        out.push('}');
                    }
                    Some(c) => out.push(c),
                }
            }
            Ok(clean_bib_value(&out))
        }
        Some(_) => {
            let mut out = String::new();
            while let Some(c) = scanner.peek() {
                if c == ',' || c == '}' || c == ')' {
                    break;
                }
                out.push(c);
                scanner.bump();
            }
            Ok(clean_bib_value(&out))
        }
        None => Err(scanner.err("missing BibTeX field value")),
    }
}

fn clean_bib_value(raw: &str) -> String {
    raw.replace(['{', '}'], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Normalized DOI for dedupe (lowercase, scheme/prefix stripped).
pub fn normalize_doi(doi: &str) -> String {
    let lowered = doi.trim().to_lowercase();
    let stripped = lowered
        .strip_prefix("https://doi.org/")
        .or_else(|| lowered.strip_prefix("http://doi.org/"))
        .or_else(|| lowered.strip_prefix("https://dx.doi.org/"))
        .or_else(|| lowered.strip_prefix("doi:"))
        .unwrap_or(&lowered);
    stripped.trim().to_string()
}

/// Normalized title key for dedupe (lowercase alphanumeric words).
pub fn normalize_title_key(title: &str) -> String {
    let cleaned: String = title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() || c.is_whitespace() { c } else { ' ' })
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}
