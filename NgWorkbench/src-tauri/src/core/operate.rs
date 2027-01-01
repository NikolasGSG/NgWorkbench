//! Pure Operate studio rules (Stage E, slice O1): records, limits,
//! validation, agenda suggestions, review-packet Markdown outline, link
//! scheme validation, the OS open-command builder, calendar overlap helper,
//! and time-block validation. No I/O — testable through `tests/operate.rs`
//! and the service tests.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::core::civil::{civil_from_days, MS_PER_DAY};
use crate::core::domain::{new_id, now_ms, Decision, Priority, Task, TaskStatus};
use crate::core::research;
use crate::error::{AppError, AppResult, ErrorKind};

/// Maximum characters in a meeting title (after trimming).
pub const MAX_MEETING_TITLE_CHARS: usize = 160;
/// Maximum characters in a contact name.
pub const MAX_CONTACT_NAME_CHARS: usize = 120;
/// Maximum characters in a contact detail field (organization/role/email/phone).
pub const MAX_CONTACT_FIELD_CHARS: usize = 120;
/// Maximum characters in contact notes.
pub const MAX_CONTACT_NOTES_CHARS: usize = 2_000;
/// Maximum characters in a log summary.
pub const MAX_LOG_SUMMARY_CHARS: usize = 500;
/// Maximum characters in a stored link URI.
pub const MAX_LINK_URI_CHARS: usize = 2_048;
/// Maximum characters in a follow-up title.
pub const MAX_FOLLOW_UP_TITLE_CHARS: usize = 160;
/// Maximum characters in a review packet title.
pub const MAX_PACKET_TITLE_CHARS: usize = 160;
/// Maximum characters in a review packet item label.
pub const MAX_PACKET_LABEL_CHARS: usize = 200;
/// Maximum characters in a time block title.
pub const MAX_TIME_BLOCK_TITLE_CHARS: usize = 160;
/// Maximum characters in a dataset title.
pub const MAX_DATASET_TITLE_CHARS: usize = 160;
/// Maximum characters in an agenda item text.
pub const MAX_AGENDA_TEXT_CHARS: usize = 200;
/// Maximum characters in a participant name.
pub const MAX_PARTICIPANT_NAME_CHARS: usize = 120;
/// Maximum characters in a meeting location.
pub const MAX_LOCATION_CHARS: usize = 200;
/// Maximum characters in a referenced entity id.
pub const MAX_ENTITY_ID_CHARS: usize = 64;

/// Meeting duration bounds in minutes.
pub const MIN_MEETING_MINUTES: i64 = 5;
pub const MAX_MEETING_MINUTES: i64 = 1_440;

/// Per-meeting / per-packet item caps.
pub const MAX_MEETING_PARTICIPANTS: usize = 200;
pub const MAX_AGENDA_ITEMS: usize = 200;
pub const MAX_MEETING_ACTIONS: usize = 200;
pub const MAX_PACKET_ITEMS: usize = 100;
/// Maximum suggestions returned by the agenda builder.
pub const MAX_AGENDA_SUGGESTIONS: usize = 50;
/// Maximum length of one time block (24 hours).
pub const MAX_TIME_BLOCK_MS: i64 = 24 * 60 * 60 * 1_000;

pub const MEETING_STATUSES: &[&str] = &["planned", "held", "cancelled"];
pub const PARTICIPANT_ROLES: &[&str] = &["organizer", "attendee"];
pub const COMMUNICATION_KINDS: &[&str] = &["email", "call", "message", "meeting", "other"];
pub const FOLLOW_UP_STATUSES: &[&str] = &["open", "done"];
/// Entity types an agenda item may reference (a follow-up comes from the
/// agenda suggestion builder).
pub const AGENDA_ENTITY_TYPES: &[&str] = &[
    "task",
    "note",
    "container",
    "decision_log",
    "research_source",
    "meeting",
    "follow_up",
];
/// Entity types a review packet item may hold (openable project artifacts).
pub const PACKET_ITEM_TYPES: &[&str] = &[
    "task",
    "note",
    "container",
    "decision_log",
    "research_source",
    "meeting",
];

