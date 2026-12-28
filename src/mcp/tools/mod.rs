//! One module per Python `tools/<module>.py`. See `src/mcp/README.md`.

mod calendar;
mod columns;
mod comments;
mod countdowns;
mod filters;
mod focus;
mod folders;
mod habits;
mod projects;
mod search;
mod sync;
mod tags;
mod tasks;

use std::sync::Arc;

use jiff::{Span, Timestamp, civil::Date, tz::TimeZone};
use rmcp::handler::server::router::tool::ToolRouter;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value};

use super::TickTickServer;

/// FastMCP's `outputSchema` per tool, generated from the Python return
/// annotations. Clients that cached the Python tool list expect it, and a
/// tool with one must return `structuredContent` (see `structured`).
const OUTPUT_SCHEMAS: &str = include_str!("../output_schemas.json");

pub fn output_schemas() -> Map<String, Value> {
    serde_json::from_str(OUTPUT_SCHEMAS).expect("output_schemas.json is a JSON object")
}

const CLI_COMPLETED_LIMIT: i64 = 50;
const CLI_HABIT_AFTER: &str = "30 days ago";

/// Apply CLI defaults before Serde fills in Python defaults. Clients may
/// echo the relative date from tools/list even after the UTC date changes.
pub(super) fn apply_query_defaults(name: &str, args: &mut Map<String, Value>) {
    match name {
        "list_tasks" => {
            args.entry("limit").or_insert(CLI_COMPLETED_LIMIT.into());
        }
        "habit_log"
            if args
                .get("after")
                .is_none_or(|value| value == CLI_HABIT_AFTER) =>
        {
            let today = Timestamp::now().to_zoned_datetime(TimeZone::UTC).date();
            args.insert(
                "after".into(),
                (today - Span::new().days(30)).to_string().into(),
            );
        }
        _ => {}
    }
}

pub fn router(extended: bool) -> ToolRouter<TickTickServer> {
    let mut router = routes();
    if extended {
        router += TickTickServer::calendar_query_router()
            + TickTickServer::focus_query_router()
            + TickTickServer::account_router();

        let tasks = router.map.get_mut("list_tasks").expect("list_tasks route");
        Arc::make_mut(&mut tasks.attr.input_schema)["properties"]["limit"]["default"] =
            CLI_COMPLETED_LIMIT.into();
        let habits = router.map.get_mut("habit_log").expect("habit_log route");
        let after = &mut Arc::make_mut(&mut habits.attr.input_schema)["properties"]["after"];
        after["default"] = CLI_HABIT_AFTER.into();
        after["description"] = format!(
            "Return check-ins after '{CLI_HABIT_AFTER}' (UTC), 'today', 'yesterday', or YYYY-MM-DD."
        )
        .into();
    } else {
        for route in router.map.values_mut() {
            let schema = Arc::make_mut(&mut route.attr.input_schema);
            if let Some(props) = schema.get_mut("properties").and_then(Value::as_object_mut) {
                props.retain(|_, prop| prop.get("x-cli").is_none());
            }
        }
    }
    for (name, schema) in output_schemas() {
        let Value::Object(schema) = schema else {
            panic!("output schema for {name} is not an object");
        };
        let route = router
            .map
            .get_mut(name.as_str())
            .unwrap_or_else(|| panic!("output schema for unknown tool {name}"));
        route.attr.output_schema = Some(Arc::new(schema));
    }
    router
}

/// The `structuredContent` FastMCP sends for a successful call: the JSON
/// value itself for an object schema, or `{"result": value}` when the
/// schema is marked `x-fastmcp-wrap-result` (lists and strings). `None`
/// when the text doesn't fit the schema.
pub fn structured(schema: &Map<String, Value>, text: &str) -> Option<Value> {
    if schema.get("x-fastmcp-wrap-result") == Some(&Value::Bool(true)) {
        let result = &schema["properties"]["result"];
        let value = if result["type"] == "string" {
            Value::String(text.to_string())
        } else {
            let v: Value = serde_json::from_str(text).ok()?;
            if result["type"] == "array" && !v.is_array() {
                return None;
            }
            v
        };
        return Some(serde_json::json!({ "result": value }));
    }
    let v: Value = serde_json::from_str(text).ok()?;
    v.is_object().then_some(v)
}

fn routes() -> ToolRouter<TickTickServer> {
    TickTickServer::tasks_router()
        + TickTickServer::projects_router()
        + TickTickServer::tags_router()
        + TickTickServer::sync_router()
        + TickTickServer::calendar_router()
        + TickTickServer::columns_router()
        + TickTickServer::comments_router()
        + TickTickServer::countdowns_router()
        + TickTickServer::filters_router()
        + TickTickServer::focus_router()
        + TickTickServer::folders_router()
        + TickTickServer::habits_router()
        + TickTickServer::search_router()
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct QueryDates {
    /// Start date in UTC (YYYY-MM-DD).
    #[serde(default)]
    from_date: Option<String>,
    /// End date in UTC (YYYY-MM-DD).
    #[serde(default)]
    to_date: Option<String>,
}

impl QueryDates {
    fn parse(self) -> Result<(Option<Date>, Option<Date>), String> {
        let date = |field: &str, value: String| {
            focus::parse_date(&value)
                .and_then(Result::ok)
                .ok_or_else(|| format!("Invalid {field} '{value}': expected YYYY-MM-DD"))
        };
        Ok((
            self.from_date.map(|s| date("from_date", s)).transpose()?,
            self.to_date.map(|s| date("to_date", s)).transpose()?,
        ))
    }
}
