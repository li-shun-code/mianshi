use crate::ai_core::hooks::{load_project_hooks, save_project_hooks, ProjectHooksConfig};
use crate::ai_core::memory_fs::{
    read_project_memory_index, tool_memory_read, tool_memory_write, ProjectMemoryIndex,
};
use crate::ai_core::settings_policy::{
    load_layered_settings, save_project_settings, LayeredPermissionRules,
};
use crate::ai_core::skills_runtime::{
    list_runtime_skills as core_list_runtime_skills, load_runtime_skill as core_load_runtime_skill,
    LoadedRuntimeSkill, RuntimeSkillMeta,
};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSettingsAndHooksView {
    pub settings: LayeredPermissionRules,
    pub hooks: ProjectHooksConfig,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectMemoryView {
    pub index: ProjectMemoryIndex,
    pub topic_content: Option<String>,
}

#[tauri::command]
pub fn list_runtime_skills(project_dir: Option<String>) -> Result<Vec<RuntimeSkillMeta>, String> {
    let dir_ref = project_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(Path::new);
    Ok(core_list_runtime_skills(dir_ref))
}

#[tauri::command]
pub fn load_runtime_skill(
    project_dir: Option<String>,
    slug: String,
    resource_path: Option<String>,
) -> Result<LoadedRuntimeSkill, String> {
    let dir_ref = project_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(Path::new);
    core_load_runtime_skill(dir_ref, &slug, resource_path.as_deref())
}

#[tauri::command]
pub fn read_project_memory(
    project_dir: String,
    topic: Option<String>,
) -> Result<ProjectMemoryView, String> {
    let clean = project_dir.trim();
    if clean.is_empty() {
        return Err("projectDir 不能为空".to_string());
    }
    let dir = Path::new(clean);
    let index = read_project_memory_index(dir)?;
    let topic_content = match topic.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(t) => Some(tool_memory_read(dir, Some(t))?),
        None => None,
    };
    Ok(ProjectMemoryView {
        index,
        topic_content,
    })
}

#[tauri::command]
pub fn write_project_memory(
    project_dir: String,
    topic: String,
    content: String,
    summary: Option<String>,
) -> Result<String, String> {
    let clean = project_dir.trim();
    if clean.is_empty() {
        return Err("projectDir 不能为空".to_string());
    }
    tool_memory_write(Path::new(clean), &topic, &content, summary.as_deref())
}

#[tauri::command]
pub fn read_project_settings_and_hooks(
    project_dir: String,
) -> Result<ProjectSettingsAndHooksView, String> {
    let clean = project_dir.trim();
    if clean.is_empty() {
        return Err("projectDir 不能为空".to_string());
    }
    let dir = Path::new(clean);
    Ok(ProjectSettingsAndHooksView {
        settings: load_layered_settings(Some(dir)),
        hooks: load_project_hooks(dir),
    })
}

#[tauri::command]
pub fn save_project_settings_and_hooks(
    project_dir: String,
    settings_json: String,
    hooks_json: String,
) -> Result<ProjectSettingsAndHooksView, String> {
    let clean = project_dir.trim();
    if clean.is_empty() {
        return Err("projectDir 不能为空".to_string());
    }
    let dir = Path::new(clean);
    save_project_settings(dir, &settings_json)?;
    save_project_hooks(dir, &hooks_json)?;
    Ok(ProjectSettingsAndHooksView {
        settings: load_layered_settings(Some(dir)),
        hooks: load_project_hooks(dir),
    })
}
