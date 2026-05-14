use pi_tui::slash::{SlashCommand, SlashError, parse_prompt_input};

#[test]
fn non_slash_input_is_not_a_command() {
    assert_eq!(parse_prompt_input("hello /help"), Ok(None));
}

#[test]
fn parses_commands_without_arguments() {
    assert_eq!(parse_prompt_input("/tree"), Ok(Some(SlashCommand::Tree)));
    assert_eq!(parse_prompt_input("/fork"), Ok(Some(SlashCommand::Fork)));
    assert_eq!(parse_prompt_input("/new"), Ok(Some(SlashCommand::New)));
    assert_eq!(
        parse_prompt_input("/resume"),
        Ok(Some(SlashCommand::Resume))
    );
    assert_eq!(
        parse_prompt_input("/session"),
        Ok(Some(SlashCommand::Session))
    );
    assert_eq!(parse_prompt_input("/help"), Ok(Some(SlashCommand::Help)));
}

#[test]
fn trims_prompt_edges_for_command_parsing() {
    assert_eq!(
        parse_prompt_input("  /tree  "),
        Ok(Some(SlashCommand::Tree))
    );
}

#[test]
fn parses_compact_with_optional_instructions() {
    assert_eq!(
        parse_prompt_input("/compact"),
        Ok(Some(SlashCommand::Compact { instructions: None }))
    );
    assert_eq!(
        parse_prompt_input("/compact focus on parser behavior"),
        Ok(Some(SlashCommand::Compact {
            instructions: Some("focus on parser behavior".to_owned()),
        }))
    );
}

#[test]
fn preserves_argument_text_except_outer_whitespace() {
    assert_eq!(
        parse_prompt_input("  /compact   keep  interior\nspacing   "),
        Ok(Some(SlashCommand::Compact {
            instructions: Some("keep  interior\nspacing".to_owned()),
        }))
    );
    assert_eq!(
        parse_prompt_input("/name   parser  spike   "),
        Ok(Some(SlashCommand::Name {
            name: "parser  spike".to_owned(),
        }))
    );
}

#[test]
fn name_requires_an_argument() {
    assert_eq!(
        parse_prompt_input("/name   "),
        Err(SlashError::MissingArgument {
            command: "name".to_owned(),
        })
    );
}

#[test]
fn unknown_commands_are_errors() {
    assert_eq!(
        parse_prompt_input("/unknown value"),
        Err(SlashError::UnknownCommand {
            command: "unknown".to_owned(),
        })
    );
}
