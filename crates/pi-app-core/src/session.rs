#![forbid(unsafe_code)]

use std::{
    cmp::Reverse,
    fs, io,
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use pi_session::{SessionHeader, SessionStore};
use uuid::Uuid;

use crate::AppCoreError;

#[derive(Debug, Clone, Eq, PartialEq)]
pub enum SessionSelection {
    New,
    NoSession,
    ContinueLatest,
    Open(String),
    Fork(String),
}

#[derive(Debug)]
pub struct CoreSession {
    pub store: SessionStore,
    pub path: Option<PathBuf>,
    pub is_ephemeral: bool,
    temp_session: Option<TempSession>,
}

#[derive(Debug)]
pub struct CoreSessionGuard {
    _temp_session: Option<TempSession>,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CoreSessionSummary {
    pub id: String,
    pub path: PathBuf,
    pub cwd: String,
    pub created_at: String,
    pub message_count: usize,
    pub name: Option<String>,
}

impl CoreSession {
    #[must_use]
    pub fn into_parts(self) -> (SessionStore, Option<PathBuf>, bool, CoreSessionGuard) {
        (
            self.store,
            self.path,
            self.is_ephemeral,
            CoreSessionGuard {
                _temp_session: self.temp_session,
            },
        )
    }
}

/// Lists valid saved sessions in newest-first order.
///
/// # Errors
///
/// Returns an error when the session directory cannot be read.
pub fn list_core_sessions(
    session_dir: impl AsRef<Path>,
) -> Result<Vec<CoreSessionSummary>, AppCoreError> {
    Ok(pi_session::list_sessions(session_dir)?
        .into_iter()
        .map(|session| CoreSessionSummary {
            id: session.id,
            path: session.path,
            cwd: session.cwd,
            created_at: session.created_at,
            message_count: session.message_count,
            name: session.name,
        })
        .collect())
}

/// Selects, creates, or forks the session store for a run.
///
/// # Errors
///
/// Returns an error if the session directory cannot be read or created, the selected
/// session cannot be resolved or opened, or the new/forked session cannot be created.
pub fn select_session(
    selection: SessionSelection,
    session_dir: impl AsRef<Path>,
    cwd: impl AsRef<Path>,
) -> Result<CoreSession, AppCoreError> {
    let session_dir = session_dir.as_ref();
    let cwd = cwd.as_ref();

    match selection {
        SessionSelection::New => create_session(session_dir, cwd),
        SessionSelection::NoSession => create_ephemeral_session(cwd),
        SessionSelection::ContinueLatest => continue_latest(session_dir),
        SessionSelection::Open(selector) => open_selected(session_dir, &selector),
        SessionSelection::Fork(selector) => fork_selected(session_dir, cwd, &selector),
    }
}

fn create_session(session_dir: &Path, cwd: &Path) -> Result<CoreSession, AppCoreError> {
    fs::create_dir_all(session_dir)?;
    let id = Uuid::new_v4().to_string();
    let path = session_dir.join(format!("{id}.jsonl"));
    let store = SessionStore::create(path.clone(), session_header(id, cwd, None))?;

    Ok(CoreSession {
        store,
        path: Some(path),
        is_ephemeral: false,
        temp_session: None,
    })
}

fn create_ephemeral_session(cwd: &Path) -> Result<CoreSession, AppCoreError> {
    let temp_session = TempSession::create()?;
    let id = Uuid::new_v4().to_string();
    let store = SessionStore::create(
        temp_session.path.join("session.jsonl"),
        session_header(id, cwd, None),
    )?;

    Ok(CoreSession {
        store,
        path: None,
        is_ephemeral: true,
        temp_session: Some(temp_session),
    })
}

fn continue_latest(session_dir: &Path) -> Result<CoreSession, AppCoreError> {
    let mut candidates = Vec::new();

    for entry in fs::read_dir(session_dir)? {
        let entry = entry?;
        let path = entry.path();

        if !is_jsonl_path(&path) || SessionStore::open(&path).is_err() {
            continue;
        }

        let modified = entry.metadata()?.modified()?;
        candidates.push(SessionCandidate { modified, path });
    }

    candidates
        .sort_by_key(|candidate| (Reverse(candidate.modified), Reverse(candidate.path.clone())));

    let Some(candidate) = candidates.into_iter().next() else {
        return Err(AppCoreError::NoSessions {
            session_dir: session_dir.to_path_buf(),
        });
    };

    open_path(candidate.path)
}

fn open_selected(session_dir: &Path, selector: &str) -> Result<CoreSession, AppCoreError> {
    let path = resolve_session_path(session_dir, selector)?;

    open_path(path)
}

fn fork_selected(
    session_dir: &Path,
    cwd: &Path,
    selector: &str,
) -> Result<CoreSession, AppCoreError> {
    fs::create_dir_all(session_dir)?;
    let source_path = resolve_session_path(session_dir, selector)?;
    let source = SessionStore::open(&source_path)?;
    let id = Uuid::new_v4().to_string();
    let fork_path = session_dir.join(format!("{id}.jsonl"));
    let parent_session = Some(source_path.to_string_lossy().into_owned());
    let store = source.fork_to(fork_path.clone(), session_header(id, cwd, parent_session))?;

    Ok(CoreSession {
        store,
        path: Some(fork_path),
        is_ephemeral: false,
        temp_session: None,
    })
}

fn open_path(path: PathBuf) -> Result<CoreSession, AppCoreError> {
    let store = SessionStore::open(&path)?;

    Ok(CoreSession {
        store,
        path: Some(path),
        is_ephemeral: false,
        temp_session: None,
    })
}

fn resolve_session_path(session_dir: &Path, selector: &str) -> Result<PathBuf, AppCoreError> {
    let path = PathBuf::from(selector);

    if path.is_absolute() {
        return Ok(path);
    }

    if has_directory_components(&path) {
        return Err(AppCoreError::InvalidSessionSelector {
            selector: selector.to_owned(),
        });
    }

    if is_jsonl_path(&path) {
        return Ok(session_dir.join(path));
    }

    if path.extension().is_some() {
        return Err(AppCoreError::InvalidSessionSelector {
            selector: selector.to_owned(),
        });
    }

    let mut matches = Vec::new();
    for entry in fs::read_dir(session_dir)? {
        let entry = entry?;
        let path = entry.path();

        if !is_jsonl_path(&path) {
            continue;
        }

        let Some(stem) = path.file_stem().and_then(|value| value.to_str()) else {
            continue;
        };

        if stem.starts_with(selector) && SessionStore::open(&path).is_ok() {
            matches.push(path);
        }
    }

    match matches.as_slice() {
        [path] => Ok(path.clone()),
        [] => Err(AppCoreError::SessionIdNotFound {
            partial_id: selector.to_owned(),
            session_dir: session_dir.to_path_buf(),
        }),
        _ => Err(AppCoreError::AmbiguousSessionId {
            partial_id: selector.to_owned(),
        }),
    }
}

fn is_jsonl_path(path: &Path) -> bool {
    path.extension().and_then(|value| value.to_str()) == Some("jsonl")
}

fn has_directory_components(path: &Path) -> bool {
    path.components()
        .any(|component| !matches!(component, Component::Normal(_)))
        || path.components().count() != 1
}

fn session_header(id: String, cwd: &Path, parent_session: Option<String>) -> SessionHeader {
    SessionHeader {
        version: Some(2),
        id,
        timestamp: timestamp(),
        cwd: cwd.to_string_lossy().into_owned(),
        parent_session,
    }
}

fn timestamp() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    let days = seconds / 86_400;
    let seconds_of_day = seconds % 86_400;
    let (year, month, day) = civil_from_days(i64::try_from(days).unwrap_or(i64::MAX));
    let hour = seconds_of_day / 3_600;
    let minute = (seconds_of_day % 3_600) / 60;
    let second = seconds_of_day % 60;

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.000Z")
}

fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let days = days_since_epoch + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    let year = year + i64::from(month <= 2);

    (
        year,
        u32::try_from(month).unwrap_or(1),
        u32::try_from(day).unwrap_or(1),
    )
}

#[derive(Debug)]
struct SessionCandidate {
    modified: SystemTime,
    path: PathBuf,
}

#[derive(Debug)]
struct TempSession {
    path: PathBuf,
}

impl TempSession {
    fn create() -> Result<Self, io::Error> {
        let path = std::env::temp_dir().join(format!("pi-session-{}", Uuid::new_v4()));
        fs::create_dir_all(&path)?;

        Ok(Self { path })
    }
}

impl Drop for TempSession {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}