fn validation(message: impl Into<String>) -> AppError {
    AppError::new(ErrorKind::Validation, message)
}

/// Validate a required single-line text field: trim, non-empty, max chars, no
/// control characters. `allow_newlines` allows `\n` and `\t` for multi-line
/// notes; other control characters are always rejected.
fn validate_text(field: &str, value: &str, max: usize, allow_newlines: bool) -> AppResult<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(validation(format!("{field} must not be empty")));
    }
    if trimmed.chars().count() > max {
        return Err(validation(format!(
            "{field} is too long (max {max} characters)"
        )));
    }
    let has_bad_control = trimmed.chars().any(|c| {
        if c == '\n' || (allow_newlines && c == '\t') {
            !allow_newlines
        } else {
            c.is_control()
        }
    });
    if has_bad_control {
        return Err(validation(format!(
            "{field} must not contain control characters"
        )));
    }
    Ok(trimmed.to_string())
}

fn validate_optional_text(
    field: &str,
    value: &str,
    max: usize,
    allow_newlines: bool,
) -> AppResult<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    validate_text(field, trimmed, max, allow_newlines)
}

fn validate_choice(field: &str, value: &str, allowed: &[&str]) -> AppResult<String> {
    let v = value.trim();
    if allowed.contains(&v) {
        Ok(v.to_string())
    } else {
        Err(validation(format!(
            "{field} must be one of: {}",
            allowed.join(", ")
        )))
    }
}

/// Validate and trim an id field.
pub fn validate_id(field: &str, value: &str) -> AppResult<String> {
    let v = value.trim();
    if v.is_empty() {
        return Err(validation(format!("{field} must not be empty")));
    }
    if v.chars().count() > MAX_ENTITY_ID_CHARS {
        return Err(validation(format!(
            "{field} is too long (max {MAX_ENTITY_ID_CHARS} characters)"
        )));
    }
    if v.chars().any(|c| c.is_control()) {
        return Err(validation(format!(
            "{field} must not contain control characters"
        )));
    }
    Ok(v.to_string())
}

/// Validate a required positive unix-ms timestamp.
pub fn validate_timestamp(field: &str, value: i64) -> AppResult<i64> {
    if value <= 0 {
        return Err(validation(format!(
            "{field} must be a positive timestamp (unix milliseconds)"
        )));
    }
    Ok(value)
}

pub fn validate_meeting_title(title: &str) -> AppResult<String> {
    validate_text("meeting title", title, MAX_MEETING_TITLE_CHARS, false)
}

pub fn validate_meeting_location(location: &str) -> AppResult<String> {
    validate_optional_text(
        "meeting location",
        location,
        MAX_LOCATION_CHARS,
        false,
    )
}

pub fn validate_meeting_duration(minutes: i64) -> AppResult<i64> {
    if !(MIN_MEETING_MINUTES..=MAX_MEETING_MINUTES).contains(&minutes) {
        return Err(validation(format!(
            "duration_minutes must be between {MIN_MEETING_MINUTES} and {MAX_MEETING_MINUTES}"
        )));
    }
    Ok(minutes)
}

pub fn validate_meeting_status(status: &str) -> AppResult<String> {
    validate_choice("meeting status", status, MEETING_STATUSES)
}

fn normalize_meeting_status(status: &str) -> AppResult<String> {
    if status.trim().is_empty() {
        Ok("planned".to_string())
    } else {
        validate_meeting_status(status)
    }
}

pub fn validate_participant_name(name: &str) -> AppResult<String> {
    validate_text(
        "participant name",
        name,
        MAX_PARTICIPANT_NAME_CHARS,
        false,
    )
}

pub fn validate_participant_role(role: &str) -> AppResult<String> {
    validate_choice("participant role", role, PARTICIPANT_ROLES)
}

fn normalize_participant_role(role: &str) -> AppResult<String> {
    if role.trim().is_empty() {
        Ok("attendee".to_string())
    } else {
        validate_participant_role(role)
    }
}

