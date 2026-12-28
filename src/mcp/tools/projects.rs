//! Python `tools/projects.py`.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{tool, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::project::{self, ProjectFields};
use crate::mcp::TickTickServer;
use crate::mcp::util::{self, ToolResult, nonempty, resolve_folder_id, resolve_project_id, run};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListProjectsParams {
    /// Return only archived projects. Omit or pass false to include all projects.
    #[serde(default)]
    #[schemars(extend("x-cli" = true))]
    pub archived: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArchiveProjectsParams {
    /// One or more project names or IDs. Supports fuzzy matching.
    pub projects: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectParams {
    /// Project name or ID. Supports fuzzy matching.
    pub project: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddProjectParams {
    /// Project name (required).
    pub name: String,
    /// Hex color code (e.g. "#FF0000").
    #[serde(default)]
    pub color: Option<String>,
    /// View mode: "list", "kanban", "timeline".
    #[serde(default)]
    pub view_mode: Option<String>,
    /// Project kind (e.g. "TASK", "NOTE").
    #[serde(default)]
    pub kind: Option<String>,
    /// Folder name or ID to place the project in.
    #[serde(default)]
    pub folder: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EditProjectParams {
    /// Project name or ID to edit.
    pub project: String,
    /// New project name.
    #[serde(default)]
    pub name: Option<String>,
    /// New hex color code.
    #[serde(default)]
    pub color: Option<String>,
    /// New view mode: "list", "kanban", "timeline".
    #[serde(default)]
    pub view_mode: Option<String>,
    /// New project kind (e.g. "TASK", "NOTE").
    #[serde(default)]
    #[schemars(extend("x-cli" = true))]
    pub kind: Option<String>,
    /// Move project to this folder (name or ID).
    #[serde(default)]
    pub folder: Option<String>,
    /// Set to true to remove the project from its folder.
    #[serde(default)]
    pub remove_folder: bool,
}

#[tool_router(router = projects_router, vis = "pub(crate)")]
impl TickTickServer {
    #[tool(
        description = "List all projects (task lists) in TickTick.\n\nReturns all projects including their IDs, names, colors, and folder assignments. Archived projects are included with \"closed\": true. Does not include the Inbox: use \"inbox\" as the project name in task tools to interact with the default inbox.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_projects(&self, Parameters(p): Parameters<ListProjectsParams>) -> ToolResult {
        run(move || {
            let mut projects = util::v1_get("/project")?;
            if p.archived
                && let Some(items) = projects.as_array_mut()
            {
                items.retain(|item| item["closed"] == true);
            }
            Ok(projects)
        })
        .await
    }

    #[tool(
        description = "Get a single project by name or ID.\n\nSupports fuzzy name matching. Use \"inbox\" to get the inbox project.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_project(&self, Parameters(p): Parameters<ProjectParams>) -> ToolResult {
        run(move || {
            let pid = resolve_project_id(&p.project)?;
            // The v1 API has no project record for the inbox (404).
            if pid.starts_with("inbox") {
                return Ok(json!({"id": pid, "name": "Inbox", "kind": "TASK", "viewMode": "list"}));
            }
            util::v1_get(&format!("/project/{pid}"))
        })
        .await
    }

    #[tool(
        description = "List the members of a project.\n\nReturns username, displayName, and self (true for you). A project that is not shared lists only you. Use a member's username with assign_task.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_project_members(&self, Parameters(p): Parameters<ProjectParams>) -> ToolResult {
        run(move || {
            let pid = resolve_project_id(&p.project)?;
            util::v1_get(&format!("/project/{pid}/members"))
        })
        .await
    }

    #[tool(
        description = "Create a new project (task list).",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    async fn add_project(&self, Parameters(p): Parameters<AddProjectParams>) -> ToolResult {
        run(move || {
            let group_id = match nonempty(p.folder) {
                Some(folder) => Some(Some(resolve_folder_id(&folder)?.0)),
                None => None,
            };
            let fields = ProjectFields {
                name: Some(p.name),
                color: nonempty(p.color),
                view_mode: nonempty(p.view_mode),
                kind: nonempty(p.kind),
                group_id,
                closed: None,
            };
            let mut body = json!({});
            fields.apply_to(&mut body);
            util::v1_post("/project", &body)
        })
        .await
    }

    #[tool(
        description = "Update an existing project's properties.\n\nOnly provided fields are changed. A folder change is checked after saving and is an error if TickTick didn't apply it. remove_folder needs the v2 session token.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    async fn edit_project(&self, Parameters(p): Parameters<EditProjectParams>) -> ToolResult {
        run(move || {
            let pid = resolve_project_id(&p.project)?;
            let folder = nonempty(p.folder);
            if p.remove_folder && folder.is_some() {
                return Err("pass either folder or remove_folder, not both".to_string());
            }
            let group_id = if p.remove_folder {
                Some(None)
            } else {
                match folder {
                    Some(folder) => Some(Some(resolve_folder_id(&folder)?.0)),
                    None => None,
                }
            };
            let fields = ProjectFields {
                name: p.name,
                color: p.color,
                view_mode: p.view_mode,
                kind: p.kind,
                group_id,
                closed: None,
            };
            let mut body = json!({ "id": pid });
            fields.apply_to(&mut body);
            let path = format!("/project/{pid}");
            // Checked before any write, so a missing session can't leave a half-applied edit.
            if fields.clears_group() {
                util::session_token()?;
            }
            // A clear on its own has nothing for v1 to do.
            let resp = if body.as_object().is_some_and(|o| o.len() > 1) || !fields.clears_group() {
                Some(util::v1_post(&path, &body)?)
            } else {
                None
            };
            if fields.clears_group() {
                let check = util::v2_get("/batch/check/0")?;
                let batch = project::clear_group_body(&check, &pid)?;
                project::check_batch_errors(&util::v2_post("/batch/project", &batch)?)?;
            }
            match fields.expected_group() {
                Some(expected) => {
                    let back = util::v1_get(&path)?;
                    project::verify_group(&back, &pid, expected)?;
                    Ok(back)
                }
                None => resp.ok_or_else(|| "no project update was sent".to_string()),
            }
        })
        .await
    }

    #[tool(
        description = "Permanently delete a project and all its tasks.\n\nThis action cannot be undone.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn delete_project(&self, Parameters(p): Parameters<ProjectParams>) -> ToolResult {
        run(move || {
            let pid = resolve_project_id(&p.project)?;
            util::v1_delete(&format!("/project/{pid}"))?;
            Ok(format!("Project {} deleted", p.project))
        })
        .await
    }
}

