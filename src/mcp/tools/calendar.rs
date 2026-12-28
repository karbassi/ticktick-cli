//! Python `tools/calendar.py`; its `sync_account` is in `sync.rs`.

use jiff::{Span, Timestamp, tz::TimeZone};
use rmcp::handler::server::wrapper::Parameters;
use rmcp::{tool, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::mcp::TickTickServer;
use crate::mcp::util::{self, ToolResult, run};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListEventsParams {
    /// Start datetime in ISO format (e.g. "2026-02-11T00:00:00.000+0000").
    pub begin: String,
    /// End datetime in ISO format (e.g. "2026-02-18T23:59:59.999+0000").
    pub end: String,
}

#[tool_router(router = calendar_router, vis = "pub(crate)")]
impl TickTickServer {
    #[tool(
        description = "List third-party calendar accounts connected to TickTick.\n\nReturns connected calendar accounts (Google Calendar, Outlook, etc.) with their sync status. Requires v2 session token.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_calendars(&self) -> ToolResult {
        run(|| util::v2_get("/calendar/third/accounts")).await
    }

    #[tool(
        description = "Query calendar events for a date range.\n\nReturns events from all connected calendars within the specified date range.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_events(&self, Parameters(p): Parameters<ListEventsParams>) -> ToolResult {
        // Python returns [] on any error; reporting it is deliberate.
        run(move || events(p.begin, p.end)).await
    }
}

#[tool_router(router = calendar_query_router, vis = "pub(crate)")]
impl TickTickServer {
    #[tool(
        description = "Query calendar events between UTC midnights. The start defaults to seven days before today and the end to seven days after today. Requires a v2 session token.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn query_events(&self, Parameters(p): Parameters<super::QueryDates>) -> ToolResult {
        run(move || {
            let (from, to) = p.parse()?;
            let today = Timestamp::now().to_zoned_datetime(TimeZone::UTC).date();
            let week = Span::new().days(7);
            let start = from.unwrap_or(today - week);
            let end = to.unwrap_or(today + week);
            events(
                format!("{start}T00:00:00.000+0000"),
                format!("{end}T00:00:00.000+0000"),
            )
        })
        .await
    }
}

fn events(begin: String, end: String) -> Result<Value, String> {
    util::v2_post(
        "/calendar/bind/events/all",
        &json!({ "begin": begin, "end": end }),
    )
}
