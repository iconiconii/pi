use pi_headless::{HeadlessError, ToolPolicy};

fn tool_names(policy: &ToolPolicy) -> Result<Vec<&'static str>, HeadlessError> {
    Ok(policy
        .build_tools()?
        .iter()
        .map(|tool| tool.name())
        .collect())
}

#[test]
fn default_policy_enables_all_builtin_tools() {
    let names = tool_names(&ToolPolicy::default()).expect("default policy should build tools");

    assert_eq!(
        vec!["read", "write", "edit", "ls", "find", "grep", "bash"],
        names
    );
}

#[test]
fn no_tools_returns_empty_tool_set() {
    let names = tool_names(&ToolPolicy {
        no_tools: true,
        no_builtin_tools: false,
        allowlist: None,
    })
    .expect("no-tools policy should build");

    assert!(names.is_empty());
}

#[test]
fn no_builtin_tools_returns_empty_tool_set_for_headless_phase() {
    let names = tool_names(&ToolPolicy {
        no_tools: false,
        no_builtin_tools: true,
        allowlist: None,
    })
    .expect("no-builtin-tools policy should build");

    assert!(names.is_empty());
}

#[test]
fn no_builtin_tools_still_validates_unknown_allowlist_names() {
    let result = ToolPolicy {
        no_tools: false,
        no_builtin_tools: true,
        allowlist: Some(vec!["typo".into()]),
    }
    .build_tools();
    let Err(error) = result else {
        panic!("unknown tool name should error before provider calls");
    };

    assert!(matches!(
        error,
        HeadlessError::UnknownToolName { name } if name == "typo"
    ));
}

#[test]
fn allowlist_returns_only_requested_builtin_tools_in_builtin_order() {
    let names = tool_names(&ToolPolicy {
        no_tools: false,
        no_builtin_tools: false,
        allowlist: Some(vec!["bash".into(), "read".into()]),
    })
    .expect("allowlisted policy should build");

    assert_eq!(vec!["read", "bash"], names);
}

#[test]
fn unknown_allowlist_name_returns_typed_error() {
    let result = ToolPolicy {
        no_tools: false,
        no_builtin_tools: false,
        allowlist: Some(vec!["read".into(), "unknown".into()]),
    }
    .build_tools();
    let Err(error) = result else {
        panic!("unknown tool name should error");
    };

    assert!(matches!(
        error,
        HeadlessError::UnknownToolName { name } if name == "unknown"
    ));
}

#[test]
fn no_tools_with_allowlist_returns_typed_error() {
    let result = ToolPolicy {
        no_tools: true,
        no_builtin_tools: false,
        allowlist: Some(vec!["read".into()]),
    }
    .build_tools();
    let Err(error) = result else {
        panic!("no-tools with allowlist should error");
    };

    assert!(matches!(error, HeadlessError::ToolsAllowlistConflict));
}
