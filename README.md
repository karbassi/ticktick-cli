# TickTick CLI

A command-line interface for [TickTick](https://ticktick.com) task management, built in Rust. Designed as a JSON-first data API for scripts and LLM agents — all output is structured JSON on stdout, errors are JSON on stderr.

## Features

- **JSON-first** — every command outputs structured JSON, no flags needed
- OAuth authentication flow with automatic token refresh
- Inbox support: use `inbox` as a project name in any task command
- Smart project name resolution (case-insensitive, partial match, "Did you mean?" suggestions)
- Full task management: create, edit, complete, delete, move with bulk operations
- Task details: content, description, tags, checklist items, reminders, recurrence
- Timeblocking: start/due dates, durations, all-day events, local timezone with account mismatch detection
- Project options: color, view mode (list/kanban/timeline), kind (task/note), folders, archive/unarchive
- Folder moves are read back after saving, so a change TickTick didn't apply is an error, not a silent success
- Shell completions (bash, zsh, fish)

## Installation

### Homebrew

```bash
brew install karbassi/tap/ticktick
```

### From source

```bash
git clone https://github.com/karbassi/ticktick-cli.git
cd ticktick-cli
cargo build --release
```

The binary will be at `target/release/ticktick-cli`.

## Setup

### 1. Create a TickTick App

1. Go to [TickTick Developer Center](https://developer.ticktick.com/manage)
2. Create a new app
3. Set the redirect URI to `http://127.0.0.1:8080/callback` (or your preferred port)
4. Note your Client ID and Client Secret

### 2. Configure credentials

Set environment variables directly:

```bash
export TICKTICK_CLIENT_ID=your_client_id
export TICKTICK_CLIENT_SECRET=your_client_secret
export TICKTICK_OAUTH_PORT=8080  # optional, defaults to 8080
```

Or create a `.env` file (each environment variable takes precedence over the same key in `.env`). The CLI checks these locations in order:

1. `./.env` (current directory)
2. `$XDG_CONFIG_HOME/ticktick-cli/.env` (or `~/.config/ticktick-cli/.env`)

```bash
TICKTICK_CLIENT_ID=your_client_id
TICKTICK_CLIENT_SECRET=your_client_secret
```

### 3. Authenticate

```bash
ticktick-cli login
```

This will open a URL in your terminal. Copy it to your browser, authorize the app, and the CLI will capture the callback automatically.

## Usage

```
ticktick-cli <COMMAND> [OPTIONS]
```

### Commands

| Command | Aliases | Description |
|---------|---------|-------------|
| `login` | | Authenticate with TickTick |
| `logout` | | Remove stored credentials |
| `task list [project]` | | List all tasks, optionally filtered by project |
| `task get <project> <task_id>` | | Get task details |
| `task add <titles...> [-p project]` | `task new` | Create one or more tasks |
| `task edit <project> <task_ids...>` | `task update` | Edit one or more tasks |
| `task complete <project> <task_ids...>` | `task done` | Mark one or more tasks as complete (several IDs are batched, 50 per request) |
| `task delete <project> <task_ids...>` | `task rm` | Delete one or more tasks |
| `task move <project> <task_ids...> --to <dest>` | `task mv` | Move one or more tasks to a different project |
| `task assign <project> <task_id> --assignee <username>` | | Assign a task to a project member (shared projects only) |
| `task unassign <project> <task_id>` | | Remove a task's assignee |
| `project list [--archived]` | | List all projects (`--archived`: only archived) |
| `project get <name>` | | Get project details by name or ID |
| `project members <project>` | | List project members (usernames for `task assign`) |
| `project add <name>` | | Create a new project |
| `project edit <project>` | | Edit a project |
| `project archive <projects...>` | | Archive projects |
| `project unarchive <projects...>` | | Unarchive projects |
| `project delete <project>` | `project rm` | Delete a project |
| `project column list <project>` | | List a project's kanban columns |
| `project column add <project> --name <name>` | | Create a kanban column |
| `project column edit <project> <column>` | | Rename, reorder, or recolor a column (no delete: the API has none) |
| `task list --completed [--limit]` | | List completed tasks (v2) |
| `task subtask <project> <parent> <ids...>` | | Set tasks as subtasks |
| `task unparent <project> <ids...>` | | Remove subtask relationships |
| `task trash` | | List tasks in trash |
| `task search <query>` | | Keyword search (server-side); `--project --tag --status --due-from --due-to` |
| `task filter` | | Filter by `--project --start-date --end-date --priority --tag --status --kind` (server-side) |

| `task comment list <project> <task_id>` | `task comment ls` | List a task's comments |
| `task comment add <project> <task_id> <text>` | | Add a comment to a task |
| `task comment delete <project> <task_id> <comment_id>` | `task comment rm` | Delete a task comment |

| `countdown list` | | List countdowns (read-only; the API has no writes) |
| `tag list` | | List all tags |
| `tag add <names...>` | | Create tags |
| `tag delete <names...>` | `tag rm` | Delete tags |
| `tag rename <old> <new>` | | Rename a tag |
| `tag edit <name>` | | Update tag properties |
| `tag merge <source> <target>` | | Merge two tags |
| `folder list` | | List project folders |
| `folder add <name>` | | Create a folder |
| `folder delete <names...>` | `folder rm` | Delete folders |
| `folder rename <folder> --name <new>` | | Rename a folder |
| `filter list` | | List saved filters |
| `filter add <name> --rule <json>` | | Create a filter |
| `filter edit <filter>` | | Update a filter |
| `filter delete <names...>` | `filter rm` | Delete filters |
| `habit list` | | List all habits |
| `habit add <name>` | | Create a habit |
| `habit delete <names...>` | `habit rm` | Delete habits |
| `habit edit <habit>` | | Update a habit |
| `habit checkin <habit>` | | Record a check-in |
| `habit log <habits...>` | | Query check-in history |
| `habit archive <habits...>` | | Archive habits |
| `habit unarchive <habits...>` | | Unarchive habits |
| `habit section list/add/delete/rename` | | Manage habit sections |
| `calendar list` | | List calendar accounts |
| `calendar events [--from] [--to]` | | Query calendar events |
| `focus status` | | Show focus timer state |
| `focus stats` | | Show focus statistics |
| `focus log [--from] [--to]` | | Show focus session history |
| `focus timeline` | | Show focus timeline |
| `focus start [--task] [--mode] [--duration]` | | Start a focus session |
| `focus pause` / `resume` / `stop` | | Control focus session |
| `profile` | | Show user profile |
| `settings` | | Show user settings |
| `sync` | | Dump full account state |
| `mcp` | | Run an MCP server (see [MCP server](#mcp-server)) |
| `init [--local]` | | Generate `.env` template |
| `usage` | | Print concise help for all commands |
| `completions <shell>` | | Generate shell completions |

All five task mutation commands (`add`, `edit`, `complete`, `delete`, `move`) accept multiple positional arguments and a `--stdin` flag to read items from a pipe (one per line).

#### Task flags

| Flag | Commands | Description |
|------|----------|-------------|
| `-p`, `--project` | `add` | Target project |
| `-d`, `--due` | `add`, `edit` | Due date (`YYYY-MM-DD`, `YYYY-MM-DDTHH:MM`, `today`, `tomorrow`) |
| `-s`, `--start` | `add`, `edit` | Start date/time |
| `--duration` | `add`, `edit` | Duration (e.g. `1h`, `30m`, `1h30m`). Computes due = start + duration |
| `--all-day` | `add`, `edit` | Force all-day event |
| `--timezone`, `--tz` | `add`, `edit` | IANA timezone override (e.g. `America/New_York`) |
| `-P`, `--priority` | `add`, `edit` | Priority: `none`, `low`, `medium`, `high` |
| `-t`, `--to` | `move` | Destination project |
| `-t`, `--title` | `edit` | New title (single task only) |
| `--content` | `add`, `edit` | Task content/notes |
| `--desc` | `add`, `edit` | Task description |
| `--tag` | `add`, `edit` | Tag (repeatable) |
| `--item` | `add`, `edit` | Checklist item (repeatable) |
| `--reminder` | `add`, `edit` | Reminder trigger (repeatable, e.g. `TRIGGER:PT0S`). `add` with a date and no `--reminder` defaults to `TRIGGER:PT0S` (timed) or `TRIGGER:P0DT9H0M0S` (all-day) |
| `--no-reminder` | `add` | Skip the default reminder |
| `--repeat` | `add`, `edit` | Recurrence rule (e.g. `RRULE:FREQ=DAILY;INTERVAL=1`) |
| `--clear-due` | `edit` | Remove due date |
| `--clear-start` | `edit` | Remove start date |
| `--clear-content` | `edit` | Remove content |
| `--clear-desc` | `edit` | Remove description |
| `--clear-tags` | `edit` | Remove all tags |
| `--clear-reminders` | `edit` | Remove all reminders |
| `--clear-repeat` | `edit` | Remove recurrence |
| `-n`, `--dry-run` | `add` | Preview request body without creating |

#### Project flags

| Flag | Commands | Description |
|------|----------|-------------|
| `-n`, `--name` | `edit` | New project name |
| `--color` | `add`, `edit` | Project color (hex, e.g. `#FF0000`) |
| `--view-mode` | `add`, `edit` | View mode: `list`, `kanban`, `timeline` |
| `--kind` | `add`, `edit` | Project kind: `TASK`, `NOTE` |
| `--folder` | `add`, `edit` | Assign project to a folder (`--folder none` to remove) |

`task add --column <name>` (with `--project`) and `task edit --column <name>` put a task in a kanban column; names resolve within the project.

**Note:** Project can be specified by name (case-insensitive, partial match supported), ID, or `inbox` for the inbox project.

Run `ticktick-cli --help` for a list of commands, or `ticktick-cli <command> --help` for detailed usage and examples.

### Global flags

| Flag | Description |
|------|-------------|
| `-v`, `--verbose` | Increase verbosity (debug logging to stderr) |

### Examples

```bash
# List all projects (JSON array to stdout)
ticktick-cli project list

# Pipe through jq
ticktick-cli project list | jq '.[].name'

# List tasks in a project (by name)
ticktick-cli task list Work
ticktick-cli task list Personal

# List inbox tasks
ticktick-cli task list inbox

# Create a task (goes to inbox)
ticktick-cli task add "Buy groceries"

# Create a task in a specific project
ticktick-cli task add "Review PR" -p Work

# Create multiple tasks at once
ticktick-cli task add "Task 1" "Task 2" "Task 3" -p Work

# Create a task with due date
ticktick-cli task add "Submit report" --due 2026-03-01
ticktick-cli task add "Call dentist" -d tomorrow

# Timeblocking: start + duration
ticktick-cli task add "Focus block" --start 2026-02-16T14:00 --duration 2h

# Tags, content, and checklist items
ticktick-cli task add "Sprint planning" --tag work --tag urgent \
  --content "Quarterly review" --item "Review backlog" --item "Set priorities"

# Recurring task with reminder
ticktick-cli task add "Daily standup" \
  --repeat "RRULE:FREQ=DAILY;INTERVAL=1" --reminder "TRIGGER:PT0S"

# Edit a task
ticktick-cli task edit Personal abc123 --due tomorrow --priority high
ticktick-cli task edit Personal abc123 --clear-tags

# Preview a task without creating it
ticktick-cli task add --dry-run "Test task"

# Create a project with options
ticktick-cli project add "Sprint Board" --color "#FF0000" --view-mode kanban --kind TASK

# Complete a task
ticktick-cli task complete Work abc123def456
ticktick-cli task done Work abc123def456    # alias

# Complete an inbox task
ticktick-cli task complete inbox abc123def456

# Complete multiple tasks
ticktick-cli task complete Personal id1 id2 id3

# Move a task to another project
ticktick-cli task move inbox abc123 --to Work
ticktick-cli task mv inbox abc123 -t Work     # alias

# Delete a task
ticktick-cli task delete Personal abc123def456
ticktick-cli task rm Personal abc123def456    # alias

# Bulk operations via stdin (pipe-friendly)
ticktick-cli task list Work | jq -r '.[].id' | ticktick-cli task complete Work --stdin
ticktick-cli task list Work | jq -r '.[].id' | ticktick-cli task delete Work --stdin --force
echo -e "Task A\nTask B" | ticktick-cli task add --stdin -p Work

# Concise help for all commands
ticktick-cli usage
```

### Output format

All data commands emit JSON on stdout. Errors emit JSON on stderr:

```bash
# Success: JSON on stdout
ticktick-cli project list
# [{"id": "...", "name": "Personal", ...}, ...]

# Error: JSON on stderr, non-zero exit
ticktick-cli project list
# {"error":"not authenticated\n\n  hint: Run 'ticktick-cli login' to authenticate"}
```

**Bulk operations:** A single item outputs the same JSON as before (backward compatible). Multiple items output a JSON array of result objects:

```json
[
  { "id": "abc", "status": "ok", "data": { ... } },
  { "id": "def", "status": "error", "error": "not found" }
]
```

Exit code is 0 if all operations succeed, 1 if any fail.

Interactive messages (login prompts, delete confirmations) go to stderr as plain text and won't interfere with piped JSON.

### Timezone handling

All datetime values (`--due`, `--start`) use your **local system timezone** by default. When you type `--start 2026-03-15T14:00`, it means 2pm in your local time, not UTC.

- **Local timezone** is detected from `TZ` env var or `/etc/localtime`
- **Account timezone** is learned from the first task create/edit response and stored in config
- **Mismatch prompt**: if your local timezone differs from your TickTick account timezone (e.g. you're traveling), the CLI asks which to use:
  ```
  Local timezone (America/New_York) differs from TickTick account (America/Chicago).
  Use which timezone? [l]ocal / [a]ccount (default: local):
  ```
- **Non-interactive mode** (pipes, CI) defaults to local without prompting
- **`--tz`** overrides both the UTC offset and the TickTick display timezone

### v2 API authentication

Some commands (tag merge, habits, filters, focus timer/stats, calendar, completed tasks, removing a project from its folder) use TickTick's internal v2 API which requires a session token:

1. Log in at [ticktick.com](https://ticktick.com) in your browser
2. Open DevTools → Network tab
3. Click any request to `api.ticktick.com`
4. Copy the `t=...` value from the `Cookie` header
5. Add it to your config:

```json
// ~/.config/ticktick-cli/config.json
{
  "v2_session_token": "paste-token-here"
}
```

When the token expires, you'll see a "v2 session expired" error with instructions to refresh it.

`TICKTICK_V2_SESSION_TOKEN` in the environment takes precedence over `v2_session_token` in config.json. When the access token itself comes from the environment or `.env`, config.json's cookie is never used.

## MCP server

`ticktick-cli mcp` runs a [Model Context Protocol](https://modelcontextprotocol.io) server. It is a drop-in replacement for the Python `ticktick-mcp` server: tool names, parameter names and types are the same, so clients that call `mcp__ticktick__<tool>` keep working. It also serves the resources `ticktick://projects`, `ticktick://tags`, `ticktick://settings` and `ticktick://profile`.

Auth comes from the environment, so no config file is needed: `TICKTICK_ACCESS_TOKEN` (or a stored `login`) for the Open API, and `TICKTICK_V2_SESSION_TOKEN` for tools that use the v2 API. To refresh an expired env access token, also set `TICKTICK_REFRESH_TOKEN`, `TICKTICK_CLIENT_ID` and `TICKTICK_CLIENT_SECRET`; the refreshed token is kept in memory for the life of the server. An env access token never uses config.json's tokens, v2 cookie or account timezone; its inbox ID is cached in config.json under a fingerprint of the token.

Dates without a `timezone` use `TICKTICK_TIMEZONE` (IANA name) if set, else the system zone.

### CLI extensions

Use `ticktick-cli mcp --extended` (or `"args": ["mcp", "--extended"]` in a client) to opt in on either transport. Plain `mcp` keeps the Python tool contract. Restart the client after switching modes so it refreshes its tools.

| Tool | Additional behavior with `--extended` |
| --- | --- |
| `add_task` | Set `dry_run: true` to preview the request with `dryRun: true`. Project and column names can trigger lookups. An uncached inbox stays `inbox` and its column stays unresolved, avoiding the temporary inbox probe. |
| `add_tasks`, `edit_tasks` | Pass `tasks` containing individual `add_task` or `edit_task` inputs. To preview a batch of creates, set `dry_run: true` on every item. |
| `move_tasks` | Pass `moves` containing `task_id`, `from_project` and `to_project` per item. One request moves all tasks. Use `fetch_tasks: true` to also read each destination like the CLI. A failed read returns the task and destination IDs. |
| `delete_tasks`, `set_subtasks`, `unparent_tasks` | Pass `project` and `task_ids`. Setting parents also requires `parent_id`. A deleted task can still be returned by ID. Check the active list or `list_trash` to confirm removal. |

Batch creates, edits, deletes and parent changes return ordered results with `id` (the input title for creates), `status`, and `data` or `error`. If any item fails, the tool reports an error with the full results. Check those results before retrying. Successful writes are kept.

### stdio (default)

For an MCP client config such as Claude Code's `.mcp.json`:

```json
{
  "mcpServers": {
    "ticktick": {
      "command": "ticktick-cli",
      "args": ["mcp"],
      "env": {
        "TICKTICK_ACCESS_TOKEN": "...",
        "TICKTICK_V2_SESSION_TOKEN": "..."
      }
    }
  }
}
```

Only protocol messages are written to stdout; logs go to stderr.

### Streamable HTTP

```bash
ticktick-cli mcp --http                      # http://127.0.0.1:8502/mcp
ticktick-cli mcp --http --host localhost --port 9000
```

```json
{
  "mcpServers": {
    "ticktick": { "type": "http", "url": "http://127.0.0.1:8502/mcp" }
  }
}
```

The HTTP endpoint has no auth: anyone who can reach it acts with your TickTick tokens. It therefore only binds loopback (`127.0.0.1`, `localhost`, `::1`) and refuses any other `--host`. For remote use, put an authenticating reverse proxy in front.

Against DNS rebinding, requests must carry a loopback `Host`, and an `Origin`, if sent, must be loopback too (ports ignored). Allow more with JSON arrays in the same variables FastMCP uses, with the same rules (ports ignored, `*` globs), for example when a proxy forwards `Host: mcp.example.com`:

```bash
FASTMCP_HTTP_ALLOWED_HOSTS='["mcp.example.com"]'
FASTMCP_HTTP_ALLOWED_ORIGINS='["https://mcp.example.com"]'
```

Environment fallbacks (flags win): `TICKTICK_MCP_TRANSPORT=stdio|http`, `TICKTICK_MCP_HOST` (default `127.0.0.1`), `TICKTICK_MCP_PORT` (default `8502`). Idle sessions expire after `TICKTICK_MCP_SESSION_TIMEOUT` seconds (default 1800). On SIGTERM or SIGINT, in-flight calls get up to 5s to finish; a second signal exits at once.

## Configuration

Credentials are stored in `$XDG_CONFIG_HOME/ticktick-cli/config.json` (defaults to `~/.config/ticktick-cli/config.json`) after authentication.

You can also set `TICKTICK_ACCESS_TOKEN` as an environment variable or in your `.env` file to skip the OAuth flow. It wins over config.json and needs no client ID or secret. To let it refresh, also set `TICKTICK_REFRESH_TOKEN` (plus the client ID and secret) the same way.

For testing against a mock server, the API endpoints can be overridden with `TICKTICK_API_BASE` (default `https://api.ticktick.com/open/v1`), `TICKTICK_V2_BASE` (default `https://api.ticktick.com/api/v2`), `TICKTICK_MS_BASE` (default `https://ms.ticktick.com`) and `TICKTICK_OAUTH_TOKEN_URL` (default `https://ticktick.com/oauth/token`).

## Development

### Running tests

Tests hit the real TickTick API and require valid credentials in `.env`:

```bash
# Run all API tests
cargo test -- --ignored --test-threads=1
```

### Building

```bash
cargo build          # Debug build
cargo build --release # Release build
```

## API Coverage

### v1 Open API (OAuth)

Full coverage of the [TickTick OpenAPI specification](https://developer.ticktick.com/docs/openapi.md):

| Area | Create | Read | Update | Delete |
|------|--------|------|--------|--------|
| **Tasks** | `task add` | `task list`, `task get` | `task edit` | `task delete` |
| **Projects** | `project add` | `project list`, `project get` | `project edit`, `project archive`, `project unarchive` | `project delete` |
| **Completion** | `task complete` | — | — | — |
| **Move** | — | — | `task move` | — |
| **Subtasks** | — | — | `task subtask`, `task unparent` | — |
| **Comments** | `task comment add` | `task comment list` | — | `task comment delete` |

| **Assignment** | — | `project members` | `task assign`, `task unassign` | — |
| **Tags** | `tag add` | `tag list` | `tag edit`, `tag rename` | `tag delete` |
| **Columns** | `project column add` | `project column list` | `project column edit` | — |
| **Folders** | `folder add` | `folder list` | `folder rename` | `folder delete` |
| **Habit Sections** | — | `habit section list` | — | — |
| **Focus** | — | `focus log` | — | — |

### v2 Internal API (session token)

| Area | Create | Read | Update | Delete |
|------|--------|------|--------|--------|
| **Tags** | — | — | `tag merge` | — |
| **Filters** | `filter add` | `filter list` | `filter edit` | `filter delete` |
| **Habits** | `habit add` | `habit list`, `habit log` | `habit edit`, `habit checkin`, `habit archive`, `habit unarchive` | `habit delete` |
| **Habit Sections** | `habit section add` | — | `habit section rename` | `habit section delete` |
| **Focus** | `focus start` | `focus status`, `focus stats`, `focus timeline` | `focus pause`, `focus resume`, `focus stop` | — |
| **Calendar** | — | `calendar list`, `calendar events` | — | — |
| **Task Ops** | — | `task list --completed`, `task trash` | — | — |
| **Account** | — | `profile`, `settings`, `sync` | — | — |

### Known Limitations

See [LIMITATIONS.md](LIMITATIONS.md) for features not yet implemented, with links to tracking issues.

## License

MIT
