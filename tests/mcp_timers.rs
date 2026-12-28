//! Live timer controls use the session token on both the V2 and MS hosts.

mod common;

use common::{McpBuilder, SESSION_TOKEN, v2};
use httpmock::prelude::*;
use serde_json::{Value, json};

const CONTROL: &str = "/ms/focus/batch/focusOp";

fn timer(server: &MockServer, status: Value) -> httpmock::Mock<'_> {
    server.mock(|when, then| {
        when.method(GET)
            .path(v2("/timer"))
            .header("Cookie", format!("t={SESSION_TOKEN}"));
        then.status(200).json_body(status);
    })
}

#[test]
fn start_defaults_to_a_25_minute_pomodoro_without_a_status_lookup() {
    let server = MockServer::start();
    let status = timer(&server, json!({}));
    let start = server.mock(|when, then| {
        when.method(POST)
            .path(CONTROL)
            .header("Cookie", format!("t={SESSION_TOKEN}"))
            .header_exists("x-device")
            .json_body_includes(r#"{"opList":[{"op":"start","type":0,"duration":1500000}]}"#)
            .body_excludes("taskId")
            .is_true(|request| {
                let Ok(body) = serde_json::from_slice::<Value>(request.body().as_ref()) else {
                    return false;
                };
                let op = &body["opList"][0];
                body["lastPoint"].is_number()
                    && op["sid"].as_str().is_some_and(|sid| !sid.is_empty())
                    && op["startTime"]
                        .as_str()
                        .is_some_and(|t| t.ends_with("+0000"))
            });
        then.status(200).json_body(json!({}));
    });
    let mut client = McpBuilder::new(&server).extended().start();
    client.call_tool("focus_start", json!({})).ok();
    status.assert_calls(0);
    start.assert();
}

#[test]
fn start_converts_minutes_to_milliseconds_and_omits_duration_for_a_stopwatch() {
    let server = MockServer::start();
    let pomo = server.mock(|when, then| {
        when.method(POST).path(CONTROL).json_body_includes(
            r#"{"opList":[{"op":"start","type":0,"duration":420000,"taskId":"t1"}]}"#,
        );
        then.status(200).json_body(json!({}));
    });
    let stopwatch = server.mock(|when, then| {
        when.method(POST)
            .path(CONTROL)
            .json_body_includes(r#"{"opList":[{"op":"start","type":1,"taskId":"t2"}]}"#)
            .body_excludes("duration");
        then.status(200).json_body(json!({}));
    });
    let mut client = McpBuilder::new(&server).extended().start();
    client
        .call_tool(
            "focus_start",
            json!({"mode":"pomo","duration_minutes":"7","task_id":"t1"}),
        )
        .ok();
    client
        .call_tool(
            "focus_start",
            json!({"mode":"stopwatch","duration_minutes":7,"task_id":"t2"}),
        )
        .ok();
    pomo.assert();
    stopwatch.assert();
}

#[test]
fn invalid_timer_arguments_do_not_start_a_session() {
    let server = MockServer::start();
    let request = server.mock(|when, then| {
        when.any_request();
        then.status(200).json_body(json!({}));
    });
    let mut client = McpBuilder::new(&server).extended().start();
    for (args, field) in [
        (json!({"mode":"unknown"}), "mode"),
        (json!({"duration_minutes":0}), "duration_minutes"),
        (json!({"duration_minutes":-1}), "duration_minutes"),
        (
            json!({"duration_minutes":4_294_967_296i64}),
            "duration_minutes",
        ),
    ] {
        let res = client.call_tool("focus_start", args);
        assert!(res.is_error && res.text.contains(field), "{}", res.text);
    }
    request.assert_calls(0);
}

#[test]
fn pause_resume_and_stop_target_the_current_session() {
    let server = MockServer::start();
    let status = timer(&server, json!({"sid":"session-2","taskId":"task-3"}));
    let mut client = McpBuilder::new(&server).extended().start();
    for (name, ops, time_field) in [
        (
            "focus_pause",
            json!([{"op":"pause","sid":"session-2"}]),
            "pauseTime",
        ),
        (
            "focus_resume",
            json!([{"op":"resume","sid":"session-2"}]),
            "resumeTime",
        ),
        (
            "focus_stop",
            json!([{"op":"drop","sid":"session-2"},{"op":"exit","sid":"session-2"}]),
            "endTime",
        ),
    ] {
        let control = server.mock(|when, then| {
            when.method(POST)
                .path(CONTROL)
                .header("Cookie", format!("t={SESSION_TOKEN}"))
                .json_body_includes(json!({"opList":ops}).to_string())
                .body_includes(time_field);
            then.status(200).json_body(json!({}));
        });
        client.call_tool(name, json!({})).ok();
        control.assert();
    }
    status.assert_calls(3);
}

#[test]
fn no_active_session_sends_no_control_operation() {
    let server = MockServer::start();
    let status = timer(&server, json!({"sid":null}));
    let write = server.mock(|when, then| {
        when.method(POST);
        then.status(200).json_body(json!({}));
    });
    let mut client = McpBuilder::new(&server).extended().start();
    for name in ["focus_pause", "focus_resume", "focus_stop"] {
        let res = client.call_tool(name, json!({}));
        assert!(
            res.is_error && res.text.contains("no active focus session"),
            "{}",
            res.text
        );
    }
    status.assert_calls(3);
    write.assert_calls(0);
}

#[test]
fn expired_session_on_the_control_host_gives_the_mcp_auth_hint() {
    let server = MockServer::start();
    let control = server.mock(|when, then| {
        when.method(POST).path(CONTROL);
        then.status(401);
    });
    let mut client = McpBuilder::new(&server).extended().start();
    let res = client.call_tool("focus_start", json!({}));
    assert!(
        res.is_error && res.text.contains("TICKTICK_V2_SESSION_TOKEN"),
        "{}",
        res.text
    );
    control.assert();
}
