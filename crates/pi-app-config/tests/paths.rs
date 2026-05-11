use std::collections::BTreeMap;
use std::path::Path;

use pi_app_config::{AgentPaths, AppConfigError, PathEnv};

#[test]
fn agent_dir_defaults_to_home_pi_agent() {
    let env = PathEnv::from_map(BTreeMap::from([("HOME", "/tmp/home")]));

    let paths = AgentPaths::from_env(&env).unwrap();

    assert_eq!(paths.agent_dir(), Path::new("/tmp/home/.pi/agent"));
    assert_eq!(
        paths.auth_path(),
        Path::new("/tmp/home/.pi/agent/auth.json")
    );
    assert_eq!(
        paths.settings_path(),
        Path::new("/tmp/home/.pi/agent/settings.json")
    );
    assert_eq!(
        paths.sessions_dir(),
        Path::new("/tmp/home/.pi/agent/sessions")
    );
}

#[test]
fn env_overrides_agent_and_session_dirs() {
    let env = PathEnv::from_map(BTreeMap::from([
        ("HOME", "/tmp/home"),
        ("PI_CODING_AGENT_DIR", "/tmp/pi-agent"),
        ("PI_CODING_AGENT_SESSION_DIR", "/tmp/pi-sessions"),
    ]));

    let paths = AgentPaths::from_env(&env).unwrap();

    assert_eq!(paths.agent_dir(), Path::new("/tmp/pi-agent"));
    assert_eq!(paths.auth_path(), Path::new("/tmp/pi-agent/auth.json"));
    assert_eq!(paths.sessions_dir(), Path::new("/tmp/pi-sessions"));
}

#[test]
fn expands_tilde_in_agent_and_session_dirs() {
    let env = PathEnv::from_map(BTreeMap::from([
        ("HOME", "/tmp/home"),
        ("PI_CODING_AGENT_DIR", "~/.config/pi-agent"),
        ("PI_CODING_AGENT_SESSION_DIR", "~/pi-sessions"),
    ]));

    let paths = AgentPaths::from_env(&env).unwrap();

    assert_eq!(paths.agent_dir(), Path::new("/tmp/home/.config/pi-agent"));
    assert_eq!(paths.sessions_dir(), Path::new("/tmp/home/pi-sessions"));
}

#[test]
fn expands_tilde_with_extra_slash_without_escaping_home() {
    let env = PathEnv::from_map(BTreeMap::from([
        ("HOME", "/tmp/home"),
        ("PI_CODING_AGENT_DIR", "~//pi-agent"),
    ]));

    let paths = AgentPaths::from_env(&env).unwrap();

    assert_eq!(paths.agent_dir(), Path::new("/tmp/home/pi-agent"));
}

#[test]
fn missing_home_errors_clearly_when_no_agent_dir_override_exists() {
    let env: PathEnv = PathEnv::from_map(BTreeMap::<&str, &str>::new());

    let err = AgentPaths::from_env(&env).unwrap_err();

    assert!(matches!(err, AppConfigError::MissingHome));
    assert_eq!(
        err.to_string(),
        "HOME is required when PI_CODING_AGENT_DIR is not set"
    );
}
