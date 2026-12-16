//! Standard `SKILL.md` Progressive Disclosure Runtime + Built-in 9-Skill SDD+TDD Suite.
//!
//! Discovery precedence: Project (`.agents/skills`, `.claude/skills`) > User Global (`~/.devnote/skills`, `~/.agents/skills`) > Built-in.
//! System prompts inject only lightweight skill metadata (`slug` + `description`); full instructions
//! and optional resource files are loaded on demand via `load_runtime_skill`.

use crate::ai_core::approval::is_sensitive_file;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeSkillMeta {
    pub slug: String,
    pub name: String,
    pub description: String,
    pub source: String, // "project" | "user" | "builtin"
    pub path: Option<String>,
    pub has_resources: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedRuntimeSkill {
    pub meta: RuntimeSkillMeta,
    pub content: String,
    pub resource_path: Option<String>,
    pub available_resources: Vec<String>,
}

struct BuiltinSkillDef {
    slug: &'static str,
    name: &'static str,
    description: &'static str,
    body: &'static str,
}

const BUILTIN_SDD_SKILLS: &[BuiltinSkillDef] = &[
    BuiltinSkillDef {
        slug: "sdd",
        name: "SDD+TDD 工程总控路由",
        description: "统一入口路由器：按 Spec -> Plan -> TDD Red -> TDD Green -> Verify 推进新功能、重构、迁移或复杂改码。",
        body: r#"---
name: sdd
description: Unified entry-point router for Pragmatic Enhanced SDD+TDD workflow.
---
# SDD+TDD 统一路由规范
1. 检查项目根目录 `.sdd/state.json` 与 `.sdd/constitution.md`：
   - 若用户反馈 Bug/报错/回归，直接加载 `sdd-bugfix` 技能执行根因修复与复盘。
   - 若用户要求技术调研或方案选型，加载 `sdd-research` 技能。
   - 若用户要求复盘总结，加载 `sdd-retro` 技能。
2. 标准 4 阶段状态机：
   - Phase 1 (`sdd-spec`): 建立或校验宪章、量化基线 (`baseline.md`)、澄清决策 (`decisions.md`)、编写可测试需求规格 (`spec.md`) 并获批。
   - Phase 2 (`sdd-plan`): 编写技术设计 (`plan.md`) 与按波次分组的原子任务 (`tasks.md`)，确保文件归属不重叠并获批。
   - Phase 3a (`tdd-red`): 按波次先写会失败的真实路径自动化测试，验证 RED 状态。
   - Phase 3b (`tdd-green`): 编写零占位真实代码通过测试，并执行独立只读审查。
   - Phase 4 (`sdd-verify`): 执行机械反敷衍扫描、基线对账、全量构建/测试与验收报告 (`verify.md`)。
3. 严禁跳过红测直接写实现，严禁使用 TODO/stub/空实现冒充完成。"#,
    },
    BuiltinSkillDef {
        slug: "sdd-spec",
        name: "SDD Phase 1 · 规格与基线",
        description: "初始化项目宪章 (.sdd/constitution.md)、构建量化遗留基线 (baseline.md)、澄清决策并撰写可测试 spec.md。",
        body: r#"---
name: sdd-spec
description: Phase 1 of SDD+TDD: constitution, quantitative baseline, decisions, and testable spec.md.
---
# Phase 1: 规格定义与基线锁死
1. 校验 `.sdd/constitution.md`，若缺失则结合项目技术栈与红线生成。
2. 若涉及重构或迁移，扫描现有代码生成 `.sdd/<feature>/baseline.md`（统计文件数、行数、API/命令数、现有测试数）。
3. 识别关键歧义点，给出带推荐默认项的清晰选项，将用户拍板结果写入 `.sdd/<feature>/decisions.md` (`DEC-001`...)。
4. 编写纯 What/Why 的 `.sdd/<feature>/spec.md`，包含编号验收标准 (`AC-1`, `AC-2`...)、非目标边界与安全约束。
5. 未获用户批准前严禁进入规划或编码阶段。"#,
    },
    BuiltinSkillDef {
        slug: "sdd-plan",
        name: "SDD Phase 2 · 设计与波次任务",
        description: "将已批准 spec.md 转化为技术设计 (plan.md) 与文件归属互斥的波次任务清单 (tasks.md)。",
        body: r#"---
name: sdd-plan
description: Phase 2 of SDD+TDD: technical design (plan.md) and wave-grouped atomic tasks (tasks.md).
---
# Phase 2: 技术设计与任务拆解
1. 读取已批准的 `spec.md`、`decisions.md` 与 `baseline.md`。
2. 撰写 `.sdd/<feature>/plan.md`：明确模块边界、接口签名、数据结构、安全护栏与回滚/兼容策略。
3. 撰写 `.sdd/<feature>/tasks.md`：
   - 按 Wave 1 / Wave 2 / ... 分波次组织任务 (`T-001`...)；
   - 同波次任务的文件写入清单必须严格互斥；
   - 每个任务绑定对应 `AC-*` 与明确 Red Test 路径。
4. 执行代码前一致性自查：确保所有 `AC` 和 `baseline` 项 100% 映射到任务，无遗漏。"#,
    },
    BuiltinSkillDef {
        slug: "tdd-red",
        name: "SDD Phase 3a · 测试先行 (Red)",
        description: "按 tasks.md 为当前波次编写真实路径失败测试，运行确认 RED 状态，禁止纸面测试或全量 Mock。",
        body: r#"---
name: tdd-red
description: Phase 3a of SDD+TDD: write real-path failing automated tests before production code.
---
# Phase 3a: 测试先行 (TDD Red)
1. 仅针对当前波次任务编写自动化测试，1:1 映射 `spec.md` 的验收标准与边界条件。
2. 测试必须覆盖真实调用路径与核心错误分支（如路径穿越拒绝、非法输入、状态流转），禁止无意义的恒真断言或过度 Mock。
3. 运行测试命令，真实观察并确认新增测试处于 FAIL (RED) 状态后，才允许进入 `tdd-green` 阶段。"#,
    },
    BuiltinSkillDef {
        slug: "tdd-green",
        name: "SDD Phase 3b · 零占位实现 (Green)",
        description: "编写最小且完整的真实生产代码通过当前波次红测，严禁 stub/TODO，并做独立只读代码审查。",
        body: r#"---
name: tdd-green
description: Phase 3b of SDD+TDD: implement real stub-free production code to pass Red tests and review.
---
# Phase 3b: 生产实现与波次审查 (TDD Green)
1. 围绕当前波次红测编写真实、完整、可维护的生产代码：
   - 严禁留存 `TODO`、`FIXME`、`unimplemented!()`、空函数体或伪造数据。
   - 严格遵守 `.sdd/constitution.md` 视觉与工程红线。
2. 运行当前波次测试与相关回归测试，确认 100% PASS。
3. 执行只读自审：核对文件改动是否越界、是否存在安全隐患、是否满足所有 `AC`，通过后勾选 `tasks.md` 并推进下一波次。"#,
    },
    BuiltinSkillDef {
        slug: "sdd-verify",
        name: "SDD Phase 4 · 独立验收审计",
        description: "执行机械反敷衍扫描、基线数量对账、宪章合规检查与全量构建/测试，生成 verify.md 并收口归档。",
        body: r#"---
name: sdd-verify
description: Phase 4 of SDD+TDD: independent acceptance audit, anti-stub scan, baseline parity, and closeout.
---
# Phase 4: 独立验收与收口
1. 机械反敷衍扫描：检索新增/改动文件中的 `TODO`/`FIXME`/`unimplemented!`/`todo!`/`mock`/`stub` 与空实现。
2. 基线对账：对照 `baseline.md` 核验所有历史命令、路由、页面组件与测试断言 100% 保留，无断言削弱。
3. 全量门禁：运行全量自动化测试与生产构建（如 `npm run build` / `cargo test`），必须 0 报错通过。
4. 编写 `.sdd/<feature>/verify.md`，更新 `.sdd/state.json` 为 `DONE`，清晰交付验收摘要。"#,
    },
    BuiltinSkillDef {
        slug: "sdd-bugfix",
        name: "SDD Bugfix · 根因修复闭环",
        description: "强制遵循「复现 -> 定位根因 -> 写回归红测 -> 最小根因修复并验证 -> 自动触发 sdd-retro 复盘」的修 Bug 流程。",
        body: r#"---
name: sdd-bugfix
description: Streamlined root-cause bug-fix workflow with mandatory regression test and post-fix retrospective.
---
# Bugfix 根因修复闭环
1. **稳定复现**：收集报错日志、堆栈或复现步骤，用真实工具/测试复现问题。
2. **定位根因**：追查代码调用链找到根本原因，禁止只做表面防御或吞掉异常。
3. **回归红测**：先补一条会复现该 Bug 的失败自动化测试并确认 RED。
4. **最小修复与验证**：施加最小根因补丁，确认回归测试与全量构建通过。
5. **自动复盘**：立即加载 `sdd-retro` 记录根因与防再发规则。"#,
    },
    BuiltinSkillDef {
        slug: "sdd-research",
        name: "SDD Research · 技术调研与可行性评估",
        description: "用于编码前的代码库深度探索、技术方案对比与可行性评估，输出结构化调研结论。",
        body: r#"---
name: sdd-research
description: Pre-spec/pre-plan codebase exploration, option comparison, and feasibility assessment.
---
# 技术调研与可行性评估
1. 优先使用只读工具或并发子 Agent (`explorer` 角色) 盘点相关模块、依赖版本与约束条件。
2. 对比 2~3 个可行方案：列出改动面、性能/安全取舍、兼容性风险与维护成本。
3. 给出明确的推荐方案及切换阈值，不修改生产代码。"#,
    },
    BuiltinSkillDef {
        slug: "sdd-retro",
        name: "SDD Retro · 复盘与规则沉淀",
        description: "提取本次开发或 Bug 修复的根因、经验教训与可复用防呆规则，写入 retro.md 并提议更新宪章。",
        body: r#"---
name: sdd-retro
description: Post-feature or post-bugfix retrospective extracting root causes and constitution improvements.
---
# 工程复盘与规则沉淀
1. 提炼本次任务中最核心的 1~3 条技术经验、踩坑根因或架构取舍。
2. 写入 `.sdd/<feature>/retro.md`（或项目 `.devnote/memory/` 长期记忆），保持简明可执行。
3. 若发现反复出现的工程隐患，提出 1 条具体的 `.sdd/constitution.md` 增补建议供用户确认。"#,
    },
];

fn user_home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn parse_skill_frontmatter(raw: &str, fallback_slug: &str) -> (String, String) {
    let trimmed = raw.trim_start();
    let mut name = fallback_slug.to_string();
    let mut description = String::new();

    if let Some(rest) = trimmed.strip_prefix("---") {
        if let Some(end_idx) = rest.find("\n---") {
            let yaml_block = &rest[..end_idx];
            for line in yaml_block.lines() {
                let l = line.trim();
                if let Some(val) = l.strip_prefix("name:") {
                    let v = val.trim().trim_matches('"').trim_matches('\'').trim();
                    if !v.is_empty() {
                        name = v.to_string();
                    }
                } else if let Some(val) = l.strip_prefix("description:") {
                    let v = val.trim().trim_matches('"').trim_matches('\'').trim();
                    if !v.is_empty() {
                        description = v.to_string();
                    }
                }
            }
        }
    }

    if description.is_empty() {
        for line in raw.lines() {
            let l = line.trim();
            if l.is_empty() || l == "---" || l.starts_with('#') || l.starts_with("name:") {
                continue;
            }
            description = l.chars().take(160).collect();
            break;
        }
    }
    if description.is_empty() {
        description = format!("自定义技能 {name}");
    }
    (name, description)
}

fn dir_has_extra_resources(skill_dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(skill_dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let fname = entry.file_name().to_string_lossy().to_string();
        if fname != "SKILL.md" && !fname.starts_with('.') {
            return true;
        }
    }
    false
}

fn list_skill_resources(skill_dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![skill_dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
            } else if p.is_file() && !is_sensitive_file(&p) {
                if let Ok(rel) = p.strip_prefix(skill_dir) {
                    let rel_str = rel.to_string_lossy().replace('\\', "/");
                    if rel_str != "SKILL.md" {
                        out.push(rel_str);
                    }
                }
            }
            if out.len() >= 40 {
                break;
            }
        }
    }
    out.sort();
    out
}