pub fn validate_agenda_text(text: &str) -> AppResult<String> {
    validate_text("agenda item text", text, MAX_AGENDA_TEXT_CHARS, false)
}

pub fn validate_contact_name(name: &str) -> AppResult<String> {
    validate_text("contact name", name, MAX_CONTACT_NAME_CHARS, false)
}

pub fn validate_contact_field(field: &str, value: &str) -> AppResult<String> {
    validate_optional_text(field, value, MAX_CONTACT_FIELD_CHARS, false)
}

pub fn validate_contact_notes(notes: &str) -> AppResult<String> {
    validate_optional_text("contact notes", notes, MAX_CONTACT_NOTES_CHARS, true)
}

pub fn validate_log_summary(summary: &str) -> AppResult<String> {
    validate_text("log summary", summary, MAX_LOG_SUMMARY_CHARS, false)
}

pub fn validate_communication_kind(kind: &str) -> AppResult<String> {
    validate_choice("communication kind", kind, COMMUNICATION_KINDS)
}

pub fn validate_follow_up_title(title: &str) -> AppResult<String> {
    validate_text("follow-up title", title, MAX_FOLLOW_UP_TITLE_CHARS, false)
}

pub fn validate_follow_up_status(status: &str) -> AppResult<String> {
    validate_choice("follow-up status", status, FOLLOW_UP_STATUSES)
}

pub fn validate_packet_title(title: &str) -> AppResult<String> {
    validate_text("packet title", title, MAX_PACKET_TITLE_CHARS, false)
}

pub fn validate_packet_label(label: &str) -> AppResult<String> {
    validate_text("item label", label, MAX_PACKET_LABEL_CHARS, false)
}

pub fn validate_time_block_title(title: &str) -> AppResult<String> {
    validate_text(
        "time block title",
        title,
        MAX_TIME_BLOCK_TITLE_CHARS,
        false,
    )
}

pub fn validate_dataset_title(title: &str) -> AppResult<String> {
    validate_text("dataset title", title, MAX_DATASET_TITLE_CHARS, false)
}

/// Validate a time block window: start > 0, end after start, at most 24 hours.
pub fn validate_time_block_window(start_ts: i64, end_ts: i64) -> AppResult<(i64, i64)> {
    validate_timestamp("start_ts", start_ts)?;
    if end_ts <= start_ts {
        return Err(validation("end_ts must be after start_ts"));
    }
    let duration = end_ts.saturating_sub(start_ts);
    if duration > MAX_TIME_BLOCK_MS {
        return Err(validation("a time block must be at most 24 hours"));
    }
    Ok((start_ts, end_ts))
}

/// Half-open interval overlap: `[a_start, a_end)` intersects `[b_start, b_end)`.
pub fn intervals_overlap(a_start: i64, a_end: i64, b_start: i64, b_end: i64) -> bool {
    a_start < b_end && b_start < a_end
}

/// Validate an optional external link. Empty becomes `""`. Accepted schemes:
/// `http://`, `https://`, `mailto:` (case-insensitive scheme); no whitespace
/// or control characters; max 2,048 characters.
pub fn validate_link_uri(uri: &str) -> AppResult<String> {
    let trimmed = uri.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if trimmed.chars().count() > MAX_LINK_URI_CHARS {
        return Err(validation(format!(
            "link is too long (max {MAX_LINK_URI_CHARS} characters)"
        )));
    }
    if trimmed
        .chars()
        .any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(validation("link must not contain spaces or control characters"));
    }
    let Some(colon) = trimmed.find(':') else {
        return Err(validation(
            "link must start with http://, https://, or mailto:",
        ));
    };
    let scheme = trimmed[..colon].to_ascii_lowercase();
    let rest = &trimmed[colon + 1..];
    match scheme.as_str() {
        "http" | "https" => {
            if !rest.starts_with("//") || rest.len() <= 2 {
                return Err(validation(
                    "link must start with http://, https://, or mailto:",
                ));
            }
        }
        "mailto" => {
            if rest.is_empty() {
                return Err(validation("mailto link needs an address"));
            }
        }
        _ => {
            return Err(validation(
                "link must start with http://, https://, or mailto:",
            ));
        }
    }
    Ok(trimmed.to_string())
}

