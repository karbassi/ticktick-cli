//! CLI date ranges and account queries for clients that only support tools.

mod common;

use std::collections::BTreeMap;

use common::{ACCESS_TOKEN, McpBuilder, McpClient, SESSION_TOKEN, v1, v2};
use httpmock::prelude::*;
use httpmock::{HttpMockRequest, HttpMockResponse};
use jiff::{Timestamp, tz::TimeZone};
use serde_json::{Value, json};

fn echo_body(req: &HttpMockRequest) -> HttpMockResponse {
    HttpMockResponse::builder()
        .status(200)
        .body(req.body_string())
        .build()
}

fn advertised_default(client: &mut McpClient, tool: &str, field: &str) -> Value {
    let tools = client.list_tools();
    let schema = tools.iter().find(|item| item["name"] == tool).unwrap();
    schema["inputSchema"]["properties"][field]["default"].clone()
}

#[test]
fn completed_limit_matches_the_mode_and_preserves_explicit_values() {
    let server = MockServer::start();
    let [python, cli, custom] = ["100", "50", "7"].map(|limit| {
        server.mock(|when, then| {
            when.method(GET)
                .path(v2("/project/all/completedInAll/"))
                .query_param("limit", limit);
            then.status(200).json_body(json!([]));
        })
    });
    let mut plain = McpBuilder::new(&server).start();
    let mut extended = McpBuilder::new(&server).extended().start();
    for (client, expected, request) in [(&mut plain, 100, python), (&mut extended, 50, cli)] {
        assert_eq!(advertised_default(client, "list_tasks", "limit"), expected);
        client
            .call_tool("list_tasks", json!({"status": "completed"}))
            .ok();
        request.assert();
    }
    extended
        .call_tool("list_tasks", json!({"status": "completed", "limit": "7"}))
        .ok();
    custom.assert();
}

#[test]
fn habit_history_uses_the_utc_window_only_for_the_cli_default() {
    let server = MockServer::start();
    let query = server.mock(|when, then| {
        when.method(POST).path(v2("/habitCheckins/query"));
        then.respond_with(echo_body);
    });
    let local = TimeZone::get("Pacific/Kiritimati").unwrap();
    let builder = || McpBuilder::new(&server).env("TICKTICK_TIMEZONE", "Pacific/Kiritimati");
    let mut plain = builder().start();
    let mut extended = builder().extended().start();
    assert_eq!(
        advertised_default(&mut plain, "habit_log", "after"),
        "today"
    );
    let default = advertised_default(&mut extended, "habit_log", "after");
    assert_eq!(default, "30 days ago");
    let check = |client: &mut McpClient, after: Option<Value>, zone: &TimeZone, days: i64| {
        let mut args = json!({"habits": ["bbbbbbbbbbbbbbbbbbbbbbbb"]});
        if let Some(after) = after {
            args["after"] = after;
        }
        let stamp = || {
            Timestamp::from_second(Timestamp::now().as_second() - days * 86_400)
                .unwrap()
                .to_zoned_datetime(zone.clone())
                .strftime("%Y%m%d")
                .to_string()
        };
        let before = stamp();
        let sent = client.call_tool("habit_log", args).ok().json()["afterStamp"].to_string();
        assert!([before, stamp()].contains(&sent), "{sent}");
    };
    check(&mut plain, None, &local, 0);
    check(&mut extended, None, &TimeZone::UTC, 30);
    check(&mut extended, Some(default), &TimeZone::UTC, 30);
    check(&mut extended, Some(json!("today")), &local, 0);
    query.assert_calls(4);
}

#[test]
fn null_is_not_an_omitted_query_parameter() {
    let server = MockServer::start();
    let api = server.mock(|_, then| {
        then.status(500);
    });
    let mut client = McpBuilder::new(&server).extended().start();
    for (tool, args) in [
        ("list_tasks", json!({"status": "completed", "limit": null})),
        ("habit_log", json!({"habits": ["Read"], "after": null})),
    ] {
        let result = client.call_tool(tool, args);
        assert!(result.is_error);
        assert!(
            result.text.contains("invalid type: null"),
            "{}",
            result.text
        );
    }
    api.assert_calls(0);
}

#[test]
fn events_default_to_seven_days_each_side_of_utc_today() {
    let server = MockServer::start();
    let events = server.mock(|when, then| {
        when.method(POST).path(v2("/calendar/bind/events/all"));
        then.respond_with(echo_body);
    });
    let mut client = McpBuilder::new(&server).extended().start();
    let today = || Timestamp::now().as_second() / 86_400;
    let before = today();
    let range = client.call_tool("query_events", json!({})).ok().json();
    events.assert();
    let begin: Timestamp = range["begin"].as_str().unwrap().parse().unwrap();
    let end: Timestamp = range["end"].as_str().unwrap().parse().unwrap();
    assert_eq!(begin.as_millisecond() % 86_400_000, 0);
    assert_eq!(
        end.as_millisecond() - begin.as_millisecond(),
        14 * 86_400_000
    );
    assert!((before..=today()).contains(&(begin.as_second() / 86_400 + 7)));
}

