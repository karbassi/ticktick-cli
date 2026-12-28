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
fn explicit_all_day_overrides_date_inference_and_can_change_independently() {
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
fn editing_a_checklist_distinguishes_empty_text_from_explicit_clears() {
    let server = MockServer::start();
    let update = server.mock(|when, then| {
        when.method(POST).path(v1("/task/t1")).json_body(json!({
            "taskId":"t1", "projectId":HEX_PROJECT,
            "content":null, "desc":"",
            "items":[{"title":"Plan","status":0},{"title":"Review","status":0}]
        }));
        then.status(200).json_body(json!({"id":"t1"}));
    });
    let clear = server.mock(|when, then| {
        when.method(POST).path(v1("/task/t2")).json_body(json!({
            "taskId":"t2", "projectId":HEX_PROJECT, "desc":null, "items":[]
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
