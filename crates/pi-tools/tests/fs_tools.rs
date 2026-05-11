use std::path::Path;

use pi_tools::{
    EditTool, FindTool, GrepTool, LsTool, ReadTool, Tool, ToolContext, ToolError, WriteTool,
};
use serde_json::json;
use tempfile::TempDir;

fn temp_workspace() -> TempDir {
    tempfile::tempdir().expect("temp workspace should be created")
}

fn context(cwd: &Path) -> ToolContext {
    ToolContext::new(cwd)
}

fn assert_path_escape(error: ToolError) {
    match error {
        ToolError::PathEscapesCwd(_) => {}
        other => panic!("expected path escape error, got {other:?}"),
    }
}

#[tokio::test]
async fn read_write_edit_ls_find_and_grep_operate_under_cwd() {
    let workspace = temp_workspace();
    let cwd = workspace.path();
    let context = context(cwd);

    let write = WriteTool;
    let result = write
        .execute(
            &context,
            json!({
                "path": "notes/today.txt",
                "content": "alpha\nbeta\nneedle\n"
            }),
        )
        .await
        .expect("write should succeed");
    assert_eq!("write", result.name);
    assert!(result.success);

    let read = ReadTool;
    let result = read
        .execute(&context, json!({ "path": "notes/today.txt" }))
        .await
        .expect("read should succeed");
    assert_eq!("alpha\nbeta\nneedle\n", result.content);

    let edit = EditTool;
    edit.execute(
        &context,
        json!({
            "path": "notes/today.txt",
            "find": "beta",
            "replace": "bravo"
        }),
    )
    .await
    .expect("edit should succeed");

    let result = read
        .execute(&context, json!({ "path": "notes/today.txt" }))
        .await
        .expect("read after edit should succeed");
    assert_eq!("alpha\nbravo\nneedle\n", result.content);

    std::fs::write(cwd.join("notes/extra.md"), "# title\nneedle here\n")
        .expect("extra file should be written");
    std::fs::write(cwd.join("root.rs"), "fn main() {}\n").expect("root file should be written");

    let ls = LsTool;
    let result = ls
        .execute(&context, json!({ "path": "." }))
        .await
        .expect("ls should succeed");
    assert_eq!("notes/\nroot.rs", result.content);

    let find = FindTool;
    let result = find
        .execute(&context, json!({ "pattern": "*.txt" }))
        .await
        .expect("find wildcard should succeed");
    assert_eq!("notes/today.txt", result.content);

    let result = find
        .execute(&context, json!({ "pattern": "root.rs" }))
        .await
        .expect("find exact filename should succeed");
    assert_eq!("root.rs", result.content);

    let grep = GrepTool;
    let result = grep
        .execute(&context, json!({ "path": "notes", "pattern": "needle" }))
        .await
        .expect("grep should succeed");
    assert_eq!(
        "notes/extra.md:2:needle here\nnotes/today.txt:3:needle",
        result.content
    );
}

#[tokio::test]
async fn write_rejects_new_file_under_symlink_that_escapes_cwd() {
    let parent = temp_workspace();
    let parent = parent.path();
    let cwd = parent.join("cwd");
    let outside = parent.join("outside");
    std::fs::create_dir_all(&cwd).expect("cwd should be created");
    std::fs::create_dir_all(&outside).expect("outside dir should be created");

    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, cwd.join("link_to_outside"))
        .expect("escape symlink should be created");

    #[cfg(windows)]
    std::os::windows::fs::symlink_dir(&outside, cwd.join("link_to_outside"))
        .expect("escape symlink should be created");

    WriteTool
        .execute(
            &context(cwd.as_path()),
            json!({
                "path": "link_to_outside/new/file.txt",
                "content": "escape"
            }),
        )
        .await
        .expect_err("write through escaped symlink ancestor should be rejected");

    assert!(
        !outside.join("new/file.txt").exists(),
        "escaped write should not create files outside cwd"
    );
}