/// OS command for opening a validated external link with the default handler.
/// Pure: the service spawns the returned program + args.
pub fn open_link_command(os: &str, uri: &str) -> AppResult<(String, Vec<String>)> {
    let link = validate_link_uri(uri)?;
    if link.is_empty() {
        return Err(validation("link is empty"));
    }
    Ok(research::open_command(os, &link))
}

/// Validate an optional (entity_type, entity_id) pair against an allowed list.
/// Empty strings count as absent; both or neither must be set.
pub fn validate_entity_ref(
    entity_type: Option<&str>,
    entity_id: Option<&str>,
    allowed: &[&str],
    context: &str,
) -> AppResult<(Option<String>, Option<String>)> {
    let et = entity_type.map(str::trim).filter(|s| !s.is_empty());
    let id = entity_id.map(str::trim).filter(|s| !s.is_empty());
    match (et, id) {
        (None, None) => Ok((None, None)),
        (Some(t), Some(id)) => {
            if !allowed.contains(&t) {
                return Err(validation(format!(
                    "{context} entity type is not supported: {t}"
                )));
            }
            let id = validate_id(&format!("{context} entity_id"), id)?;
            Ok((Some(t.to_string()), Some(id)))
        }
        _ => Err(validation(format!(
            "{context} entity_type and entity_id must be set together"
        ))),
    }
}

// ---------- Records ----------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Contact {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub organization: String,
    pub role: String,
    pub email: String,
    pub phone: String,
    pub notes: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

#[derive(Debug, Clone, Default)]
pub struct ContactDraft {
    pub name: String,
    pub organization: String,
    pub role: String,
    pub email: String,
    pub phone: String,
    pub notes: String,
}

impl Contact {
    pub fn from_draft(project_id: &str, draft: &ContactDraft) -> AppResult<Self> {
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            project_id: validate_id("project_id", project_id)?,
            name: validate_contact_name(&draft.name)?,
            organization: validate_contact_field("organization", &draft.organization)?,
            role: validate_contact_field("role", &draft.role)?,
            email: validate_contact_field("email", &draft.email)?,
            phone: validate_contact_field("phone", &draft.phone)?,
            notes: validate_contact_notes(&draft.notes)?,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }

    pub fn apply_draft(&mut self, draft: &ContactDraft) -> AppResult<()> {
        self.name = validate_contact_name(&draft.name)?;
        self.organization = validate_contact_field("organization", &draft.organization)?;
        self.role = validate_contact_field("role", &draft.role)?;
        self.email = validate_contact_field("email", &draft.email)?;
        self.phone = validate_contact_field("phone", &draft.phone)?;
        self.notes = validate_contact_notes(&draft.notes)?;
        self.updated_at = now_ms();
        self.revision += 1;
        Ok(())
    }

    pub fn validate(&self) -> AppResult<()> {
        validate_id("contact project_id", &self.project_id)?;
        validate_contact_name(&self.name)?;
        validate_contact_field("organization", &self.organization)?;
        validate_contact_field("role", &self.role)?;
        validate_contact_field("email", &self.email)?;
        validate_contact_field("phone", &self.phone)?;
        validate_contact_notes(&self.notes)?;
        Ok(())
    }
}

