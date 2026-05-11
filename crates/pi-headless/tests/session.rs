use std::{
    fs::{self, File, FileTimes},
    thread,
    time::{Duration, SystemTime},
};

use pi_headless::{HeadlessError, SessionSelection, select_session};
use pi_session::{SessionHeader, SessionStore};
use uuid::Uuid;

#[test]
fn new_session_creates_uuid_jsonl_in_session_dir() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let session_dir = temp_dir.path().join("sessions");
    let cwd = temp_dir.path().join("workspace");
    fs::create_dir_all(&cwd).expect("create cwd");

    let selected =
        select_session(SessionSelection::New, &session_dir, &cwd).expect("select session");

    let path = selected.path.expect("new session has stable path");
    assert!(!selected.is_ephemeral);
    assert_eq!(path.parent(), Some(session_dir.as_path()));
    assert_eq!(
        path.extension().and_then(|value| value.to_str()),
        Some("jsonl")
    );
    Uuid::parse_str(
        path.file_stem()
            .and_then(|value| value.to_str())
            .expect("file stem"),
    )
    .expect("session file stem is uuid");
    assert_eq!(selected.store.path(), path.as_path());
    assert_eq!(selected.store.header().cwd, cwd.to_string_lossy());
    assert_rfc3339_utc_second_timestamp(&selected.store.header().timestamp);
}

#[test]
fn continue_latest_opens_most_recently_modified_valid_session() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let session_dir = temp_dir.path().join("sessions");
    fs::create_dir_all(&session_dir).expect("create session dir");
    let older = session_dir.join("11111111-1111-4111-8111-111111111111.jsonl");
    let newer = session_dir.join("22222222-2222-4222-8222-222222222222.jsonl");
    create_session(&older, "older");
    thread::sleep(Duration::from_millis(20));
    create_session(&newer, "newer");
    fs::write(session_dir.join("invalid.jsonl"), "not json\n").expect("write invalid session");

    let selected = select_session(
        SessionSelection::ContinueLatest,
        &session_dir,
        temp_dir.path(),
    )
    .expect("select latest session");

    assert_eq!(selected.path.as_deref(), Some(newer.as_path()));
    assert_eq!(selected.store.header().id, "newer");
}

#[test]
fn continue_latest_ties_by_path_descending_for_equal_mtimes() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let session_dir = temp_dir.path().join("sessions");
    fs::create_dir_all(&session_dir).expect("create session dir");
    let first = session_dir.join("11111111-1111-4111-8111-111111111111.jsonl");
    let second = session_dir.join("22222222-2222-4222-8222-222222222222.jsonl");
    create_session(&first, "first");
    create_session(&second, "second");
    let modified = SystemTime::UNIX_EPOCH + Duration::from_secs(123);
    set_modified(&first, modified);
    set_modified(&second, modified);

    let selected = select_session(
        SessionSelection::ContinueLatest,
        &session_dir,
        temp_dir.path(),
    )
    .expect("select latest session");

    assert_eq!(selected.path.as_deref(), Some(second.as_path()));
    assert_eq!(selected.store.header().id, "second");
}

#[test]
fn partial_id_resolves_unique_session() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let session_dir = temp_dir.path().join("sessions");
    fs::create_dir_all(&session_dir).expect("create session dir");
    let path = session_dir.join("12345678-1234-4234-8234-123456789abc.jsonl");
    create_session(&path, "matching");
    create_session(
        &session_dir.join("abcdefab-abcd-4abc-8abc-abcdefabcdef.jsonl"),
        "other",
    );

    let selected = select_session(
        SessionSelection::Open("12345678".into()),
        &session_dir,
        temp_dir.path(),
    )
    .expect("select session by partial id");

    assert_eq!(selected.path.as_deref(), Some(path.as_path()));
    assert_eq!(selected.store.header().id, "matching");
}

#[test]
fn bare_jsonl_filename_resolves_inside_session_dir() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let session_dir = temp_dir.path().join("sessions");
    fs::create_dir_all(&session_dir).expect("create session dir");
    let path = session_dir.join("named.jsonl");
    create_session(&path, "named");

    let selected = select_session(
        SessionSelection::Open("named.jsonl".into()),
        &session_dir,
        temp_dir.path(),
    )
    .expect("select session by bare filename");

    assert_eq!(selected.path.as_deref(), Some(path.as_path()));
    assert_eq!(selected.store.header().id, "named");
}