#[tokio::test]
async fn tool_results_use_context_call_id_when_present() {
    let workspace = temp_workspace();
    let cwd = workspace.path();
    let context = ToolContext::with_call_id(cwd, "call-write-1");

    let result = WriteTool
        .execute(
            &context,
            json!({
                "path": "file.txt",
                "content": "content"
            }),
        )
        .await
        .expect("write should succeed");

    assert_eq!("call-write-1", result.call_id);
}

#[tokio::test]
async fn grep_preserves_numeric_line_order_within_file() {
    let workspace = temp_workspace();
    let cwd = workspace.path();
    let mut lines = ["other"; 10];
    lines[1] = "needle two";
    lines[9] = "needle ten";
    std::fs::write(cwd.join("file.txt"), format!("{}\n", lines.join("\n")))
        .expect("file should be written");

    let result = GrepTool
        .execute(&context(cwd), json!({ "pattern": "needle" }))
        .await
        .expect("grep should succeed");

    assert_eq!(
        "file.txt:2:needle two\nfile.txt:10:needle ten",
        result.content
    );
}

#[tokio::test]
async fn edit_errors_when_find_text_is_absent() {
    let workspace = temp_workspace();
    let cwd = workspace.path();
    std::fs::write(cwd.join("file.txt"), "unchanged\n").expect("file should be written");

    let error = EditTool
        .execute(
            &context(cwd),
            json!({
                "path": "file.txt",
                "find": "missing",
                "replace": "replacement"
            }),
        )
        .await
        .expect_err("missing find text should error");

    assert!(error.to_string().contains("find text was not present"));
}

#[tokio::test]
async fn tools_reject_paths_that_escape_cwd() {
    let parent = temp_workspace();
    let parent = parent.path();
    let cwd = parent.join("cwd");
    std::fs::create_dir_all(&cwd).expect("cwd should be created");
    std::fs::write(parent.join("outside.txt"), "outside").expect("outside file should be written");

    let context = context(cwd.as_path());

    assert_path_escape(
        ReadTool
            .execute(&context, json!({ "path": "../outside.txt" }))
            .await
            .expect_err("existing escaped read should be rejected"),
    );

    assert_path_escape(
        EditTool
            .execute(
                &context,
                json!({
                    "path": "../outside.txt",
                    "find": "outside",
                    "replace": "changed"
                }),
            )
            .await
            .expect_err("existing escaped edit should be rejected"),
    );

    assert_path_escape(
        LsTool
            .execute(&context, json!({ "path": ".." }))
            .await
            .expect_err("escaped ls should be rejected"),
    );

    assert_path_escape(
        FindTool
            .execute(
                &context,
                json!({
                    "path": "..",
                    "pattern": "*.txt"
                }),
            )
            .await
            .expect_err("escaped find should be rejected"),
    );

    assert_path_escape(
        GrepTool
            .execute(
                &context,
                json!({
                    "path": "..",
                    "pattern": "outside"
                }),
            )
            .await
            .expect_err("escaped grep should be rejected"),
    );

    assert_path_escape(
        WriteTool
            .execute(
                &context,
                json!({
                    "path": "../new-outside.txt",
                    "content": "escape"
                }),
            )
            .await
            .expect_err("new escaped write should be rejected"),
    );
}

