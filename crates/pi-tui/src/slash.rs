#![forbid(unsafe_code)]

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlashCommand {
    Compact { instructions: Option<String> },
    Tree,
    Fork,
    New,
    Name { name: String },
    Resume,
    Session,
    Help,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SlashError {
    #[error("unknown slash command /{command}")]
    UnknownCommand { command: String },
    #[error("slash command /{command} requires an argument")]
    MissingArgument { command: String },
}

/// Parses a prompt input into an optional slash command.
///
/// # Errors
///
/// Returns [`SlashError`] when the input starts with an unknown slash command or a command is
/// missing a required argument.
pub fn parse_prompt_input(input: &str) -> Result<Option<SlashCommand>, SlashError> {
    let input = input.trim();
    let Some(command_text) = input.strip_prefix('/') else {
        return Ok(None);
    };

    let (command, argument) = split_command(command_text);

    match command {
        "compact" => Ok(Some(SlashCommand::Compact {
            instructions: non_empty_argument(argument),
        })),
        "tree" => Ok(Some(SlashCommand::Tree)),
        "fork" => Ok(Some(SlashCommand::Fork)),
        "new" => Ok(Some(SlashCommand::New)),
        "name" => {
            let Some(name) = non_empty_argument(argument) else {
                return Err(SlashError::MissingArgument {
                    command: command.to_owned(),
                });
            };
            Ok(Some(SlashCommand::Name { name }))
        }
        "resume" => Ok(Some(SlashCommand::Resume)),
        "session" => Ok(Some(SlashCommand::Session)),
        "help" => Ok(Some(SlashCommand::Help)),
        _ => Err(SlashError::UnknownCommand {
            command: command.to_owned(),
        }),
    }
}

fn split_command(input: &str) -> (&str, &str) {
    let Some(index) = input.find(char::is_whitespace) else {
        return (input, "");
    };

    (&input[..index], input[index..].trim())
}

fn non_empty_argument(argument: &str) -> Option<String> {
    if argument.is_empty() {
        None
    } else {
        Some(argument.to_owned())
    }
}
