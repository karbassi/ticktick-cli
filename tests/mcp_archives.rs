mod common;

use common::{HEX_PROJECT, McpBuilder, mock_projects, v1, v2};
use httpmock::prelude::*;
use serde_json::json;

#[test]
fn plain_list_projects_keeps_its_parameterless_schema_and_call() {
    let server = MockServer::start();
    let list = mock_projects(&server, json!([]));
    let mut client = common::start(&server);
    let tool = client
        .list_tools()
        .into_iter()
        .find(|t| t["name"] == "list_projects")
        .unwrap();
    assert_eq!(
        tool["inputSchema"],
        json!({"type":"object", "properties":{}})
    );
    let result = client.result("tools/call", json!({"name":"list_projects"}));
    assert_eq!(result["content"][0]["text"], "[]");
    list.assert();
}

#[test]
fn archived_filter_keeps_unknown_fields_and_does_not_affect_plain_lists() {
    let server = MockServer::start();
    mock_projects(
        &server,
        json!([
            {"id": "p1", "name": "Active"},
            {"id": "p2", "name": "Archived", "closed": true, "extra": 13},
            {"id": "p3", "name": "Restored", "closed": false}
        ]),
    );
    let mut client = McpBuilder::new(&server).extended().start();
    let filtered = client
        .call_tool("list_projects", json!({"archived": true}))
        .ok()
        .json();
    assert_eq!(
        filtered,
        json!([{"id": "p2", "name": "Archived", "closed": true, "extra": 13}])
    );
    let all = client.call_tool("list_projects", json!({})).ok().json();
    assert_eq!(all.as_array().unwrap().len(), 3);
}

#[test]
fn edit_project_kind_changes_only_requested_fields() {
    let server = MockServer::start();
    mock_projects(&server, json!([{"id": "p1", "name": "Travel"}]));
    let post = server.mock(|when, then| {
        when.method(POST)
            .path(v1("/project/p1"))
            .json_body(json!({"id": "p1", "kind": "NOTE", "name": "Trip"}));
        then.status(200).json_body(json!({"id": "p1"}));
    });
    McpBuilder::new(&server)
        .extended()
        .start()
        .call_tool(
            "edit_project",
            json!({"project": "trav", "kind": "NOTE", "name": "Trip"}),
        )
        .ok();
    post.assert();
}

#[test]
fn archive_reports_partial_progress_and_stops_after_first_failed_write() {
    let server = MockServer::start();
    let list = mock_projects(
        &server,
        json!([
            {"id": "p1", "name": "Primary"},
            {"id": "p2", "name": "Blocked"}
        ]),
    );
    let first = server.mock(|when, then| {
        when.method(POST)
            .path(v1("/project/p1"))
            .json_body(json!({"id": "p1", "closed": true}));
        then.status(200)
            .json_body(json!({"id": "p1", "closed": true}));
    });
    let second = server.mock(|when, then| {
        when.method(POST).path(v1("/project/p2"));
        then.status(403);
    });
    let last = server.mock(|when, then| {
        when.method(POST)
            .path(v1(&format!("/project/{HEX_PROJECT}")));
        then.status(200);
    });
    let result = McpBuilder::new(&server).extended().start().call_tool(
        "archive_projects",
        json!({"projects": ["prim", "Blocked", HEX_PROJECT]}),
    );
    assert!(result.is_error, "{}", result.text);
    assert!(
        result.text.contains("1 of 3") && result.text.contains("Blocked"),
        "{}",
        result.text
    );
    list.assert_calls(1);
    first.assert();
    second.assert();
    last.assert_calls(0);
}

#[test]
fn unarchive_project_by_id_sends_only_closed_without_listing_projects() {
    let server = MockServer::start();
    let list = mock_projects(&server, json!([]));
    let post = server.mock(|when, then| {
        when.method(POST)
            .path(v1(&format!("/project/{HEX_PROJECT}")))
            .json_body(json!({"id": HEX_PROJECT, "closed": false}));
        then.status(200)
            .json_body(json!({"id": HEX_PROJECT, "closed": false}));
    });
    McpBuilder::new(&server)
        .extended()
        .start()
        .call_tool("unarchive_projects", json!({"projects": [HEX_PROJECT]}))
        .ok();
    list.assert_calls(0);
    post.assert();
}

