use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::process::Command;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

const IGNORED_DIRS: &[&str] = &[
    ".git",
    ".svn",
    ".hg",
    "node_modules",
    "target",
    "dist",
    "build",
    "out",
    ".next",
    ".nuxt",
    ".output",
    ".idea",
    ".vscode",
    "venv",
    ".venv",
    "__pycache__",
    "vendor",
    "coverage",
    ".gradle",
    ".mvn",
    "bin",
    "obj",
    "pkg",
    "Pods",
    ".cache",
];

const MANIFEST_NAMES: &[&str] = &[
    "readme.md",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "package.json",
    "cargo.toml",
    "go.mod",
    "pyproject.toml",
    "requirements.txt",
    "dockerfile",
    "docker-compose.yml",
    "docker-compose.yaml",
    "application.yml",
    "application.yaml",
    "tauri.conf.json",
];

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LangStat {
    pub language: String,
    pub count: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectScanSummary {
    pub project_name: String,
    pub root_path: String,
    pub file_count: usize,
    pub languages: Vec<LangStat>,
    pub tech_stack: Vec<String>,
    pub directory_tree: String,
    pub key_files: Vec<String>,
    pub git_commits: Vec<String>,
    pub prompt_context: String,
}

fn map_ext_to_lang(ext: &str) -> Option<&'static str> {
    match ext {
        "java" => Some("Java"),
        "kt" | "kts" => Some("Kotlin"),
        "ts" | "tsx" => Some("TypeScript"),
        "js" | "jsx" | "mjs" => Some("JavaScript"),
        "vue" => Some("Vue"),
        "rs" => Some("Rust"),
        "go" => Some("Go"),
        "py" => Some("Python"),
        "cpp" | "cc" | "cxx" | "hpp" => Some("C++"),
        "c" | "h" => Some("C"),
        "cs" => Some("C#"),
        "sql" => Some("SQL"),
        "sh" | "bash" => Some("Shell"),
        "yml" | "yaml" => Some("YAML"),
        "xml" => Some("XML"),
        "css" | "scss" | "less" => Some("CSS"),
        "html" => Some("HTML"),
        "md" => Some("Markdown"),
        _ => None,
    }
}

fn detect_tech_from_manifest(file_name_lower: &str, content: &str, stack: &mut Vec<String>) {
    let mut push_once = |tag: &str| {
        if !stack.iter().any(|s| s == tag) {
            stack.push(tag.to_string());
        }
    };

    let lower = content.to_lowercase();
    match file_name_lower {
        "pom.xml" | "build.gradle" | "build.gradle.kts" => {
            push_once("Java");
            if lower.contains("spring-boot") { push_once("Spring Boot"); }
            if lower.contains("spring-cloud") { push_once("Spring Cloud"); }
            if lower.contains("mybatis") { push_once("MyBatis / MyBatis-Plus"); }
            if lower.contains("redis") || lower.contains("redisson") { push_once("Redis"); }
            if lower.contains("mysql") { push_once("MySQL"); }
            if lower.contains("postgresql") { push_once("PostgreSQL"); }
            if lower.contains("kafka") { push_once("Kafka"); }
            if lower.contains("rabbitmq") { push_once("RabbitMQ"); }
            if lower.contains("netty") { push_once("Netty"); }
            if lower.contains("elasticsearch") { push_once("Elasticsearch"); }
            if lower.contains("nacos") { push_once("Nacos"); }
        }
        "package.json" => {
            if lower.contains("\"vue\"") { push_once("Vue"); }
            if lower.contains("\"react\"") { push_once("React"); }
            if lower.contains("\"next\"") { push_once("Next.js"); }
            if lower.contains("\"typescript\"") { push_once("TypeScript"); }
            if lower.contains("\"vite\"") { push_once("Vite"); }
            if lower.contains("\"tailwindcss\"") { push_once("Tailwind CSS"); }
            if lower.contains("\"element-plus\"") { push_once("Element Plus"); }
            if lower.contains("\"@tauri-apps/") { push_once("Tauri"); }
            if lower.contains("\"electron\"") { push_once("Electron"); }
            if lower.contains("\"express\"") { push_once("Express"); }
            if lower.contains("\"@nestjs/") { push_once("NestJS"); }
            if lower.contains("\"echarts\"") { push_once("ECharts"); }
        }
        "cargo.toml" => {
            push_once("Rust");
            if lower.contains("tauri") { push_once("Tauri"); }
            if lower.contains("tokio") { push_once("Tokio"); }
            if lower.contains("axum") { push_once("Axum"); }
            if lower.contains("actix") { push_once("Actix-web"); }
            if lower.contains("rusqlite") || lower.contains("sqlx") { push_once("SQLite / SQLx"); }
        }
        "go.mod" => {
            push_once("Go");
            if lower.contains("gin-gonic") { push_once("Gin"); }
            if lower.contains("gorm") { push_once("GORM"); }
            if lower.contains("grpc") { push_once("gRPC"); }
        }
        "pyproject.toml" | "requirements.txt" => {
            push_once("Python");
            if lower.contains("fastapi") { push_once("FastAPI"); }
            if lower.contains("django") { push_once("Django"); }
            if lower.contains("pytorch") || lower.contains("torch") { push_once("PyTorch"); }
            if lower.contains("langchain") { push_once("LangChain"); }
        }
        "dockerfile" | "docker-compose.yml" | "docker-compose.yaml" => {
            push_once("Docker");
        }
        _ => {}
    }
}