#[tokio::test]
async fn tools_reject_symlink_paths_that_canonicalize_outside_cwd() {
    let parent = temp_workspace();
    let parent = parent.path();
    let cwd = parent.join("cwd");
    let outside = parent.join("outside");
    std::fs::create_dir_all(&cwd).expect("cwd should be created");
    std::fs::create_dir_all(&outside).expect("outside dir should be created");
    std::fs::write(outside.join("outside.txt"), "outside needle\n")
        .expect("outside file should be written");

    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, cwd.join("link_to_outside"))
        .expect("escape symlink should be created");

    #[cfg(windows)]
    std::os::windows::fs::symlink_dir(&outside, cwd.join("link_to_outside"))
        .expect("escape symlink should be created");

    let context = context(cwd.as_path());

    assert_path_escape(
        ReadTool
            .execute(&context, json!({ "path": "link_to_outside/outside.txt" }))
            .await
            .expect_err("symlink escaped read should be rejected"),
    );

    assert_path_escape(
        EditTool
            .execute(
                &context,
                json!({
                    "path": "link_to_outside/outside.txt",
                    "find": "outside",
                    "replace": "changed"
                }),
            )
            .await
            .expect_err("symlink escaped edit should be rejected"),
    );

    assert_path_escape(
        LsTool
            .execute(&context, json!({ "path": "link_to_outside" }))
            .await
            .expect_err("symlink escaped ls should be rejected"),
    );

    assert_path_escape(
        FindTool
            .execute(
                &context,
                json!({
                    "path": "link_to_outside",
                    "pattern": "*.txt"
                }),
            )
            .await
            .expect_err("symlink escaped find should be rejected"),
    );

    assert_path_escape(
        GrepTool
            .execute(
                &context,
                json!({
                    "path": "link_to_outside",
                    "pattern": "needle"
                }),
            )
            .await
            .expect_err("symlink escaped grep should be rejected"),
    );

    assert_path_escape(
        WriteTool
            .execute(
                &context,
                json!({
                    "path": "link_to_outside/new.txt",
                    "content": "escape"
                }),
            )
            .await
            .expect_err("symlink escaped write should be rejected"),
    );
}

#[tokio::test]
async fn find_and_grep_return_deterministic_sorted_output() {
    let workspace = temp_workspace();
    let cwd = workspace.path();
    std::fs::create_dir_all(cwd.join("zeta")).expect("zeta dir should be created");
    std::fs::create_dir_all(cwd.join("alpha")).expect("alpha dir should be created");
    std::fs::write(cwd.join("zeta/two.txt"), "needle zeta\n").expect("zeta file");
    std::fs::write(cwd.join("alpha/one.txt"), "needle alpha\n").expect("alpha file");
    std::fs::write(cwd.join("middle.txt"), "needle middle\n").expect("middle file");

    let context = context(cwd);

    let result = FindTool
        .execute(&context, json!({ "pattern": "*.txt" }))
        .await
        .expect("find should succeed");
    assert_eq!("alpha/one.txt\nmiddle.txt\nzeta/two.txt", result.content);

    let result = GrepTool
        .execute(&context, json!({ "pattern": "needle" }))
        .await
        .expect("grep should succeed");
    assert_eq!(
        "alpha/one.txt:1:needle alpha\nmiddle.txt:1:needle middle\nzeta/two.txt:1:needle zeta",
        result.content
    );
}

#[tokio::test]
async fn existing_path_tools_reject_absolute_paths_inside_cwd() {
    let workspace = temp_workspace();
    let cwd = workspace.path();
    let nested = cwd.join("notes");
    std::fs::create_dir_all(&nested).expect("nested directory should be created");
    let file = nested.join("inside.txt");
    std::fs::write(&file, "needle\n").expect("inside file should be written");

    let context = context(cwd);
    let absolute_file = file.to_string_lossy();
    let absolute_dir = nested.to_string_lossy();

    ReadTool
        .execute(&context, json!({ "path": absolute_file }))
        .await
        .expect_err("absolute read path inside cwd should be rejected");

    EditTool
        .execute(
            &context,
            json!({
                "path": absolute_file,
                "find": "needle",
                "replace": "haystack"
            }),
        )
        .await
        .expect_err("absolute edit path inside cwd should be rejected");

    LsTool
        .execute(&context, json!({ "path": absolute_dir }))
        .await
        .expect_err("absolute ls path inside cwd should be rejected");

    FindTool
        .execute(
            &context,
            json!({
                "path": absolute_dir,
                "pattern": "*.txt"
            }),
        )
        .await
        .expect_err("absolute find path inside cwd should be rejected");

    GrepTool
        .execute(
            &context,
            json!({
                "path": absolute_dir,
                "pattern": "needle"
            }),
        )
        .await
        .expect_err("absolute grep path inside cwd should be rejected");
}