#[test]
fn invalid_targets_do_not_trigger_an_inbox_probe_or_any_writes() {
    let server = MockServer::start();
    let any = server.mock(|when, then| {
        when.any_request();
        then.status(400);
    });
    let mut client = McpBuilder::new(&server).extended().start();
    for (tool, args) in [
        (
            "archive_projects",
            json!({"projects": [HEX_PROJECT, "Inbox"]}),
        ),
        (
            "archive_projects",
            json!({"projects": [HEX_PROJECT, "inbox123"]}),
        ),
        ("unarchive_projects", json!({"projects": ["  InBoX42 "]})),
        ("archive_projects", json!({"projects": [" Inbox "]})),
        ("unarchive_projects", json!({"projects": []})),
        ("unarchive_habits", json!({"habits": [" "]})),
    ] {
        let result = client.call_tool(tool, args);
        assert!(result.is_error, "{tool}: {}", result.text);
    }
    any.assert_calls(0);
}

#[test]
fn projects_starting_with_inbox_are_still_resolved_by_name() {
    let server = MockServer::start();
    mock_projects(&server, json!([{"id": "p1", "name": "Inbox123 notes"}]));
    let post = server.mock(|when, then| {
        when.method(POST)
            .path(v1("/project/p1"))
            .json_body(json!({"id": "p1", "closed": true}));
        then.status(200)
            .json_body(json!({"id": "p1", "closed": true}));
    });
    McpBuilder::new(&server)
        .extended()
        .start()
        .call_tool("archive_projects", json!({"projects": ["Inbox123 notes"]}))
        .ok();
    post.assert();
}

#[test]
fn unarchive_habits_preserves_full_records_and_reports_rejected_items() {
    let server = MockServer::start();
    let id = "1234567890abcdef12345678";
    let list = server.mock(|when, then| {
        when.method(GET).path(v2("/habits"));
        then.status(200).json_body(json!([
            {"id": "h1", "name": "Water", "etag": "v1", "color": "blue", "status": 1},
            {"id": id, "name": "Read", "etag": "v2", "extra": {"key": 42}, "status": 1}
        ]));
    });
    let post = server.mock(|when, then| {
        when.method(POST)
            .path(v2("/habits/batch"))
            .json_body(json!({"update": [
                {"id": "h1", "name": "Water", "etag": "v1", "color": "blue", "status": 0},
                {"id": id, "name": "Read", "etag": "v2", "extra": {"key": 42}, "status": 0}
            ]}));
        then.status(200)
            .json_body(json!({"id2etag": {"h1": "v3"}, "id2error": {id: "EXCEED"}}));
    });
    let result = McpBuilder::new(&server)
        .extended()
        .start()
        .call_tool("unarchive_habits", json!({"habits": ["wat", id]}));
    assert!(result.is_error, "{}", result.text);
    assert!(
        result.text.contains(id) && result.text.contains("EXCEED"),
        "{}",
        result.text
    );
    list.assert_calls(1);
    post.assert();
}

#[test]
fn missing_habit_aborts_before_writing_a_partial_batch() {
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(GET).path(v2("/habits"));
        then.status(200)
            .json_body(json!([{"id": "h1", "name": "Water", "status": 1}]));
    });
    let post = server.mock(|when, then| {
        when.method(POST).path(v2("/habits/batch"));
        then.status(200).json_body(json!({}));
    });
    let result = McpBuilder::new(&server)
        .extended()
        .start()
        .call_tool("unarchive_habits", json!({"habits": ["Water", "Unknown"]}));
    assert!(
        result.is_error && result.text.contains("Unknown"),
        "{}",
        result.text
    );
    post.assert_calls(0);
}

#[test]
fn unarchive_single_habit_accepts_empty_batch_errors() {
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(GET).path(v2("/habits"));
        then.status(200)
            .json_body(json!([{"id": "h1", "name": "Water", "status": 1}]));
    });
    let post = server.mock(|when, then| {
        when.method(POST)
            .path(v2("/habits/batch"))
            .json_body(json!({"update": [{"id": "h1", "name": "Water", "status": 0}]}));
        then.status(200)
            .json_body(json!({"id2etag": {"h1": "v2"}, "id2error": {}}));
    });
    McpBuilder::new(&server)
        .extended()
        .start()
        .call_tool("unarchive_habits", json!({"habits": ["Water"]}))
        .ok();
    post.assert();
}
