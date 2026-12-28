mod common;

use common::{HEX_PROJECT, McpBuilder, v1};
use httpmock::prelude::*;
use serde_json::json;

#[test]
fn duration_crosses_midnight_in_the_requested_zone_without_adding_reminders() {
    let server = MockServer::start();
    let update = server.mock(|when, then| {
        when.method(POST).path(v1("/task/t1")).json_body(json!({
            "taskId": "t1", "projectId": HEX_PROJECT,
            "startDate": "2027-01-31T23:45:00.000-0300",
            "dueDate": "2027-02-01T01:15:00.000-0300",
            "timeZone": "America/Sao_Paulo", "isAllDay": false
        }));
        then.status(200).json_body(json!({"id":"t1"}));
    });
    let mut c = McpBuilder::new(&server).extended().start();
    c.call_tool(
        "edit_task",
        json!({
            "task_id":"t1", "project":HEX_PROJECT, "start":"2027-01-31T23:45",
            "duration":"1h30m", "timezone":"america/sao_paulo"
        }),
    )
    .ok();
    update.assert();
}

#[test]
fn extended_edits_infer_all_day_from_start_unless_explicitly_overridden() {
    let server = MockServer::start();
    let mut c = McpBuilder::new(&server).extended().start();
    for (id, patch, expected) in [
        (
            "timed",
            json!({"all_day":true,"due":"2027-01-01T08:30"}),
            json!({
                "dueDate":"2027-01-01T08:30:00.000-0600","isAllDay":true
            }),
        ),
        ("alone", json!({"all_day":false}), json!({"isAllDay":false})),
        (
            "date",
            json!({"start":"2027-01-01"}),
            json!({
                "startDate":"2027-01-01T00:00:00.000-0600","isAllDay":true
            }),
        ),
        (
            "start",
            json!({"start":"2027-01-01T13:00"}),
            json!({
                "startDate":"2027-01-01T13:00:00.000-0600","isAllDay":false
            }),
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
        args["project"] = json!(HEX_PROJECT);
        args["task_id"] = json!(id);
        c.call_tool("edit_task", args).ok();
        update.assert();
    }
}

#[test]
fn checklist_edits_clear_only_the_requested_text_fields() {
    let server = MockServer::start();
    let update = server.mock(|when, then| {
        when.method(POST).path(v1("/task/t1")).json_body(json!({
            "taskId":"t1", "projectId":HEX_PROJECT,
            "content":"", "desc":"",
            "items":[{"title":"Plan","status":0},{"title":"Review","status":0}]
        }));
        then.status(200).json_body(json!({"id":"t1"}));
    });
    let clear = server.mock(|when, then| {
        when.method(POST).path(v1("/task/t2")).json_body(json!({
            "taskId":"t2", "projectId":HEX_PROJECT, "desc":"", "items":[]
        }));
        then.status(200).json_body(json!({"id":"t2"}));
    });
    let mut c = McpBuilder::new(&server).extended().start();
    c.call_tool(
        "edit_task",
        json!({
            "task_id":"t1", "project":HEX_PROJECT, "clear_content":true,
            "desc":"", "items":["Plan","Review"]
        }),
    )
    .ok();
    c.call_tool(
        "edit_task",
        json!({
            "task_id":"t2", "project":HEX_PROJECT, "clear_desc":true, "items":[]
        }),
    )
    .ok();
    update.assert();
    clear.assert();
}

#[test]
fn invalid_edits_fail_before_an_inbox_probe() {
    let server = MockServer::start();
    let api = server.mock(|when, then| {
        when.any_request();
        then.status(500);
    });
    let mut c = McpBuilder::new(&server).extended().start();
    for (mut args, field) in [
        (json!({"clear_content":true,"content":"x"}), "content"),
        (json!({"clear_desc":true,"desc":"x"}), "desc"),
        (json!({"duration":"10m"}), "duration"),
        (json!({"duration":"10m","start":"2027-01-01"}), "duration"),
        (
            json!({"duration":"0m","start":"2027-01-01T09:30"}),
            "duration",
        ),
        (
            json!({"duration":"10m","start":"2027-01-01T09:30","due":"2027-01-01T10:30"}),
            "due",
        ),
        (
            json!({"duration":"10m","start":"2027-01-01T09:30","clear_due":true}),
            "clear_due",
        ),
        (
            json!({"duration":"10m","start":"2027-01-01T09:30","clear_start":true}),
            "clear_start",
        ),
    ] {
        args["project"] = json!("inbox");
        args["task_id"] = json!("t");
        let res = c.call_tool("edit_task", args);
        assert!(res.is_error && res.text.contains(field), "{}", res.text);
    }
    api.assert_calls(0);
}

#[test]
fn mixed_dates_use_the_timed_start_only_in_extended_mode() {
    for (extended, all_day, reminder) in [
        (false, true, "TRIGGER:P0DT9H0M0S"),
        (true, false, "TRIGGER:PT0S"),
    ] {
        let server = MockServer::start();
        let mut c = if extended {
            McpBuilder::new(&server).extended().start()
        } else {
            common::start(&server)
        };
        let create = server.mock(|when, then| {
            when.method(POST).path(v1("/task")).json_body(json!({
                "title":"Plan", "startDate":"2027-01-01T11:00:00.000-0600",
                "dueDate":"2027-01-02T00:00:00.000-0600",
                "isAllDay":all_day, "reminders":[reminder]
            }));
            then.status(200).json_body(json!({"id":"t1"}));
        });
        let edit = server.mock(|when, then| {
            when.method(POST).path(v1("/task/t1")).json_body(json!({
                "taskId":"t1", "projectId":HEX_PROJECT,
                "startDate":"2027-01-01T11:00:00.000-0600",
                "dueDate":"2027-01-02T00:00:00.000-0600", "isAllDay":all_day
            }));
            then.status(200).json_body(json!({"id":"t1"}));
        });
        c.call_tool(
            "add_task",
            json!({
                "title":"Plan", "start":"2027-01-01T11:00", "due":"2027-01-02"
            }),
        )
        .ok();
        c.call_tool(
            "edit_task",
            json!({
                "task_id":"t1", "project":HEX_PROJECT,
                "start":"2027-01-01T11:00", "due":"2027-01-02"
            }),
        )
        .ok();
        create.assert();
        edit.assert();
    }
}

#[test]
fn extended_creation_keeps_an_explicit_all_day_without_adding_a_reminder() {
    let server = MockServer::start();
    let create = server.mock(|when, then| {
        when.method(POST)
            .path(v1("/task"))
            .json_body(json!({"title":"Plan"}));
        then.status(200).json_body(json!({"id":"t1"}));
    });
    let mut legacy = common::start(&server);
    legacy
        .call_tool("add_task", json!({"title":"Plan","all_day":true}))
        .ok();
    create.assert();
    let mut c = McpBuilder::new(&server).extended().start();
    for all_day in [true, false] {
        let preview = c
            .call_tool(
                "add_task",
                json!({
                    "title":"Plan","all_day":all_day,"dry_run":true
                }),
            )
            .ok()
            .json();
        assert_eq!(
            preview,
            json!({"title":"Plan","isAllDay":all_day,"dryRun":true})
        );
    }
}

#[test]
fn extended_creation_rejects_duration_with_both_dates_before_inbox_resolution() {
    let server = MockServer::start();
    let api = server.mock(|when, then| {
        when.any_request();
        then.status(500);
    });
    let mut c = McpBuilder::new(&server).extended().start();
    let error = c.call_tool(
        "add_task",
        json!({
            "project":"inbox", "title":"Plan", "start":"2027-01-01T09:00",
            "due":"2027-01-01T10:00", "duration":"30m"
        }),
    );
    assert!(
        error.is_error && error.text.contains("duration"),
        "{}",
        error.text
    );
    let preview = c
        .call_tool(
            "add_task",
            json!({
                "title":"Plan","due":"2027-01-01T09:00","duration":"30m","dry_run":true
            }),
        )
        .ok()
        .json();
    assert_eq!(preview["startDate"], "2027-01-01T09:00:00.000-0600");
    assert_eq!(preview["dueDate"], "2027-01-01T09:30:00.000-0600");
    api.assert_calls(0);
}

#[test]
fn cli_and_mcp_clear_text_with_empty_strings_but_dates_with_null() {
    let server = MockServer::start();
    let patch = server.mock(|when, then| {
        when.method(POST).path(v1("/task/t1")).json_body(json!({
            "taskId":"t1","projectId":HEX_PROJECT,
            "content":"","desc":"","startDate":null,"dueDate":null
        }));
        then.status(200)
            .json_body(json!({"id":"t1","projectId":HEX_PROJECT,"title":"Review"}));
    });
    let dir = tempfile::tempdir().unwrap();
    let cli = common::isolated_command(dir.path())
        .env("TICKTICK_ACCESS_TOKEN", common::ACCESS_TOKEN)
        .env("TICKTICK_API_BASE", server.url("/open/v1"))
        .args([
            "task",
            "edit",
            HEX_PROJECT,
            "t1",
            "--clear-content",
            "--clear-desc",
            "--clear-start",
            "--clear-due",
        ])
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
        json!({
            "project":HEX_PROJECT,"task_id":"t1","clear_content":true,
            "clear_desc":true,"clear_start":true,"clear_due":true
        }),
    )
    .ok();
    patch.assert_calls(2);
}