fn scan_skills_root(root: &Path, source: &str, map: &mut BTreeMap<String, RuntimeSkillMeta>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let skill_md = dir.join("SKILL.md");
        if !skill_md.is_file() || is_sensitive_file(&skill_md) {
            continue;
        }
        let slug = entry
            .file_name()
            .to_string_lossy()
            .trim()
            .to_ascii_lowercase();
        if slug.is_empty() || slug.starts_with('.') {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&skill_md) else {
            continue;
        };
        let (name, description) = parse_skill_frontmatter(&raw, &slug);
        map.insert(
            slug.clone(),
            RuntimeSkillMeta {
                slug,
                name,
                description,
                source: source.to_string(),
                path: Some(skill_md.to_string_lossy().to_string()),
                has_resources: dir_has_extra_resources(&dir),
            },
        );
    }
}

/// Lists all available runtime skills with deterministic precedence:
/// Project (`.agents/skills`, `.claude/skills`) > User Global (`~/.devnote/skills`, `~/.agents/skills`) > Built-in (9 SDD+TDD skills).
pub fn list_runtime_skills(project_dir: Option<&Path>) -> Vec<RuntimeSkillMeta> {
    let mut map: BTreeMap<String, RuntimeSkillMeta> = BTreeMap::new();

    // Layer 1 (lowest precedence): Built-in 9-skill SDD+TDD suite
    for def in BUILTIN_SDD_SKILLS {
        map.insert(
            def.slug.to_string(),
            RuntimeSkillMeta {
                slug: def.slug.to_string(),
                name: def.name.to_string(),
                description: def.description.to_string(),
                source: "builtin".to_string(),
                path: None,
                has_resources: false,
            },
        );
    }

    // Layer 2: User global skills (~/.devnote/skills, ~/.agents/skills)
    if let Some(home) = user_home_dir() {
        scan_skills_root(&home.join(".agents").join("skills"), "user", &mut map);
        scan_skills_root(&home.join(".devnote").join("skills"), "user", &mut map);
    }

    // Layer 3 (highest precedence): Project-local skills (.claude/skills, .agents/skills)
    if let Some(proj) = project_dir {
        scan_skills_root(&proj.join(".claude").join("skills"), "project", &mut map);
        scan_skills_root(&proj.join(".agents").join("skills"), "project", &mut map);
    }

    map.into_values().collect()
}

