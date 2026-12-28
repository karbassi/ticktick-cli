use std::collections::HashSet;

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{tool, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{AddTaskParams, EditTaskParams, MoveTaskParams, add_task, edit_task, update_parent};
use crate::api::task::TaskMove;
use crate::mcp::TickTickServer;
use crate::mcp::util::{self, ToolResult, resolve_project_id, resolve_project_ids, run};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddTasksParams {
    /// One add_task input per task. Use dry_run on every entry or on none.
    pub tasks: Vec<AddTaskParams>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EditTasksParams {
    /// One edit_task input per task, with independent fields and projects.
    pub tasks: Vec<EditTaskParams>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MoveTasksParams {
    /// One source and destination per task.
    pub moves: Vec<MoveTaskParams>,
    /// Fetch each task from its destination after moving it, as the CLI does.
    /// Off by default so a batch of IDs uses only one request.
    #[serde(default)]
    pub fetch_tasks: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskIdsParams {
    /// Project name or ID shared by the tasks.
    pub project: String,
    /// Distinct task IDs.
    pub task_ids: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetSubtasksParams {
    /// Project name or ID shared by the parent and children.
    pub project: String,
    /// Parent task ID.
    pub parent_id: String,
    /// Distinct child task IDs.
    pub task_ids: Vec<String>,
}

fn check_ids<'a>(ids: impl Iterator<Item = &'a str>) -> Result<(), String> {
    let mut seen = HashSet::new();
    for id in ids {
        if id.is_empty()
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err(format!(
                "invalid task_id '{id}'; expected a task ID, not a path"
            ));
        }
        if !seen.insert(id) {
            return Err(format!("duplicate task_id '{id}'; supply each ID once"));
        }
    }
    if seen.is_empty() {
        return Err("provide at least one task ID".to_string());
    }
    Ok(())
}

/// Report partial success even when the MCP error flag is set. Replaying a
/// successful create would duplicate the task.
fn per_task<T>(
    tasks: Vec<T>,
    label: impl Fn(&T) -> &str,
    op: impl Fn(T) -> Result<Value, String>,
) -> Result<Value, String> {
    let mut results = Vec::with_capacity(tasks.len());
    let mut failed = false;
    for task in tasks {
        let id = label(&task).to_string();
        results.push(match op(task) {
            Ok(data) => json!({"id":id, "status":"ok", "data":data}),
            Err(error) => {
                failed = true;
                json!({"id":id, "status":"error", "error":error})
            }
        });
    }
    let results = Value::Array(results);
    if failed {
        Err(results.to_string())
    } else {
        Ok(results)
    }
}

fn move_tasks(p: MoveTasksParams) -> Result<Value, String> {
    let moves = p.moves;
    check_ids(moves.iter().map(|m| m.task_id.as_str()))?;
    let projects: Vec<_> = moves
        .iter()
        .flat_map(|m| [&m.from_project, &m.to_project])
        .collect();
    if projects.iter().any(|name| name.trim().is_empty()) {
        return Err("from_project and to_project must be non-empty names or IDs".to_string());
    }
    let ids = resolve_project_ids(&projects)?;
    let moves: Vec<_> = moves
        .into_iter()
        .zip(ids.as_chunks::<2>().0)
        .map(|(m, ids)| TaskMove {
            task_id: m.task_id,
            from_project_id: ids[0].clone(),
            to_project_id: ids[1].clone(),
        })
        .collect();
    let body = serde_json::to_value(&moves).map_err(|e| e.to_string())?;
    let result = util::v1_post("/task/move", &body)?;
    if result["id2error"]
        .as_object()
        .is_some_and(|e| !e.is_empty())
    {
        return Err(result.to_string());
    }
    if !p.fetch_tasks {
        return Ok(if result.is_null() { body } else { result });
    }

    // A successful move may take time to show up at the destination.
    // As in the CLI, a failed read is not a reason to repeat the move.
    per_task(
        moves,
        |m| &m.task_id,
        |m| {
            let path = format!("/project/{}/task/{}", m.to_project_id, m.task_id);
            Ok(util::v1_get(&path)
                .unwrap_or_else(|_| json!({"id":m.task_id, "projectId":m.to_project_id})))
        },
    )
}

fn change_parents(
    project: String,
    ids: Vec<String>,
    parent: Option<String>,
) -> Result<Value, String> {
    check_ids(ids.iter().map(String::as_str))?;
    if let Some(id) = &parent
        && (id.trim().is_empty() || ids.contains(id))
    {
        return Err("parent_id must be a non-empty ID distinct from its children".to_string());
    }
    if project.trim().is_empty() {
        return Err("project must be a non-empty name or ID".to_string());
    }
    let pid = resolve_project_id(&project)?;
    per_task(ids, String::as_str, |id| {
        update_parent(&pid, &id, parent.clone())
    })
}

#[tool_router(router = task_batches_router, vis = "pub(crate)")]
impl TickTickServer {
    #[tool(
        description = "Create or preview several tasks. Check per-title results before retrying failures.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    async fn add_tasks(&self, Parameters(p): Parameters<AddTasksParams>) -> ToolResult {
        run(move || {
            let first = p
                .tasks
                .first()
                .ok_or("tasks must contain at least one task")?;
            if p.tasks.iter().any(|t| t.dry_run != first.dry_run) {
                return Err("dry_run must be the same for every task".to_string());
            }
            if p.tasks.iter().any(|t| t.title.trim().is_empty()) {
                return Err("title must be non-empty for every task".to_string());
            }
            per_task(p.tasks, |t| &t.title, add_task)
        })
        .await
    }

    #[tool(
        description = "Edit tasks independently. Sends one request per task and reports individual successes and errors.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    async fn edit_tasks(&self, Parameters(p): Parameters<EditTasksParams>) -> ToolResult {
        run(move || {
            check_ids(p.tasks.iter().map(|t| t.task_id.as_str()))?;
            if p.tasks.iter().any(|t| t.project.trim().is_empty()) {
                return Err("project must be a non-empty name or ID".to_string());
            }
            per_task(p.tasks, |t| &t.task_id, edit_task)
        })
        .await
    }

    #[tool(
        description = "Move several tasks between projects in a single batch request.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    async fn move_tasks(&self, Parameters(p): Parameters<MoveTasksParams>) -> ToolResult {
        run(move || move_tasks(p)).await
    }

    #[tool(
        description = "Delete several tasks from one project. Check per-ID results before retrying. Deleted tasks may still appear in the trash.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn delete_tasks(&self, Parameters(p): Parameters<TaskIdsParams>) -> ToolResult {
        run(move || {
            check_ids(p.task_ids.iter().map(String::as_str))?;
            if p.project.trim().is_empty() {
                return Err("project must be a non-empty name or ID".to_string());
            }
            let pid = resolve_project_id(&p.project)?;
            per_task(p.task_ids, String::as_str, |id| {
                util::v1_delete(&format!("/project/{pid}/task/{id}"))?;
                Ok(Value::Null)
            })
        })
        .await
    }

    #[tool(
        description = "Make several tasks children of the same parent within one project.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn set_subtasks(&self, Parameters(p): Parameters<SetSubtasksParams>) -> ToolResult {
        run(move || change_parents(p.project, p.task_ids, Some(p.parent_id))).await
    }

    #[tool(
        description = "Remove parents from several tasks in one project.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn unparent_tasks(&self, Parameters(p): Parameters<TaskIdsParams>) -> ToolResult {
        run(move || change_parents(p.project, p.task_ids, None)).await
    }
}
