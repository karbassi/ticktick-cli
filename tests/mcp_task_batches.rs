mod common;

use common::{HEX_PROJECT, mock_projects, v1};
use httpmock::prelude::*;
use serde_json::json;

#[test]
fn move_resolves_all_projects_once_and_posts_one_array() {
    let server = MockServer::start();
    let projects = mock_projects(
        &server,
        json!([{"id":"a","name":"Home"},{"id":"b","name":"Office"}]),
    );
    let batch = server.mock(|when, then| {
        when.method(POST).path(v1("/task/move")).json_body(json!([
            {"taskId":"t1","fromProjectId":"a","toProjectId":"b"},
            {"taskId":"t2","fromProjectId":"b","toProjectId":HEX_PROJECT}
        ]));
        then.status(204);
    });
    let destination = server.mock(|when, then| {
        when.method(GET).path(v1("/project/b/task/t1"));
        then.status(500);
    });
    let mut c = common::start(&server);
    let result = c
        .call_tool(
            "move_tasks",
            json!({"moves":[
                {"task_id":"t1","from_project":"home","to_project":"off"},
                {"task_id":"t2","from_project":"Office","to_project":HEX_PROJECT}
            ]}),
        )
        .ok()
        .json();
    projects.assert();
    batch.assert();
    destination.assert_calls(0);
    assert_eq!(result[1]["taskId"], "t2");
    assert_eq!(result[1]["toProjectId"], HEX_PROJECT);
}

#[test]
fn optional_move_readback_preserves_extra_fields_and_tolerates_sync_delay() {
    let server = MockServer::start();
    let batch = server.mock(|when, then| {
        when.method(POST).path(v1("/task/move"));
        then.status(204);
    });
    let found = server.mock(|when, then| {
        when.method(GET)
            .path(v1(&format!("/project/{HEX_PROJECT}/task/a")));
        then.status(200).json_body(json!({"id":"a","extra":"kept"}));
    });
    let lagging = server.mock(|when, then| {
        when.method(GET).path(v1("/project/inbox123/task/b"));
        then.status(404);
    });
    let mut c = common::start(&server);
    let result = c
        .call_tool(
            "move_tasks",
            json!({"fetch_tasks":true,"moves":[
                {"task_id":"a","from_project":"inbox123","to_project":HEX_PROJECT},
                {"task_id":"b","from_project":HEX_PROJECT,"to_project":"inbox123"}
            ]}),
        )
        .ok()
        .json();
    assert_eq!(
        result,
        json!([
            {"id":"a","status":"ok","data":{"id":"a","extra":"kept"}},
            {"id":"b","status":"ok","data":{"id":"b","projectId":"inbox123"}}
        ])
    );
    batch.assert();
    found.assert();
    lagging.assert();
}

#[test]
fn move_failure_in_a_successful_http_response_is_reported() {
    let server = MockServer::start();
    let batch = server.mock(|when, then| {
        when.method(POST).path(v1("/task/move"));
        then.status(200)
            .json_body(json!({"id2error":{"t2":"missing"}}));
    });
    let mut c = common::start(&server);
    let result = c.call_tool(
        "move_tasks",
        json!({"moves":[
            {"task_id":"t2","from_project":"inbox123","to_project":HEX_PROJECT}
        ]}),
    );
    assert!(result.is_error && result.text.contains("t2"));
    batch.assert();
}

#[test]
fn batch_edit_reports_errors_in_place_and_continues_with_independent_patches() {
    let server = MockServer::start();
    let first = server.mock(|when, then| {
        when.method(POST)
            .path(v1("/task/a"))
            .json_body(json!({"taskId":"a","projectId":HEX_PROJECT,"dueDate":null}));
        then.status(200).json_body(json!({"id":"a"}));
    });
    let second = server.mock(|when, then| {
        when.method(POST)
            .path(v1("/task/b"))
            .json_body(json!({"taskId":"b","projectId":"inbox123","priority":5}));
        then.status(404);
    });
    let third = server.mock(|when, then| {
        when.method(POST)
            .path(v1("/task/c"))
            .json_body(json!({"taskId":"c","projectId":HEX_PROJECT,"title":"Rename"}));
        then.status(200).json_body(json!({"id":"c"}));
    });
    let mut c = common::start(&server);
    let result = c.call_tool(
        "edit_tasks",
        json!({"tasks":[
            {"task_id":"a","project":HEX_PROJECT,"clear_due":"yes"},
            {"task_id":"b","project":"inbox123","priority":"high"},
            {"task_id":"c","project":HEX_PROJECT,"title":"Rename"}
        ]}),
    );
    assert!(result.is_error, "{}", result.text);
    let rows = result.json();
    assert_eq!(rows[0]["status"], "ok");
    assert_eq!(rows[1]["id"], "b");
    assert_eq!(rows[1]["status"], "error");
    assert!(rows[1]["error"].as_str().unwrap().contains("404"));
    assert_eq!(rows[2]["status"], "ok");
    first.assert();
    second.assert();
    third.assert();
}