fn read_git_commits(root: &Path) -> Vec<String> {
    let mut cmd = Command::new("git");
    cmd.args(["log", "-n", "15", "--oneline", "--no-decorate"])
        .current_dir(root);

    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    match cmd.output() {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

fn scan_dir_recursive(
    root: &Path,
    dir: &Path,
    depth: usize,
    file_count: &mut usize,
    lang_counts: &mut HashMap<&'static str, usize>,
    tree_lines: &mut Vec<String>,
    manifest_snippets: &mut Vec<(String, String)>,
    tech_stack: &mut Vec<String>,
) {
    if depth > 5 || *file_count >= 4000 {
        return;
    }

    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    let mut items: Vec<_> = entries.flatten().collect();
    items.sort_by_key(|e| e.file_name());

    for entry in items {
        if *file_count >= 4000 {
            break;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let name_lower = name.to_lowercase();

        if path.is_dir() {
            if IGNORED_DIRS.iter().any(|&d| d.eq_ignore_ascii_case(&name)) {
                continue;
            }
            if depth <= 2 && tree_lines.len() < 80 {
                let indent = "  ".repeat(depth);
                tree_lines.push(format!("{indent}{name}/"));
            }
            scan_dir_recursive(
                root,
                &path,
                depth + 1,
                file_count,
                lang_counts,
                tree_lines,
                manifest_snippets,
                tech_stack,
            );
        } else if path.is_file() {
            *file_count += 1;

            if depth <= 1 && tree_lines.len() < 80 {
                let indent = "  ".repeat(depth);
                tree_lines.push(format!("{indent}{name}"));
            }

            if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                if let Some(lang) = map_ext_to_lang(&ext.to_lowercase()) {
                    *lang_counts.entry(lang).or_insert(0) += 1;
                }
            }

            if depth <= 2
                && manifest_snippets.len() < 8
                && MANIFEST_NAMES.iter().any(|&m| m == name_lower)
            {
                if let Ok(meta) = fs::metadata(&path) {
                    if meta.len() <= 512 * 1024 {
                        if let Ok(text) = fs::read_to_string(&path) {
                            detect_tech_from_manifest(&name_lower, &text, tech_stack);
                            let rel = path
                                .strip_prefix(root)
                                .unwrap_or(&path)
                                .to_string_lossy()
                                .replace('\\', "/");
                            let snippet: String = text.chars().take(1200).collect();
                            manifest_snippets.push((rel, snippet));
                        }
                    }
                }
            }
        }
    }
}

pub fn scan_project(root_path_str: &str) -> Result<ProjectScanSummary, String> {
    let root = Path::new(root_path_str.trim());
    if !root.exists() || !root.is_dir() {
        return Err(format!("所选目录不存在或无法访问: {root_path_str}"));
    }

    let project_name = root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("LocalProject")
        .to_string();

    let mut file_count = 0usize;
    let mut lang_counts: HashMap<&'static str, usize> = HashMap::new();
    let mut tree_lines: Vec<String> = Vec::new();
    let mut manifest_snippets: Vec<(String, String)> = Vec::new();
    let mut tech_stack: Vec<String> = Vec::new();

    scan_dir_recursive(
        root,
        root,
        0,
        &mut file_count,
        &mut lang_counts,
        &mut tree_lines,
        &mut manifest_snippets,
        &mut tech_stack,
    );

    let mut languages: Vec<LangStat> = lang_counts
        .into_iter()
        .map(|(language, count)| LangStat {
            language: language.to_string(),
            count,
        })
        .collect();
    languages.sort_by(|a, b| b.count.cmp(&a.count));
    languages.truncate(8);

    // 若未从清单推断出技术栈，则用主语言兜底
    if tech_stack.is_empty() {
        for l in languages.iter().take(4) {
            tech_stack.push(l.language.clone());
        }
    }

    let git_commits = read_git_commits(root);
    let directory_tree = tree_lines.join("\n");
    let key_files: Vec<String> = manifest_snippets.iter().map(|(k, _)| k.clone()).collect();

    let mut ctx = String::new();
    ctx.push_str(&format!("## 本地项目扫描报告：{project_name}\n"));
    ctx.push_str(&format!("- 路径：{root_path_str}\n"));
    ctx.push_str(&format!("- 源码/文件数：{file_count}\n"));
    if !tech_stack.is_empty() {
        ctx.push_str(&format!("- 识别技术栈：{}\n", tech_stack.join(" / ")));
    }
    if !languages.is_empty() {
        let lang_str = languages
            .iter()
            .map(|l| format!("{}({})", l.language, l.count))
            .collect::<Vec<_>>()
            .join(", ");
        ctx.push_str(&format!("- 语言分布：{lang_str}\n"));
    }
    if !directory_tree.is_empty() {
        ctx.push_str(&format!(
            "\n### 目录结构\n```\n{}\n```\n",
            directory_tree.chars().take(1200).collect::<String>()
        ));
    }
    if !git_commits.is_empty() {
        ctx.push_str("\n### 最近 Git 提交记录\n");
        for c in git_commits.iter().take(12) {
            ctx.push_str(&format!("- {c}\n"));
        }
    }
    if !manifest_snippets.is_empty() {
        ctx.push_str("\n### 关键配置与说明文件摘录\n");
        for (rel, body) in manifest_snippets.iter().take(5) {
            ctx.push_str(&format!(
                "#### {rel}\n```\n{}\n```\n",
                body.chars().take(800).collect::<String>()
            ));
        }
    }

    Ok(ProjectScanSummary {
        project_name,
        root_path: root_path_str.to_string(),
        file_count,
        languages,
        tech_stack,
        directory_tree,
        key_files,
        git_commits,
        prompt_context: ctx.chars().take(5200).collect(),
    })
}