#[test]
fn focus_defaults_to_both_types_over_the_last_thirty_days() {
    let server = MockServer::start();
    let focus = server.mock(|when, then| {
        when.method(GET)
            .path(v1("/focus"))
            .header("Authorization", format!("Bearer {ACCESS_TOKEN}"));
        then.respond_with(|req| {
            let params: BTreeMap<_, _> = req.query_params().into_iter().collect();
            HttpMockResponse::builder()
                .status(200)
                .body(json!([params]).to_string())
                .build()
        });
    });
    let mut client = McpBuilder::new(&server).extended().start();
    let before = Timestamp::now().as_second();
    let log = client.call_tool("query_focus_log", json!({})).ok().json();
    let after = Timestamp::now().as_second();
    focus.assert_calls(2);
    assert_eq!(log[0]["type"], "0");
    assert_eq!(log[1]["type"], "1");
    assert_eq!(log[0]["from"], log[1]["from"]);
    assert_eq!(log[0]["to"], log[1]["to"]);
    let from: Timestamp = log[0]["from"].as_str().unwrap().parse().unwrap();
    let to: Timestamp = log[0]["to"].as_str().unwrap().parse().unwrap();
    assert!((before..=after).contains(&to.as_second()));
    assert_eq!(to.as_millisecond(), to.as_second() * 1_000);
    assert_eq!(to.as_millisecond() - from.as_millisecond(), 30 * 86_400_000);
}

#[test]
fn calendar_ends_at_supplied_midnight_and_focus_at_next_midnight() {
    let server = MockServer::start();
    let events = server.mock(|when, then| {
        when.method(POST)
            .path(v2("/calendar/bind/events/all"))
            .header("Cookie", format!("t={SESSION_TOKEN}"))
            .json_body(json!({
                "begin": "2028-02-28T00:00:00.000+0000",
                "end": "2028-02-29T00:00:00.000+0000"
            }));
        then.status(200).json_body(json!({"events": []}));
    });
    let focus = server.mock(|when, then| {
        when.method(GET)
            .path(v1("/focus"))
            .query_param("from", "2028-02-28T00:00:00.000+0000")
            .query_param("to", "2028-03-01T00:00:00.000+0000");
        then.status(200).json_body(json!([{"id": "f1"}]));
    });
    let mut client = McpBuilder::new(&server).extended().start();
    let dates = json!({"from_date": "2028-02-28", "to_date": "2028-02-29"});
    client.call_tool("query_events", dates.clone()).ok();
    let log = client.call_tool("query_focus_log", dates).ok().json();
    assert_eq!(log, json!([{"id": "f1"}]));
    events.assert();
    focus.assert_calls(2);
}

#[test]
fn malformed_or_impossible_dates_fail_before_any_request() {
    let server = MockServer::start();
    let api = server.mock(|_, then| {
        then.status(500);
    });
    let mut client = McpBuilder::new(&server).extended().start();
    for (tool, field, value) in [
        ("query_events", "from_date", "2026-02-29"),
        ("query_focus_log", "to_date", "today"),
    ] {
        let error = client.call_tool(tool, json!({(field): value}));
        assert!(error.is_error);
        for message in [field, value, "YYYY-MM-DD"] {
            assert!(error.text.contains(message), "{}", error.text);
        }
    }
    api.assert_calls(0);
}

#[test]
fn profile_fills_only_missing_fields_and_settings_include_web_preferences() {
    let server = MockServer::start();
    let profile = server.mock(|when, then| {
        when.method(GET).path(v2("/user/profile"));
        then.status(200)
            .json_body(json!({"name": "Alex", "points": 3}));
    });
    let status = server.mock(|when, then| {
        when.method(GET).path(v2("/user/status"));
        then.status(200)
            .json_body(json!({"points": 8, "pro": true}));
    });
    let settings = server.mock(|when, then| {
        when.method(GET)
            .path(v2("/user/preferences/settings"))
            .query_param("includeWeb", "true");
        then.status(200).json_body(json!({"web": {"weekStart": 1}}));
    });
    let mut client = McpBuilder::new(&server).extended().start();
    assert_eq!(
        client.call_tool("get_profile", json!({})).ok().json(),
        json!({"name": "Alex", "points": 3, "pro": true})
    );
    client.call_tool("get_settings", json!({})).ok();
    profile.assert();
    status.assert();
    settings.assert();
}

#[test]
fn account_queries_require_a_v2_session() {
    let server = MockServer::start();
    let api = server.mock(|_, then| {
        then.status(500);
    });
    let mut client = McpBuilder::new(&server)
        .extended()
        .env("TICKTICK_V2_SESSION_TOKEN", "")
        .start();
    for tool in ["query_events", "get_profile", "get_settings"] {
        let error = client.call_tool(tool, json!({}));
        assert!(error.is_error);
        assert!(
            error.text.starts_with("v2 session token not set"),
            "{}",
            error.text
        );
    }
    api.assert_calls(0);
}
