use std::io;

use pi_rpc::{
    RpcActiveAbort, RpcCommand, RpcError, RpcHandler, RpcOutput, RpcResponse, RpcResponseResult,
    RpcRuntime,
};
use serde_json::Value;
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt},
    sync::mpsc,
};

use crate::HeadlessError;

const PROTOCOL: &str = "pi-rpc-v0";

/// Runs the headless RPC loop.
///
/// Prompt commands stream events while the loop continues to read input. During
/// an active prompt, abort is handled immediately and other commands receive a
/// structured busy response.
///
/// # Errors
///
/// Returns an error when reading input or writing protocol output fails.
pub async fn run_rpc_loop<R, I, O>(
    runtime: R,
    mut input: I,
    mut output: O,
) -> Result<(), HeadlessError>
where
    R: RpcRuntime,
    I: AsyncBufRead + Unpin,
    O: AsyncWrite + Unpin,
{
    let mut handler = RpcHandler::new(runtime);

    write_output(
        &mut output,
        &RpcOutput::Ready {
            protocol: PROTOCOL.into(),
        },
    )
    .await?;

    let mut line = String::new();
    loop {
        line.clear();
        if input.read_line(&mut line).await? == 0 {
            break;
        }

        let command = parse_command(&line);
        let command = match command {
            Ok(command) => command,
            Err(response) => {
                write_output(&mut output, &RpcOutput::Response(response)).await?;
                continue;
            }
        };
        if matches!(command, RpcCommand::Prompt { .. }) {
            let shutdown =
                handle_active_prompt(&mut handler, command, &mut input, &mut output, &mut line)
                    .await?;

            if shutdown {
                break;
            }
            continue;
        }

        let is_shutdown = matches!(command, RpcCommand::Shutdown { .. });
        handle_command(&mut handler, command, &mut output).await?;

        if is_shutdown {
            break;
        }
    }

    Ok(())
}

async fn handle_active_prompt<R, I, O>(
    handler: &mut RpcHandler<R>,
    command: RpcCommand,
    input: &mut I,
    output: &mut O,
    line: &mut String,
) -> Result<bool, HeadlessError>
where
    R: RpcRuntime,
    I: AsyncBufRead + Unpin,
    O: AsyncWrite + Unpin,
{
    let active_abort = handler.runtime().active_abort();
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let handle = handler.handle(command, move |rpc_output| {
        sender
            .send(rpc_output)
            .map_err(|_| RpcError::coded("RPC output sink closed", "output_sink_closed"))
    });
    tokio::pin!(handle);

    let mut input_closed = false;
    let mut shutdown = false;

    loop {
        line.clear();
        tokio::select! {
            biased;

            result = &mut handle => {
                while let Ok(rpc_output) = receiver.try_recv() {
                    write_output(output, &rpc_output).await?;
                }

                result.map_err(|error| HeadlessError::Io(io::Error::other(error.to_string())))?;
                return Ok(shutdown);
            }
            Some(rpc_output) = receiver.recv() => write_output(output, &rpc_output).await?,
            read = input.read_line(line), if !input_closed => {
                if read? == 0 {
                    input_closed = true;
                    continue;
                }

                let response = match parse_command(line) {
                    Ok(command) => {
                        active_prompt_response(&command, active_abort.as_ref(), &mut shutdown)
                    }
                    Err(response) => response,
                };
                write_output(output, &RpcOutput::Response(response)).await?;
            }
        }
    }
}

fn active_prompt_response(
    command: &RpcCommand,
    active_abort: Option<&RpcActiveAbort>,
    shutdown: &mut bool,
) -> RpcResponse {
    let id = command.id().cloned();

    match command {
        RpcCommand::Abort { .. } => {
            if let Some(active_abort) = active_abort {
                active_abort.abort();
            }
            RpcResponse::success(id, RpcResponseResult::Abort {})
        }
        RpcCommand::Shutdown { .. } => {
            if let Some(active_abort) = active_abort {
                active_abort.abort();
            }
            *shutdown = true;
            RpcResponse::success(id, RpcResponseResult::Shutdown {})
        }
        RpcCommand::Prompt { .. }
        | RpcCommand::GetState { .. }
        | RpcCommand::GetTree { .. }
        | RpcCommand::SwitchLeaf { .. }
        | RpcCommand::Compact { .. } => {
            RpcResponse::error(id, RpcError::coded("prompt already in progress", "busy"))
        }
    }
}

async fn handle_command<R, O>(
    handler: &mut RpcHandler<R>,
    command: RpcCommand,
    output: &mut O,
) -> Result<(), HeadlessError>
where
    R: RpcRuntime,
    O: AsyncWrite + Unpin,
{
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let handle = handler.handle(command, move |rpc_output| {
        sender
            .send(rpc_output)
            .map_err(|_| RpcError::coded("RPC output sink closed", "output_sink_closed"))
    });
    tokio::pin!(handle);

    let result = loop {
        tokio::select! {
            result = &mut handle => break result,
            Some(rpc_output) = receiver.recv() => write_output(output, &rpc_output).await?,
        }
    };

    while let Ok(rpc_output) = receiver.try_recv() {
        write_output(output, &rpc_output).await?;
    }

    result.map_err(|error| HeadlessError::Io(io::Error::other(error.to_string())))
}

fn parse_command(line: &str) -> Result<RpcCommand, RpcResponse> {
    let Ok(value) = serde_json::from_str::<Value>(line) else {
        return Err(RpcResponse::error(
            None,
            RpcError::coded("malformed JSON command", "malformed_json"),
        ));
    };
    let id = extract_id(&value);

    let Some(command_type) = value.get("type").and_then(Value::as_str) else {
        return Err(RpcResponse::error(
            id,
            RpcError::coded("invalid command", "invalid_command"),
        ));
    };

    if !matches!(
        command_type,
        "prompt" | "get_state" | "get_tree" | "switch_leaf" | "compact" | "abort" | "shutdown"
    ) {
        return Err(RpcResponse::error(
            id,
            RpcError::coded("unknown command", "unknown_command"),
        ));
    }

    serde_json::from_value(value)
        .map_err(|_| RpcResponse::error(id, RpcError::coded("invalid command", "invalid_command")))
}

fn extract_id(value: &Value) -> Option<String> {
    value
        .get("id")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
}

async fn write_output<O>(output: &mut O, rpc_output: &RpcOutput) -> Result<(), HeadlessError>
where
    O: AsyncWrite + Unpin,
{
    let bytes = serde_json::to_vec(rpc_output)?;
    output.write_all(&bytes).await?;
    output.write_all(b"\n").await?;
    output.flush().await?;
    Ok(())
}