#[test]
fn explicit_path_opens_that_session_file() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let session_dir = temp_dir.path().join("sessions");
    let other_dir = temp_dir.path().join("other-sessions");
    fs::create_dir_all(&session_dir).expect("create session dir");
    fs::create_dir_all(&other_dir).expect("create other session dir");
    let path = other_dir.join("explicit.jsonl");
    create_session(&path, "explicit");

    let selected = select_session(
        SessionSelection::Open(path.to_string_lossy().into_owned()),
        &session_dir,
        temp_dir.path(),
    )
    .expect("select session by explicit path");

    assert_eq!(selected.path.as_deref(), Some(path.as_path()));
    assert_eq!(selected.store.header().id, "explicit");
}

#[test]
fn relative_selector_with_directory_components_is_rejected() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let session_dir = temp_dir.path().join("sessions");
    fs::create_dir_all(&session_dir).expect("create session dir");

    let error = select_session(
        SessionSelection::Open("../outside.jsonl".into()),
        &session_dir,
        temp_dir.path(),
    )
    .expect_err("relative traversal selector should fail");

    assert!(matches!(
        error,
        HeadlessError::InvalidSessionSelector { selector } if selector == "../outside.jsonl"
    ));
}

#[test]
fn ambiguous_partial_id_returns_typed_error() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let session_dir = temp_dir.path().join("sessions");
    fs::create_dir_all(&session_dir).expect("create session dir");
    create_session(
        &session_dir.join("aaaaaaaa-1111-4111-8111-111111111111.jsonl"),
        "first",
    );
    create_session(
        &session_dir.join("aaaaaaaa-2222-4222-8222-222222222222.jsonl"),
        "second",
    );

    let error = select_session(
        SessionSelection::Open("aaaaaaaa".into()),
        &session_dir,
        temp_dir.path(),
    )
    .expect_err("ambiguous partial id should fail");

    assert!(matches!(
        error,
        HeadlessError::AmbiguousSessionId { partial_id } if partial_id == "aaaaaaaa"
    ));
}

#[test]
fn fork_creates_new_session_with_parent_path() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let session_dir = temp_dir.path().join("sessions");
    fs::create_dir_all(&session_dir).expect("create session dir");
    let source = session_dir.join("bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb.jsonl");
    create_session(&source, "source");

    let selected = select_session(
        SessionSelection::Fork("bbbbbbbb".into()),
        &session_dir,
        temp_dir.path(),
    )
    .expect("fork session");

    let fork_path = selected.path.expect("fork has stable path");
    assert_ne!(fork_path, source);
    assert_eq!(fork_path.parent(), Some(session_dir.as_path()));
    assert_eq!(
        selected.store.header().parent_session.as_deref(),
        Some(source.to_string_lossy().as_ref())
    );
}

#[test]
fn no_session_creates_ephemeral_temp_backed_store() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");

    let selected = select_session(
        SessionSelection::NoSession,
        temp_dir.path(),
        temp_dir.path(),
    )
    .expect("select ephemeral session");

    assert!(selected.is_ephemeral);
    assert_eq!(selected.path, None);
    assert!(selected.store.path().exists());
}

fn create_session(path: &std::path::Path, id: &str) {
    SessionStore::create(path, session_header(id)).expect("create session");
}

fn set_modified(path: &std::path::Path, modified: SystemTime) {
    let file = File::options()
        .write(true)
        .open(path)
        .expect("open session for timestamp update");
    file.set_times(FileTimes::new().set_modified(modified))
        .expect("set modified time");
}

fn assert_rfc3339_utc_second_timestamp(timestamp: &str) {
    assert_eq!(timestamp.len(), "2026-05-10T00:00:00.000Z".len());
    assert_eq!(&timestamp[4..5], "-");
    assert_eq!(&timestamp[7..8], "-");
    assert_eq!(&timestamp[10..11], "T");
    assert_eq!(&timestamp[13..14], ":");
    assert_eq!(&timestamp[16..17], ":");
    assert_eq!(&timestamp[19..], ".000Z");
    assert!(timestamp[..4].chars().all(|value| value.is_ascii_digit()));
    assert!(timestamp[5..7].chars().all(|value| value.is_ascii_digit()));
    assert!(timestamp[8..10].chars().all(|value| value.is_ascii_digit()));
    assert!(
        timestamp[11..13]
            .chars()
            .all(|value| value.is_ascii_digit())
    );
    assert!(
        timestamp[14..16]
            .chars()
            .all(|value| value.is_ascii_digit())
    );
    assert!(
        timestamp[17..19]
            .chars()
            .all(|value| value.is_ascii_digit())
    );
}

fn session_header(id: &str) -> SessionHeader {
    SessionHeader {
        version: Some(2),
        id: id.into(),
        timestamp: "2026-05-10T00:00:00.000Z".into(),
        cwd: "/tmp/pi-project".into(),
        parent_session: None,
    }
}
