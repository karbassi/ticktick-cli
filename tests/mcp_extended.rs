mod common;

use common::{HEX_PROJECT, McpBuilder, v1};
use httpmock::prelude::*;
use serde_json::json;

#[test]
fn default_mode_rejects_a_preview_instead_of_creating_a_task() {
    let server = MockServer::start();
    let write = server.mock(|when, then| {
        when.method(POST);
        then.status(200).json_body(json!({}));
    });
    let mut c = common::start(&server);
    let result = c.call_tool("add_task", json!({"title": "Try", "dry_run": true}));
    assert!(result.is_error, "{}", result.text);
    write.assert_calls(0);
}

#[test]
fn preview_leaves_an_uncached_inbox_unresolved_and_makes_no_requests() {
    let server = MockServer::start();
    let any_request = server.mock(|when, then| {
        when.any_request();
        then.status(500);
    });
    let mut c = McpBuilder::new(&server).extended().start();
    let preview = c
        .call_tool(
            "add_task",
            json!({
                "title": "Plan", "project": "Inbox", "column": "To do",
                "start": "2027-01-07T13:30", "duration": "30m",
                "timezone": "America/Sao_Paulo", "dry_run": "yes"
            }),
        )
        .ok()
        .json();
    assert_eq!(
        preview,
        json!({
            "dryRun": true, "title": "Plan", "projectId": "inbox", "columnId": "To do",
            "startDate": "2027-01-07T13:30:00.000-0300", "dueDate": "2027-01-07T14:00:00.000-0300",
            "timeZone": "America/Sao_Paulo", "isAllDay": false, "reminders": ["TRIGGER:PT0S"]
        })
    );
    any_request.assert_calls(0);
}

#[test]
fn preview_matches_the_subsequent_request_with_resolved_ids() {
    let server = MockServer::start();
    common::mock_projects(&server, json!([{"name":"Home","id":HEX_PROJECT}]));
    server.mock(|when, then| {
        when.method(GET)
            .path(v1(&format!("/project/{HEX_PROJECT}/column")));
        then.status(200)
            .json_body(json!([{"id":"c1","name":"To do"}]));
    });
    let mut c = McpBuilder::new(&server).extended().start();
    let mut args = json!({"title":"Plan","project":"Home","column":"To do","dry_run":true});
    let mut preview = c.call_tool("add_task", args.clone()).ok().json();
    assert_eq!(preview["projectId"], HEX_PROJECT);
    assert_eq!(preview["columnId"], "c1");
    preview.as_object_mut().unwrap().remove("dryRun");
    let write = server.mock(|when, then| {
        when.method(POST).path(v1("/task")).json_body(preview);
        then.status(200).json_body(json!({"id":"t1"}));
    });
    args.as_object_mut().unwrap().remove("dry_run");
    c.call_tool("add_task", args).ok();
    write.assert();
}
