#![forbid(unsafe_code)]

use std::collections::HashSet;

use crate::AppCoreError;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolPolicy {
    pub no_tools: bool,
    pub no_builtin_tools: bool,
    pub allowlist: Option<Vec<String>>,
}

impl ToolPolicy {
    /// Builds the enabled tool set for the current policy.
    ///
    /// # Errors
    ///
    /// Returns an error when mutually exclusive tool flags are combined or when
    /// the allowlist references a tool that is not provided by the built-ins.
    pub fn build_tools(&self) -> Result<Vec<Box<dyn pi_tools::Tool>>, AppCoreError> {
        let tools = pi_tools::builtin_tools();
        let allowlist = self.allowlist.as_ref();
        if let Some(allowlist) = allowlist {
            validate_allowlist(allowlist, &tools)?;
        }

        if self.no_tools {
            if self
                .allowlist
                .as_ref()
                .is_some_and(|names| !names.is_empty())
            {
                return Err(AppCoreError::ToolsAllowlistConflict);
            }
            return Ok(Vec::new());
        }

        if self.no_builtin_tools {
            return Ok(Vec::new());
        }

        let Some(allowlist) = allowlist else {
            return Ok(tools);
        };

        let allowed = allowlist.iter().map(String::as_str).collect::<HashSet<_>>();
        Ok(tools
            .into_iter()
            .filter(|tool| allowed.contains(tool.name()))
            .collect())
    }
}

fn validate_allowlist(
    allowlist: &[String],
    tools: &[Box<dyn pi_tools::Tool>],
) -> Result<(), AppCoreError> {
    let known_names = tools.iter().map(|tool| tool.name()).collect::<HashSet<_>>();
    for name in allowlist {
        if !known_names.contains(name.as_str()) {
            return Err(AppCoreError::UnknownToolName { name: name.clone() });
        }
    }
    Ok(())
}