#[derive(Debug, Clone, Default)]
pub struct MeetingDraft {
    pub title: String,
    pub starts_at: i64,
    pub duration_minutes: i64,
    pub location: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Meeting {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub starts_at: i64,
    pub duration_minutes: i64,
    pub location: String,
    pub status: String,
    pub minutes_note_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl Meeting {
    pub fn from_draft(project_id: &str, draft: &MeetingDraft) -> AppResult<Self> {
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            project_id: validate_id("project_id", project_id)?,
            title: validate_meeting_title(&draft.title)?,
            starts_at: validate_timestamp("starts_at", draft.starts_at)?,
            duration_minutes: validate_meeting_duration(draft.duration_minutes)?,
            location: validate_meeting_location(&draft.location)?,
            status: normalize_meeting_status(&draft.status)?,
            minutes_note_id: None,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }

    pub fn apply_draft(&mut self, draft: &MeetingDraft) -> AppResult<()> {
        self.title = validate_meeting_title(&draft.title)?;
        self.starts_at = validate_timestamp("starts_at", draft.starts_at)?;
        self.duration_minutes = validate_meeting_duration(draft.duration_minutes)?;
        self.location = validate_meeting_location(&draft.location)?;
        self.status = normalize_meeting_status(&draft.status)?;
        self.updated_at = now_ms();
        self.revision += 1;
        Ok(())
    }

    pub fn validate(&self) -> AppResult<()> {
        validate_id("meeting project_id", &self.project_id)?;
        validate_meeting_title(&self.title)?;
        validate_timestamp("starts_at", self.starts_at)?;
        validate_meeting_duration(self.duration_minutes)?;
        validate_meeting_location(&self.location)?;
        validate_meeting_status(&self.status)?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeetingParticipant {
    pub id: String,
    pub meeting_id: String,
    pub contact_id: Option<String>,
    pub name: String,
    pub role: String,
    pub created_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl MeetingParticipant {
    pub fn new(
        meeting_id: &str,
        contact_id: Option<&str>,
        name: &str,
        role: &str,
    ) -> AppResult<Self> {
        let contact_id = contact_id.map(str::trim).filter(|s| !s.is_empty());
        Ok(Self {
            id: new_id(),
            meeting_id: validate_id("meeting_id", meeting_id)?,
            contact_id: match contact_id {
                Some(cid) => Some(validate_id("contact_id", cid)?),
                None => None,
            },
            name: validate_participant_name(name)?,
            role: normalize_participant_role(role)?,
            created_at: now_ms(),
            deleted_at: None,
            revision: 0,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeetingAgendaItem {
    pub id: String,
    pub meeting_id: String,
    pub text: String,
    pub entity_type: Option<String>,
    pub entity_id: Option<String>,
    pub position: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl MeetingAgendaItem {
    pub fn new(
        meeting_id: &str,
        text: &str,
        position: i64,
        entity_type: Option<&str>,
        entity_id: Option<&str>,
    ) -> AppResult<Self> {
        let (entity_type, entity_id) = validate_entity_ref(
            entity_type,
            entity_id,
            AGENDA_ENTITY_TYPES,
            "agenda item",
        )?;
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            meeting_id: validate_id("meeting_id", meeting_id)?,
            text: validate_agenda_text(text)?,
            entity_type,
            entity_id,
            position,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeetingAction {
    pub id: String,
    pub meeting_id: String,
    pub task_id: String,
    pub owner_contact_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl MeetingAction {
    pub fn new(
        meeting_id: &str,
        task_id: &str,
        owner_contact_id: Option<&str>,
    ) -> AppResult<Self> {
        let owner = owner_contact_id.map(str::trim).filter(|s| !s.is_empty());
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            meeting_id: validate_id("meeting_id", meeting_id)?,
            task_id: validate_id("task_id", task_id)?,
            owner_contact_id: match owner {
                Some(cid) => Some(validate_id("owner_contact_id", cid)?),
                None => None,
            },
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MeetingDetail {
    #[serde(flatten)]
    pub meeting: Meeting,
    pub participants: Vec<MeetingParticipant>,
    pub agenda_items: Vec<MeetingAgendaItem>,
    pub actions: Vec<MeetingAction>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommunicationLogEntry {
    pub id: String,
    pub project_id: String,
    pub contact_id: Option<String>,
    pub meeting_id: Option<String>,
    pub kind: String,
    pub occurred_at: i64,
    pub summary: String,
    pub link_uri: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

#[derive(Debug, Clone, Default)]
pub struct CommunicationLogDraft {
    pub contact_id: Option<String>,
    pub meeting_id: Option<String>,
    pub kind: String,
    pub occurred_at: i64,
    pub summary: String,
    pub link_uri: String,
}

impl CommunicationLogEntry {
    pub fn from_draft(project_id: &str, draft: &CommunicationLogDraft) -> AppResult<Self> {
        let contact = draft
            .contact_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let meeting = draft
            .meeting_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            project_id: validate_id("project_id", project_id)?,
            contact_id: match contact {
                Some(cid) => Some(validate_id("contact_id", cid)?),
                None => None,
            },
            meeting_id: match meeting {
                Some(mid) => Some(validate_id("meeting_id", mid)?),
                None => None,
            },
            kind: validate_communication_kind(&draft.kind)?,
            occurred_at: validate_timestamp("occurred_at", draft.occurred_at)?,
            summary: validate_log_summary(&draft.summary)?,
            link_uri: validate_link_uri(&draft.link_uri)?,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FollowUp {
    pub id: String,
    pub project_id: String,
    pub contact_id: Option<String>,
    pub meeting_id: Option<String>,
    pub title: String,
    pub due_at: Option<i64>,
    pub status: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

#[derive(Debug, Clone, Default)]
pub struct FollowUpDraft {
    pub contact_id: Option<String>,
    pub meeting_id: Option<String>,
    pub title: String,
    pub due_at: Option<i64>,
}

impl FollowUp {
    pub fn from_draft(project_id: &str, draft: &FollowUpDraft) -> AppResult<Self> {
        let contact = draft
            .contact_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let meeting = draft
            .meeting_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(due) = draft.due_at {
            validate_timestamp("due_at", due)?;
        }
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            project_id: validate_id("project_id", project_id)?,
            contact_id: match contact {
                Some(cid) => Some(validate_id("contact_id", cid)?),
                None => None,
            },
            meeting_id: match meeting {
                Some(mid) => Some(validate_id("meeting_id", mid)?),
                None => None,
            },
            title: validate_follow_up_title(&draft.title)?,
            due_at: draft.due_at,
            status: "open".to_string(),
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReviewPacket {
    pub id: String,
    pub project_id: String,
    pub meeting_id: Option<String>,
    pub title: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl ReviewPacket {
    pub fn new(project_id: &str, title: &str, meeting_id: Option<&str>) -> AppResult<Self> {
        let meeting = meeting_id.map(str::trim).filter(|s| !s.is_empty());
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            project_id: validate_id("project_id", project_id)?,
            meeting_id: match meeting {
                Some(mid) => Some(validate_id("meeting_id", mid)?),
                None => None,
            },
            title: validate_packet_title(title)?,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReviewPacketItem {
    pub id: String,
    pub packet_id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub label: String,
    pub position: i64,
    pub created_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl ReviewPacketItem {
    pub fn new(
        packet_id: &str,
        entity_type: &str,
        entity_id: &str,
        label: &str,
        position: i64,
    ) -> AppResult<Self> {
        let entity_type = entity_type.trim();
        if !PACKET_ITEM_TYPES.contains(&entity_type) {
            return Err(validation(format!(
                "packet item entity type is not supported: {entity_type}"
            )));
        }
        Ok(Self {
            id: new_id(),
            packet_id: validate_id("packet_id", packet_id)?,
            entity_type: entity_type.to_string(),
            entity_id: validate_id("entity_id", entity_id)?,
            label: validate_packet_label(label)?,
            position,
            created_at: now_ms(),
            deleted_at: None,
            revision: 0,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReviewPacketDetail {
    #[serde(flatten)]
    pub packet: ReviewPacket,
    pub items: Vec<ReviewPacketItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimeBlock {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub start_ts: i64,
    pub end_ts: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl TimeBlock {
    pub fn new(project_id: &str, title: &str, start_ts: i64, end_ts: i64) -> AppResult<Self> {
        let (start_ts, end_ts) = validate_time_block_window(start_ts, end_ts)?;
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            project_id: validate_id("project_id", project_id)?,
            title: validate_time_block_title(title)?,
            start_ts,
            end_ts,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }
}

// ---------- Agenda suggestions ----------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgendaSuggestion {
    pub entity_type: String,
    pub entity_id: String,
    pub label: String,
    pub reason: String,
}

fn push_suggestion(
    out: &mut Vec<AgendaSuggestion>,
    seen: &mut HashSet<(String, String)>,
    entity_type: &str,
    entity_id: &str,
    label: &str,
    reason: &str,
) {
    if out.len() >= MAX_AGENDA_SUGGESTIONS {
        return;
    }
    let key = (entity_type.to_string(), entity_id.to_string());
    if seen.insert(key) {
        out.push(AgendaSuggestion {
            entity_type: entity_type.to_string(),
            entity_id: entity_id.to_string(),
            label: label.to_string(),
            reason: reason.to_string(),
        });
    }
}

/// Deterministic agenda candidates, in order: overdue open tasks, then
/// high/urgent open tasks, then overdue open follow-ups, then other open
/// follow-ups, then undecided decisions. Capped at `MAX_AGENDA_SUGGESTIONS`.
pub fn suggest_agenda(
    tasks: &[Task],
    decisions: &[Decision],
    follow_ups: &[FollowUp],
    now_ms: i64,
) -> Vec<AgendaSuggestion> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let live_tasks: Vec<&Task> = tasks
        .iter()
        .filter(|t| t.deleted_at.is_none() && matches!(t.status, TaskStatus::Todo | TaskStatus::InProgress))
        .collect();

    for task in &live_tasks {
        if task.due_date.is_some_and(|d| d < now_ms) {
            push_suggestion(
                &mut out,
                &mut seen,
                "task",
                &task.id,
                &task.title,
                "Overdue task",
            );
        }
    }
    for task in &live_tasks {
        let overdue = task.due_date.is_some_and(|d| d < now_ms);
        if !overdue && matches!(task.priority, Priority::High | Priority::Urgent) {
            push_suggestion(
                &mut out,
                &mut seen,
                "task",
                &task.id,
                &task.title,
                "High-priority task",
            );
        }
    }
    let live_follow_ups: Vec<&FollowUp> = follow_ups
        .iter()
        .filter(|f| f.deleted_at.is_none() && f.status == "open")
        .collect();
    for follow in &live_follow_ups {
        if follow.due_at.is_some_and(|d| d < now_ms) {
            push_suggestion(
                &mut out,
                &mut seen,
                "follow_up",
                &follow.id,
                &follow.title,
                "Overdue follow-up",
            );
        }
    }
    for follow in &live_follow_ups {
        let overdue = follow.due_at.is_some_and(|d| d < now_ms);
        if !overdue {
            push_suggestion(
                &mut out,
                &mut seen,
                "follow_up",
                &follow.id,
                &follow.title,
                "Open follow-up",
            );
        }
    }
    for decision in decisions {
        if decision.deleted_at.is_none() && decision.decided_at.is_none() {
            push_suggestion(
                &mut out,
                &mut seen,
                "decision_log",
                &decision.id,
                &decision.title,
                "Undecided decision",
            );
        }
    }
    out
}

/// Derived Markdown outline for a review packet: title, UTC date, items with
/// `type:id` refs, and an empty Questions section. Never written by itself.
pub fn review_packet_outline(
    title: &str,
    created_at: i64,
    items: &[(String, String, String)],
) -> String {
    let days = created_at.div_euclid(MS_PER_DAY);
    let (year, month, day) = civil_from_days(days);
    let mut out = format!(
        "# {}\n\nDate: {year:04}-{month:02}-{day:02}\n\n## Items\n\n",
        title.trim()
    );
    if items.is_empty() {
        out.push_str("(no items)\n");
    } else {
        for (entity_type, entity_id, label) in items {
            let clean = label.replace(['\n', '\r'], " ");
            out.push_str(&format!(
                "- {} (`{}:{}`)\n",
                clean.trim(),
                entity_type,
                entity_id
            ));
        }
    }
    out.push_str("\n## Questions\n\n");
    out
}