/// Builds a compact metadata-only catalog prompt for progressive disclosure.
pub fn build_runtime_skill_catalog_prompt(skills: &[RuntimeSkillMeta]) -> String {
    if skills.is_empty() {
        return String::new();
    }
    let mut lines = vec![
        "以下为当前工作区可用的标准技能目录（渐进式披露：仅注入元数据；需要执行对应流程时请先调用 `load_skill(slug)` 读取完整 SKILL.md 指令）："
            .to_string(),
    ];
    for s in skills {
        let res_tag = if s.has_resources { " [含附带资源]" } else { "" };
        lines.push(format!(
            "- `{}` ({}, 来源: {}){}: {}",
            s.slug, s.name, s.source, res_tag, s.description
        ));
    }
    lines.join("\n")
}

fn validate_relative_resource_path(rel: &str) -> Result<PathBuf, String> {
    let trimmed = rel.trim().trim_start_matches("./");
    if trimmed.is_empty() {
        return Err("resource_path 不能为空".to_string());
    }
    let p = Path::new(trimmed);
    for comp in p.components() {
        match comp {
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("禁止越权访问技能目录外路径: {rel}"));
            }
            Component::CurDir | Component::Normal(_) => {}
        }
    }
    Ok(p.to_path_buf())
}

/// Loads full `SKILL.md` content or a safe sub-resource file inside a skill directory.
pub fn load_runtime_skill(
    project_dir: Option<&Path>,
    slug: &str,
    resource_path: Option<&str>,
) -> Result<LoadedRuntimeSkill, String> {
    let normalized = slug.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        return Err("技能标识 slug 不能为空".to_string());
    }

    let skills = list_runtime_skills(project_dir);
    let meta = skills
        .into_iter()
        .find(|s| s.slug == normalized)
        .ok_or_else(|| format!("未找到技能: {slug}"))?;

    if let Some(ref skill_md_path_str) = meta.path {
        let skill_md_path = PathBuf::from(skill_md_path_str);
        let skill_dir = skill_md_path
            .parent()
            .ok_or_else(|| "技能目录路径无效".to_string())?;
        let canonical_root = skill_dir
            .canonicalize()
            .map_err(|e| format!("无法规范化技能目录: {e}"))?;
        let available_resources = list_skill_resources(&canonical_root);

        if let Some(res_rel) = resource_path.map(str::trim).filter(|s| !s.is_empty()) {
            let safe_rel = validate_relative_resource_path(res_rel)?;
            let candidate = canonical_root.join(&safe_rel);
            if is_sensitive_file(&candidate) {
                return Err(format!("禁止读取敏感文件: {res_rel}"));
            }
            let canonical_target = candidate
                .canonicalize()
                .map_err(|_| format!("技能资源文件不存在: {res_rel}"))?;
            if !canonical_target.starts_with(&canonical_root) {
                return Err(format!("禁止越权访问技能目录外文件: {res_rel}"));
            }
            if is_sensitive_file(&canonical_target) {
                return Err(format!("禁止读取敏感文件: {res_rel}"));
            }
            let content = fs::read_to_string(&canonical_target)
                .map_err(|e| format!("读取技能资源失败: {e}"))?;
            let capped: String = content.chars().take(24_000).collect();
            return Ok(LoadedRuntimeSkill {
                meta,
                content: capped,
                resource_path: Some(res_rel.to_string()),
                available_resources,
            });
        }

        let content =
            fs::read_to_string(&skill_md_path).map_err(|e| format!("读取 SKILL.md 失败: {e}"))?;
        let capped: String = content.chars().take(24_000).collect();
        return Ok(LoadedRuntimeSkill {
            meta,
            content: capped,
            resource_path: None,
            available_resources,
        });
    }

    // Built-in skill
    if let Some(res_rel) = resource_path.map(str::trim).filter(|s| !s.is_empty()) {
        let _ = validate_relative_resource_path(res_rel)?;
        return Err(format!("内置技能 `{normalized}` 不包含外部资源文件: {res_rel}"));
    }
    let def = BUILTIN_SDD_SKILLS
        .iter()
        .find(|d| d.slug == normalized)
        .ok_or_else(|| format!("未找到内置技能: {slug}"))?;
    Ok(LoadedRuntimeSkill {
        meta,
        content: def.body.to_string(),
        resource_path: None,
        available_resources: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(label: &str) -> PathBuf {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("devnote_skills_{label}_{ts}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn lists_all_nine_builtin_sdd_skills() {
        let skills = list_runtime_skills(None);
        for slug in [
            "sdd",
            "sdd-spec",
            "sdd-plan",
            "tdd-red",
            "tdd-green",
            "sdd-verify",
            "sdd-bugfix",
            "sdd-research",
            "sdd-retro",
        ] {
            assert!(
                skills.iter().any(|s| s.slug == slug),
                "missing builtin skill {slug}"
            );
        }
    }

    #[test]
    fn project_skill_overrides_builtin_and_blocks_path_traversal() {
        let dir = make_temp_dir("override");
        let skill_dir = dir.join(".agents").join("skills").join("sdd");
        fs::create_dir_all(&skill_dir).unwrap();
        fs::write(
            skill_dir.join("SKILL.md"),
            "---\nname: Custom SDD\ndescription: Project override\n---\n# Custom Body\n",
        )
        .unwrap();
        fs::write(skill_dir.join("checklist.md"), "item 1").unwrap();

        let loaded = load_runtime_skill(Some(&dir), "sdd", None).unwrap();
        assert_eq!(loaded.meta.source, "project");
        assert!(loaded.content.contains("Custom Body"));
        assert!(loaded.available_resources.contains(&"checklist.md".to_string()));

        let res = load_runtime_skill(Some(&dir), "sdd", Some("checklist.md")).unwrap();
        assert_eq!(res.content, "item 1");

        let traversal = load_runtime_skill(Some(&dir), "sdd", Some("../../etc/passwd"));
        assert!(traversal.is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
