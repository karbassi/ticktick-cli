# MCP server (`ticktick-cli mcp`)

A drop-in replacement for the Python `ticktick-mcp` server (FastMCP). Callers use tools as `mcp__ticktick__<name>` with the Python parameter names, so names, parameter names, required sets and JSON types must match `tests/fixtures/mcp-contract.json` exactly. Descriptions may be reworded.

## CLI extensions

Keep the Python fixture unchanged for CLI-only features. Mark optional extension fields with `#[schemars(extend("x-cli" = true))]` and give them a serde default that preserves the original behavior. Default mode removes them from the advertised schema and rejects direct calls that supply them. Register additional tool routers only in extended mode. Test both the opt-in path with `McpBuilder::new(&server).extended().start()` and the default contract.

## Layout

- `mod.rs`: `TickTickServer`, the `ServerHandler` (tools via `#[tool_handler]`, plus the four resources), and the stdio and streamable-HTTP transports.

- `util.rs`: shared helpers. Use these instead of re-deriving:

  - `run(move || -> Result<impl Into<Output>, String>)` runs a blocking body on the blocking pool. `Ok(Value)` becomes compact JSON text, `Ok(String)` becomes plain text, and `Err(msg)` or a panic becomes an `isError: true` result. Every tool returns `ToolResult`. Once the request is cancelled, the raw JSON helpers below return `Err("cancelled")` instead of sending, so multi-request tools stop between requests.

  - Raw JSON API: `v1_get/v1_post/v1_post_empty/v1_put/v1_delete/v1_delete_json`, `v2_get/v2_post/v2_put`, `as_list`. They return the API's JSON untouched, like Python. Don't call the typed `api::*` functions that return structs: they drop fields.

  - Resolution like Python `resolve.py`: `resolve_project_id` (handles "inbox"), `resolve_project_ids` (several names, one `/project` fetch), `resolve_column_id`, `resolve_folder_id` (returns etag), the generic `resolve_name` / `resolve_name_with_etag` over `[Value]` with `id`/`name`/`etag` keys, and `resolve_all` (several names, one lazy list fetch, skipped for IDs when no etag is needed).

  - Dates like `dates.py`: `parse_datetime_in`, `parse_duration`, `zone(timezone)` (the caller's `timezone`, else `TICKTICK_TIMEZONE`, else system), `api_date(input, &zone)`, and `canonical_timezone` (rejects unknown names and paths). Also `priority_value` and `nonempty`.

- `coerce.rs`: before dispatch, `call_tool` coerces arguments against the tool's input schema the way FastMCP's lax pydantic did (`"5"` and `25.0` to an int, `"1.5"` to a float, `"yes"` or `1` to a bool, `true` to a number). Param structs need no per-field `deserialize_with`.

- `tools/<module>.rs`: one file per Python `tools/<module>.py`, each with its own router. `tools/mod.rs` adds the routers together.

## Adding a tool

`sync_account` lives in `sync.rs`, not `calendar.rs`. A duplicate route would silently replace it.

1. Add it to the module's file, following the shape of `tags.rs`:

   ```rust
   #[derive(Debug, Deserialize, JsonSchema)]
   #[serde(deny_unknown_fields)]
   pub struct FooParams {
       /// Doc comment = parameter description.
       pub project: String,              // required
       #[serde(default)]
       pub name: Option<String>,         // optional, nullable (Python `str | None = None`)
       #[serde(default)]
       pub force: bool,                  // optional non-null (Python `bool = False`)
       #[serde(default = "default_limit")]
       pub limit: i64,                   // optional with a default (Python `int = 100`)
   }

   #[tool_router(router = <module>_router, vis = "pub(crate)")]
   impl TickTickServer {
       #[tool(description = "...", annotations(read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false))]
       async fn foo(&self, Parameters(p): Parameters<FooParams>) -> ToolResult {
           run(move || { let pid = resolve_project_id(&p.project)?; util::v1_get(&format!("/project/{pid}/foo")) }).await
       }
   }
   ```

   Every non-`Option` field with a Python default needs `#[serde(default...)]`, or it becomes required. Use `i64` for `int`, `f64` for `float`, `Vec<String>` for `list[str]`. Copy the annotations from the Python decorator. A tool with no parameters takes only `&self`.

2. For a new module, add `mod <module>;` to `tools/mod.rs` and `+ TickTickServer::<module>_router()` to `router()`.

3. Add the tool to `tests/fixtures/mcp-contract.json`. `cargo test --test mcp_contract` fails on any name, parameter, required or type mismatch, and on a fixture tool that isn't registered.

4. Add end-to-end tests in `tests/mcp_<module>.rs` with `mod common;`, for logic only (see `CODING_STANDARDS.md`). `common::McpBuilder::new(&server).start()` spawns the server against an httpmock `MockServer` (v1 at `/open/v1`, v2 at `/api/v2`, ms at `/ms`, `TZ=America/Chicago`, isolated config). `call_tool(name, args)` returns `ToolCall { is_error, text }`. Assert exact request bodies with `json_body` and `mock.assert()`. Port cases from the Python suite (`ticktick-mcp/tests/test_tools/test_<module>.py`).

5. Match Python messages and output exactly: confirmation strings, error texts, and which fields are sent only when passed. `make check` must pass.