#[test]
fn batch_previews_and_creates_use_independent_task_fields() {
    let server = MockServer::start();
    let first = server.mock(|when, then| {
        when.method(POST)
            .path(v1("/task"))
            .json_body(json!({"title":"A","priority":5}));
        then.status(200).json_body(json!({"id":"a"}));
    });
    let second = server.mock(|when, then| {
        when.method(POST)
            .path(v1("/task"))
            .json_body(json!({"title":"B","tags":["out"]}));
        then.status(200).json_body(json!({"id":"b"}));
    });
    let mut c = common::start(&server);
    let mut args = json!({"tasks":[{"title":"A","priority":"high","dry_run":true},{"title":"B","tags":["out"],"dry_run":"yes"}]});
    let rows = c.call_tool("add_tasks", args.clone()).ok().json();
    assert_eq!(rows[0]["data"]["priority"], 5);
    assert_eq!(rows[1]["data"]["dryRun"], true);
    first.assert_calls(0);
    second.assert_calls(0);
    for t in args["tasks"].as_array_mut().unwrap() {
        t.as_object_mut().unwrap().remove("dry_run");
    }
    c.call_tool("add_tasks", args).ok();
    first.assert();
    second.assert();
}

#[test]
fn ids_are_applied_to_each_child_and_delete_in_the_resolved_project() {
    let server = MockServer::start();
    let projects = mock_projects(&server, json!([{"id":"p","name":"Home"}]));
    let mut c = common::start(&server);
    for (tool, parent) in [("set_subtasks", "top"), ("unparent_tasks", "")] {
        let updates: Vec<_> = ["a", "b"]
            .iter()
            .map(|id| {
                server.mock(|when, then| {
                    when.method(POST)
                        .path(v1(&format!("/task/{id}")))
                        .json_body(json!({"taskId":id,"projectId":"p","parentId":parent}));
                    then.status(200).json_body(json!({"id":id}));
                })
            })
            .collect();
        let mut args = json!({"project":"Home","task_ids":["a","b"]});
        if !parent.is_empty() {
            args["parent_id"] = json!(parent);
        }
        c.call_tool(tool, args).ok();
        for update in updates {
            update.assert();
        }
    }
    let deletes: Vec<_> = ["a", "b"]
        .iter()
        .map(|id| {
            server.mock(|when, then| {
                when.method(DELETE)
                    .path(v1(&format!("/project/p/task/{id}")));
                then.status(204);
            })
        })
        .collect();
    c.call_tool(
        "delete_tasks",
        json!({"project":"Home","task_ids":["a","b"]}),
    )
    .ok();
    for delete in deletes {
        delete.assert();
    }
    projects.assert_calls(3);
}

#[test]
fn invalid_batches_never_reach_the_api() {
    let server = MockServer::start();
    let api = server.mock(|when, then| {
        when.any_request();
        then.status(200);
    });
    let mut c = common::start(&server);
    for (tool, args) in [
        ("edit_tasks", json!({"tasks":[]})),
        ("move_tasks", json!({"moves":[]})),
        (
            "delete_tasks",
            json!({"project":"inbox","task_ids":["a","a"]}),
        ),
        (
            "delete_tasks",
            json!({"project":"inbox","task_ids":["a","x/y"]}),
        ),
        (
            "set_subtasks",
            json!({"project":"inbox","task_ids":["a"],"parent_id":"a"}),
        ),
        (
            "add_tasks",
            json!({"tasks":[{"title":"A"},{"title":"B","dry_run":true}]}),
        ),
    ] {
        let result = c.call_tool(tool, args);
        assert!(
            result.is_error && !result.text.contains("Unknown tool"),
            "{tool}: {}",
            result.text
        );
    }
    api.assert_calls(0);
}

#[test]
fn batch_inputs_match_the_corresponding_single_task_schemas() {
    let server = MockServer::start();
    let tools = common::start(&server).list_tools();
    let schema =
        |name: &str| &tools.iter().find(|tool| tool["name"] == name).unwrap()["inputSchema"];
    for (batch, field, single) in [
        ("add_tasks", "tasks", "add_task"),
        ("edit_tasks", "tasks", "edit_task"),
        ("move_tasks", "moves", "move_task"),
    ] {
        let item = &schema(batch)["properties"][field]["items"];
        for key in ["properties", "required", "additionalProperties"] {
            assert_eq!(item[key], schema(single)[key], "{batch} {key}");
        }
    }
}
