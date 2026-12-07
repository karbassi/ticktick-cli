//! Folder changes are read back: v1 ignores every way of clearing `groupId`,
//! and both APIs answer 200 whether or not the change was applied (#61).

mod common;

use httpmock::prelude::*;
use serde_json::json;

fn run(server: &MockServer, args: &[&str]) -> std::process::Output {
    let dir = tempfile::tempdir().unwrap();
    common::isolated_command(dir.path())
        .args(args)
        .env("TICKTICK_ACCESS_TOKEN", common::ACCESS_TOKEN)
        .env("TICKTICK_API_BASE", server.url("/open/v1"))
        .env("TICKTICK_V2_BASE", server.url("/api/v2"))
        .env("TICKTICK_V2_SESSION_TOKEN", common::SESSION_TOKEN)
        .output()
        .unwrap()
}

fn mock_lists(server: &MockServer) {
    server.mock(|when, then| {
        when.method(GET).path("/open/v1/project");
        then.status(200)
            .json_body(json!([{"id": "p1", "name": "Work", "groupId": "g1"}]));
    });
    server.mock(|when, then| {
        when.method(GET).path("/open/v1/project/group");
        then.status(200)
            .json_body(json!([{"id": "g1", "name": "Home"}, {"id": "g2", "name": "Away"}]));
    });
}

fn mock_v2_clear(server: &MockServer) -> httpmock::Mock<'_> {
    server.mock(|when, then| {
        when.method(GET).path("/api/v2/batch/check/0");
        then.status(200).json_body(json!({"projectProfiles": [
            {"id": "p1", "name": "Work", "groupId": "g1", "etag": "e1"},
        ]}));
    });
    server.mock(|when, then| {
        when.method(POST)
            .path("/api/v2/batch/project")
            .json_body(json!({
                "add": [], "delete": [],
                "update": [{"id": "p1", "name": "Work", "groupId": "NONE", "etag": "e1"}],
            }));
        then.status(200)
            .json_body(json!({"id2etag": {"p1": "e2"}, "id2error": {}}));
    })
}

fn mock_read_back(server: &MockServer, project: serde_json::Value) {
    server.mock(|when, then| {
        when.method(GET).path("/open/v1/project/p1");
        then.status(200).json_body(project);
    });
}

#[test]
fn folder_none_clears_through_v2_and_checks() {
    let server = MockServer::start();
    mock_lists(&server);
    let clear = mock_v2_clear(&server);
    let v1_update = server.mock(|when, then| {
        when.method(POST).path("/open/v1/project/p1");
        then.status(200).json_body(json!({"id": "p1"}));
    });
    mock_read_back(&server, json!({"id": "p1", "name": "Work"}));

    let out = run(&server, &["project", "edit", "Work", "--folder", "none"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    clear.assert();
    v1_update.assert_calls(0);
    let project: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(project["id"], "p1");
}

#[test]
fn folder_none_that_does_not_stick_is_an_error() {
    let server = MockServer::start();
    mock_lists(&server);
    mock_v2_clear(&server);
    mock_read_back(
        &server,
        json!({"id": "p1", "name": "Work", "groupId": "g1"}),
    );

    let out = run(&server, &["project", "edit", "Work", "--folder", "none"]);
    assert!(!out.status.success());
    let err: serde_json::Value = serde_json::from_slice(&out.stderr).unwrap();
    assert!(
        err["error"]
            .as_str()
            .unwrap()
            .contains("still in folder g1"),
        "{err}"
    );
}

#[test]
fn folder_none_with_a_rename_still_sends_the_rename_to_v1() {
    let server = MockServer::start();
    mock_lists(&server);
    mock_v2_clear(&server);
    let rename = server.mock(|when, then| {
        when.method(POST)
            .path("/open/v1/project/p1")
            .json_body(json!({"id": "p1", "name": "Job"}));
        then.status(200)
            .json_body(json!({"id": "p1", "name": "Job"}));
    });
    mock_read_back(&server, json!({"id": "p1", "name": "Job"}));

    let out = run(
        &server,
        &[
            "project", "edit", "Work", "--name", "Job", "--folder", "none",
        ],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    rename.assert();
}

#[test]
fn moving_to_a_folder_is_checked_too() {
    let server = MockServer::start();
    mock_lists(&server);
    server.mock(|when, then| {
        when.method(POST)
            .path("/open/v1/project/p1")
            .json_body(json!({"id": "p1", "groupId": "g2"}));
        then.status(200).json_body(json!({"id": "p1"}));
    });
    mock_read_back(
        &server,
        json!({"id": "p1", "name": "Work", "groupId": "g1"}),
    );

    let out = run(&server, &["project", "edit", "Work", "--folder", "Away"]);
    assert!(!out.status.success());
    let err: serde_json::Value = serde_json::from_slice(&out.stderr).unwrap();
    assert!(
        err["error"].as_str().unwrap().contains("folder g2"),
        "{err}"
    );
}

#[test]
fn project_add_rejects_folder_none_without_requests() {
    let server = MockServer::start();
    let any = server.mock(|when, then| {
        when.any_request();
        then.status(200).json_body(json!({}));
    });
    let out = run(&server, &["project", "add", "New", "--folder", "none"]);
    assert!(!out.status.success());
    any.assert_calls(0);
}

#[test]
fn folder_none_without_a_session_writes_nothing() {
    let server = MockServer::start();
    mock_lists(&server);
    let writes = server.mock(|when, then| {
        when.method(POST);
        then.status(200).json_body(json!({"id": "p1"}));
    });
    let dir = tempfile::tempdir().unwrap();
    let out = common::isolated_command(dir.path())
        .args([
            "project", "edit", "Work", "--name", "Job", "--folder", "none",
        ])
        .env("TICKTICK_ACCESS_TOKEN", common::ACCESS_TOKEN)
        .env("TICKTICK_API_BASE", server.url("/open/v1"))
        .env("TICKTICK_V2_BASE", server.url("/api/v2"))
        .env("TICKTICK_V2_SESSION_TOKEN", "")
        .output()
        .unwrap();
    assert!(!out.status.success());
    let err: serde_json::Value = serde_json::from_slice(&out.stderr).unwrap();
    assert!(
        err["error"].as_str().unwrap().contains("v2 session token"),
        "{err}"
    );
    writes.assert_calls(0);
}