fn set_projects_closed(projects: &[String], closed: bool) -> Result<Value, String> {
    if projects.is_empty() || projects.iter().any(|p| p.trim().is_empty()) {
        return Err("projects must contain one or more non-empty names or IDs".to_string());
    }
    // The Inbox has no project record and resolving it may create a probe task.
    if projects.iter().any(|p| {
        p.trim()
            .trim_end_matches(|c: char| c.is_ascii_digit())
            .eq_ignore_ascii_case("inbox")
    }) {
        return Err("the Inbox cannot be archived or unarchived".to_string());
    }

    let ids = util::resolve_project_ids(projects)?;
    let targets: Vec<_> = projects.iter().zip(ids).collect();
    let fields = ProjectFields {
        closed: Some(closed),
        ..Default::default()
    };
    let updated = util::each(
        &targets,
        if closed { "Archived" } else { "Unarchived" },
        "project(s)",
        |(name, _)| (*name).clone(),
        |(_, id)| {
            let mut body = json!({ "id": id });
            fields.apply_to(&mut body);
            util::v1_post(&format!("/project/{id}"), &body)
        },
    )?;
    Ok(Value::Array(updated))
}

#[tool_router(router = project_archives_router, vis = "pub(crate)")]
impl TickTickServer {
    #[tool(
        description = "Archive one or more projects without deleting their tasks.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn archive_projects(
        &self,
        Parameters(p): Parameters<ArchiveProjectsParams>,
    ) -> ToolResult {
        run(move || set_projects_closed(&p.projects, true)).await
    }

    #[tool(
        description = "Restore one or more archived projects to the active list.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn unarchive_projects(
        &self,
        Parameters(p): Parameters<ArchiveProjectsParams>,
    ) -> ToolResult {
        run(move || set_projects_closed(&p.projects, false)).await
    }
}
