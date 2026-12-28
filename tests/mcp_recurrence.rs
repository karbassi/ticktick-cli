mod common;

use common::{HEX_PROJECT, McpBuilder, v1};
use httpmock::prelude::*;
use serde_json::json;

#[test]
fn weekly_task_matches_the_cli_preview_and_creates_one_series() {
    let server = MockServer::start();
    let rule = "RRULE:FREQ=WEEKLY;INTERVAL=1;BYDAY=TH";
    let mut args = json!({
        "title":"Review", "start":"2027-01-07T13:30", "duration":"30m",
        "timezone":"America/Sao_Paulo", "repeat":rule, "dry_run":true
    });
    let dir = tempfile::tempdir().unwrap();
    let cli = common::isolated_command(dir.path())
        .args([
            "task",
            "add",
            "Review",
            "--start",
            "2027-01-07T13:30",
            "--duration",
            "30m",
            "--timezone",
            "America/Sao_Paulo",
            "--repeat",
            rule,
            "--dry-run",
        ])
        .output()
        .unwrap();
    assert!(
        cli.status.success(),
        "{}",
        String::from_utf8_lossy(&cli.stderr)
    );
    let mut c = McpBuilder::new(&server).extended().start();
    let mut preview = c.call_tool("add_task", args.clone()).ok().json();
    assert_eq!(
        preview,
        serde_json::from_slice::<serde_json::Value>(&cli.stdout).unwrap()
    );
    assert_eq!(preview["repeatFlag"], rule);
    preview.as_object_mut().unwrap().remove("dryRun");
    let create = server.mock(|when, then| {
        when.method(POST).path(v1("/task")).json_body(preview);
        then.status(200)
            .json_body(json!({"id":"t1","repeatFlag":rule}));
    });
    args.as_object_mut().unwrap().remove("dry_run");
    c.call_tool("add_task", args).ok();
    create.assert();
}

#[test]
fn edits_distinguish_setting_clearing_and_omitting_a_rule() {
    let server = MockServer::start();
    let mut c = McpBuilder::new(&server).extended().start();
    let rule = "RRULE:FREQ=MONTHLY;INTERVAL=2;COUNT=4";
    for (id, patch, expected) in [
        ("set", json!({"repeat":rule}), json!({"repeatFlag":rule})),
        (
            "clear",
            json!({"clear_repeat":true}),
            json!({"repeatFlag":""}),
        ),
        (
            "keep",
            json!({"repeat":null,"title":"Renamed"}),
            json!({"title":"Renamed"}),
        ),
    ] {
        let mut body = expected;
        body["taskId"] = json!(id);
        body["projectId"] = json!(HEX_PROJECT);
        let update = server.mock(|when, then| {
            when.method(POST)
                .path(v1(&format!("/task/{id}")))
                .json_body(body);
            then.status(200).json_body(json!({"id":id}));
        });
        let mut args = patch;
        args["task_id"] = json!(id);
        args["project"] = json!(HEX_PROJECT);
        c.call_tool("edit_task", args).ok();
        update.assert();
    }
}

#[test]
fn conflicting_or_blank_rules_fail_before_inbox_discovery() {
    let server = MockServer::start();
    let api = server.mock(|when, then| {
        when.any_request();
        then.status(500);
    });
    let mut c = McpBuilder::new(&server).extended().start();
    for (name, args) in [
        (
            "add_task",
            json!({"project":"inbox","title":"One","repeat":" "}),
        ),
        (
            "edit_task",
            json!({"project":"inbox","task_id":"t","repeat":"RRULE:FREQ=DAILY","clear_repeat":true}),
        ),
    ] {
        let err = c.call_tool(name, args);
        assert!(err.is_error && err.text.contains("repeat"), "{}", err.text);
    }
    api.assert_calls(0);
}

#[test]
fn cli_and_mcp_clear_the_rule_with_the_same_explicit_empty_string() {
    let server = MockServer::start();
    let clear = server.mock(|when, then| {
        when.method(POST)
            .path(v1("/task/t1"))
            .json_body(json!({"taskId":"t1","projectId":HEX_PROJECT,"repeatFlag":""}));
        then.status(200)
            .json_body(json!({"id":"t1","projectId":HEX_PROJECT,"title":"Review","repeatFlag":""}));
    });
    let dir = tempfile::tempdir().unwrap();
    let cli = common::isolated_command(dir.path())
        .env("TICKTICK_ACCESS_TOKEN", common::ACCESS_TOKEN)
        .env("TICKTICK_API_BASE", server.url("/open/v1"))
        .args(["task", "edit", HEX_PROJECT, "t1", "--clear-repeat"])
        .output()
        .unwrap();
    assert!(
        cli.status.success(),
        "{}",
        String::from_utf8_lossy(&cli.stderr)
    );
    let mut c = McpBuilder::new(&server).extended().start();
    c.call_tool(
        "edit_task",
        json!({"project":HEX_PROJECT,"task_id":"t1","clear_repeat":true}),
    )
    .ok();
    clear.assert_calls(2);
}

#[test]
fn completion_warns_against_automatic_retries_only_in_extended_mode() {
    let server = MockServer::start();
    for (mut client, expected) in [
        (common::start(&server), true),
        (McpBuilder::new(&server).extended().start(), false),
    ] {
        let tool = client
            .list_tools()
            .into_iter()
            .find(|t| t["name"] == "complete_task")
            .unwrap();
        assert_eq!(tool["annotations"]["idempotentHint"], expected);
    }
}
