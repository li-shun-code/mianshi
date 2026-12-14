use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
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
    ".venv-tts",
    "__pycache__",
    "vendor",
    "coverage",
    ".gradle",
    ".mvn",
    "bin",
    "obj",
    "pkg",
    "pods",
    ".cache",
    ".turbo",
    ".parcel-cache",
    "data",
    "tmp",
];

const IGNORED_LOCK_OR_NOISE_FILES: &[&str] = &[
    "package-lock.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "cargo.lock",
    "poetry.lock",
    "go.sum",
    "composer.lock",
    "gemfile.lock",
    ".ds_store",
    "thumbs.db",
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
    "application-local.yml",
    "application-dev.yml",
    "tauri.conf.json",
    "vite.config.ts",
    "vite.config.js",
    "tsconfig.json",
];

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LangStat {
    pub language: String,
    pub count: usize,
    pub lines: usize,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ModuleStat {
    pub name: String,
    pub path: String,
    pub file_count: usize,
    pub line_count: usize,
    pub primary_language: String,
    pub role: String,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ScannedFileDigest {
    pub relative_path: String,
    pub module_path: String,
    pub category: String,
    pub language: String,
    pub line_count: usize,
    pub symbols: Vec<String>,
    pub snippet: String,
    pub score: i32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectScanSummary {
    pub project_name: String,
    pub root_path: String,
    pub file_count: usize,
    pub total_lines: usize,
    pub languages: Vec<LangStat>,
    pub modules: Vec<ModuleStat>,
    pub tech_stack: Vec<String>,
    pub directory_tree: String,
    pub key_files: Vec<String>,
    pub api_endpoints: Vec<String>,
    pub data_models: Vec<String>,
    pub core_files: Vec<ScannedFileDigest>,
    pub git_commits: Vec<String>,
    pub prompt_context: String,
}

fn map_ext_to_lang(ext: &str) -> Option<&'static str> {
    match ext {
        "java" => Some("Java"),
        "kt" | "kts" => Some("Kotlin"),
        "ts" | "tsx" => Some("TypeScript"),
        "js" | "jsx" | "mjs" | "cjs" => Some("JavaScript"),
        "vue" => Some("Vue"),
        "rs" => Some("Rust"),
        "go" => Some("Go"),
        "py" => Some("Python"),
        "cpp" | "cc" | "cxx" | "hpp" => Some("C++"),
        "c" | "h" => Some("C"),
        "cs" => Some("C#"),
        "sql" => Some("SQL"),
        "sh" | "bash" | "zsh" => Some("Shell"),
        "yml" | "yaml" => Some("YAML"),
        "toml" => Some("TOML"),
        "xml" => Some("XML"),
        "json" => Some("JSON"),
        "css" | "scss" | "less" => Some("CSS"),
        "html" => Some("HTML"),
        "md" | "markdown" => Some("Markdown"),
        "proto" => Some("Protobuf"),
        "graphql" | "gql" => Some("GraphQL"),
        _ => None,
    }
}

fn is_source_code_ext(ext: &str) -> bool {
    matches!(
        ext,
        "java"
            | "kt"
            | "kts"
            | "ts"
            | "tsx"
            | "js"
            | "jsx"
            | "mjs"
            | "vue"
            | "rs"
            | "go"
            | "py"
            | "cpp"
            | "cc"
            | "cxx"
            | "c"
            | "h"
            | "hpp"
            | "cs"
            | "sql"
            | "proto"
            | "graphql"
            | "gql"
            | "sh"
    )
}

fn is_readable_text_ext(ext: &str, name_lower: &str) -> bool {
    is_source_code_ext(ext)
        || matches!(ext, "yml" | "yaml" | "toml" | "xml" | "json" | "md" | "css" | "scss" | "html")
        || name_lower == "dockerfile"
}

fn is_secret_or_sensitive_file(name_lower: &str, rel_lower: &str) -> bool {
    if name_lower.starts_with(".env")
        || name_lower.ends_with(".pem")
        || name_lower.ends_with(".key")
        || name_lower.ends_with(".p12")
        || name_lower.ends_with(".pfx")
        || name_lower.ends_with(".jks")
        || name_lower.contains("secret")
        || name_lower.contains("credential")
        || name_lower.contains("id_rsa")
    {
        return true;
    }
    rel_lower.contains("/secrets/") || rel_lower.contains("/.ssh/")
}

fn load_gitignore_dir_names(root: &Path) -> HashSet<String> {
    let mut extra = HashSet::new();
    let Ok(content) = fs::read_to_string(root.join(".gitignore")) else {
        return extra;
    };
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!') {
            continue;
        }
        let cleaned = trimmed.trim_start_matches('/').trim_end_matches('/');
        if !cleaned.is_empty() && !cleaned.contains('*') && !cleaned.contains('/') {
            extra.insert(cleaned.to_ascii_lowercase());
        }
    }
    extra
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
            if lower.contains("spring-boot") {
                push_once("Spring Boot");
            }
            if lower.contains("spring-cloud") {
                push_once("Spring Cloud");
            }
            if lower.contains("spring-security") {
                push_once("Spring Security");
            }
            if lower.contains("mybatis") {
                push_once("MyBatis / MyBatis-Plus");
            }
            if lower.contains("jpa") || lower.contains("hibernate") {
                push_once("Spring Data JPA");
            }
            if lower.contains("redis") || lower.contains("redisson") {
                push_once("Redis");
            }
            if lower.contains("mysql") {
                push_once("MySQL");
            }
            if lower.contains("postgresql") {
                push_once("PostgreSQL");
            }
            if lower.contains("kafka") {
                push_once("Kafka");
            }
            if lower.contains("rabbitmq") {
                push_once("RabbitMQ");
            }
            if lower.contains("netty") {
                push_once("Netty");
            }
            if lower.contains("elasticsearch") {
                push_once("Elasticsearch");
            }
            if lower.contains("nacos") {
                push_once("Nacos");
            }
            if lower.contains("sentinel") {
                push_once("Sentinel");
            }
            if lower.contains("seata") {
                push_once("Seata");
            }
        }
        "package.json" => {
            if lower.contains("\"vue\"") {
                push_once("Vue 3");
            }
            if lower.contains("\"react\"") {
                push_once("React");
            }
            if lower.contains("\"next\"") {
                push_once("Next.js");
            }
            if lower.contains("\"nuxt\"") {
                push_once("Nuxt");
            }
            if lower.contains("\"typescript\"") {
                push_once("TypeScript");
            }
            if lower.contains("\"vite\"") {
                push_once("Vite");
            }
            if lower.contains("\"tailwindcss\"") {
                push_once("Tailwind CSS");
            }
            if lower.contains("\"element-plus\"") {
                push_once("Element Plus");
            }
            if lower.contains("\"pinia\"") {
                push_once("Pinia");
            }
            if lower.contains("\"@tauri-apps/") {
                push_once("Tauri");
            }
            if lower.contains("\"electron\"") {
                push_once("Electron");
            }
            if lower.contains("\"express\"") {
                push_once("Express");
            }
            if lower.contains("\"@nestjs/") {
                push_once("NestJS");
            }
            if lower.contains("\"prisma\"") {
                push_once("Prisma");
            }
            if lower.contains("\"echarts\"") {
                push_once("ECharts");
            }
            if lower.contains("\"marked\"") {
                push_once("Marked");
            }
        }
        "cargo.toml" => {
            push_once("Rust");
            if lower.contains("tauri") {
                push_once("Tauri");
            }
            if lower.contains("tokio") {
                push_once("Tokio");
            }
            if lower.contains("reqwest") {
                push_once("Reqwest");
            }
            if lower.contains("axum") {
                push_once("Axum");
            }
            if lower.contains("actix") {
                push_once("Actix-web");
            }
            if lower.contains("rusqlite") {
                push_once("SQLite (rusqlite / FTS5)");
            } else if lower.contains("sqlx") {
                push_once("SQLx");
            }
            if lower.contains("aes-gcm") {
                push_once("AES-256-GCM 加密");
            }
            if lower.contains("serde") {
                push_once("Serde");
            }
        }
        "go.mod" => {
            push_once("Go");
            if lower.contains("gin-gonic") {
                push_once("Gin");
            }
            if lower.contains("gorm") {
                push_once("GORM");
            }
            if lower.contains("grpc") {
                push_once("gRPC");
            }
            if lower.contains("go-redis") {
                push_once("Redis");
            }
            if lower.contains("kratos") {
                push_once("Kratos");
            }
        }
        "pyproject.toml" | "requirements.txt" => {
            push_once("Python");
            if lower.contains("fastapi") {
                push_once("FastAPI");
            }
            if lower.contains("django") {
                push_once("Django");
            }
            if lower.contains("flask") {
                push_once("Flask");
            }
            if lower.contains("sqlalchemy") {
                push_once("SQLAlchemy");
            }
            if lower.contains("pytorch") || lower.contains("torch") {
                push_once("PyTorch");
            }
            if lower.contains("langchain") {
                push_once("LangChain");
            }
        }
        "dockerfile" | "docker-compose.yml" | "docker-compose.yaml" => {
            push_once("Docker");
        }
        _ => {}
    }
}

fn infer_module_path(rel_path: &str) -> String {
    let parts: Vec<&str> = rel_path.split('/').collect();
    if parts.len() <= 1 {
        return "(root)".to_string();
    }
    if parts.len() >= 3
        && matches!(
            parts[0],
            "src" | "src-tauri" | "packages" | "apps" | "services" | "modules" | "backend" | "frontend" | "internal" | "cmd"
        )
    {
        return format!("{}/{}", parts[0], parts[1]);
    }
    parts[0].to_string()
}

fn infer_module_role(module_path: &str, primary_lang: &str) -> String {
    let lower = module_path.to_lowercase();
    if lower == "(root)" {
        return "工程入口与全局配置".to_string();
    }
    if lower.contains("tauri") || primary_lang == "Rust" {
        return "桌面端 Rust 核心引擎与命令层".to_string();
    }
    if lower.contains("views") || lower.contains("pages") || lower.contains("components") || primary_lang == "Vue" {
        return "前端交互视图与组件层".to_string();
    }
    if lower.contains("api") || lower.contains("controller") || lower.contains("router") {
        return "接口通信与路由层".to_string();
    }
    if lower.contains("service") || lower.contains("core") || lower.contains("engine") || lower.contains("domain") {
        return "核心业务逻辑层".to_string();
    }
    if lower.contains("dao") || lower.contains("repo") || lower.contains("model") || lower.contains("entity") || lower.contains("db") {
        return "数据模型与持久化层".to_string();
    }
    if lower.contains("util") || lower.contains("common") || lower.contains("shared") {
        return "公共工具与模板模块".to_string();
    }
    if lower.contains("test") {
        return "自动化测试模块".to_string();
    }
    if lower.contains("github") || lower.contains("script") || lower.contains("deploy") || lower.contains("docker") {
        return "构建发布与 CI/CD".to_string();
    }
    format!("{primary_lang} 功能模块")
}

fn classify_file(rel_path: &str, name_lower: &str, ext: &str) -> (&'static str, i32) {
    let rel_lower = rel_path.to_lowercase();

    if MANIFEST_NAMES.iter().any(|&m| m == name_lower) {
        if name_lower == "readme.md" {
            return ("docs", 35);
        }
        return ("manifest", 70);
    }
    if ext == "md" || ext == "markdown" {
        return ("docs", 18);
    }
    if rel_lower.contains("/test") || name_lower.contains("test.") || name_lower.ends_with("_test.go") || name_lower.ends_with("_test.rs") {
        return ("test", 30);
    }
    if matches!(
        name_lower,
        "main.rs" | "lib.rs" | "main.ts" | "main.js" | "app.vue" | "app.tsx" | "main.go" | "main.py" | "app.py"
    ) || name_lower.ends_with("application.java")
    {
        return ("entrypoint", 88);
    }
    if rel_lower.contains("command")
        || rel_lower.contains("controller")
        || rel_lower.contains("handler")
        || rel_lower.contains("router")
        || rel_lower.contains("/api/")
    {
        return ("api", 96);
    }
    if rel_lower.contains("db.")
        || rel_lower.contains("schema")
        || rel_lower.contains("migration")
        || rel_lower.contains("entity")
        || rel_lower.contains("model")
        || rel_lower.contains("repository")
        || ext == "sql"
        || ext == "proto"
    {
        return ("data_layer", 92);
    }
    if rel_lower.contains("engine")
        || rel_lower.contains("service")
        || rel_lower.contains("rag")
        || rel_lower.contains("crypto")
        || rel_lower.contains("scanner")
        || rel_lower.contains("manager")
        || rel_lower.contains("worker")
        || rel_lower.contains("updater")
        || rel_lower.contains("utils/")
    {
        return ("core_logic", 95);
    }
    if rel_lower.contains("/views/") || rel_lower.contains("/pages/") || ext == "vue" || ext == "tsx" {
        return ("ui_view", 82);
    }
    if rel_lower.contains(".github/workflows") || name_lower == "dockerfile" || ext == "yml" || ext == "yaml" {
        return ("infra", 55);
    }
    if is_source_code_ext(ext) {
        return ("source", 74);
    }
    ("config", 40)
}

fn extract_code_signals(
    rel_path: &str,
    ext: &str,
    content: &str,
    api_endpoints: &mut Vec<String>,
    data_models: &mut Vec<String>,
) -> Vec<String> {
    let mut symbols = Vec::new();
    let mut push_sym = |s: String| {
        if !s.is_empty() && symbols.len() < 14 && !symbols.iter().any(|x| x == &s) {
            symbols.push(s);
        }
    };

    let lines: Vec<&str> = content.lines().collect();
    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") || trimmed.starts_with('#') && !trimmed.starts_with("#[") {
            continue;
        }

        // 1. Tauri commands / Rust
        if ext == "rs" {
            if trimmed.contains("#[tauri::command]") {
                // 向后找函数名
                for next in lines.iter().skip(idx + 1).take(4) {
                    let nt = next.trim();
                    if let Some(rest) = nt.strip_prefix("pub async fn ").or_else(|| nt.strip_prefix("pub fn ")) {
                        if let Some(fn_name) = rest.split('(').next() {
                            let ep = format!("tauri::command `{}` ({})", fn_name.trim(), rel_path);
                            if api_endpoints.len() < 60 && !api_endpoints.contains(&ep) {
                                api_endpoints.push(ep);
                            }
                            push_sym(format!("cmd:{}", fn_name.trim()));
                        }
                        break;
                    }
                }
            }
            if let Some(rest) = trimmed.strip_prefix("pub struct ") {
                if let Some(name) = rest.split(['{', '(', '<', ' ']).next() {
                    push_sym(format!("struct {}", name.trim()));
                }
            } else if let Some(rest) = trimmed
                .strip_prefix("pub async fn ")
                .or_else(|| trimmed.strip_prefix("pub fn "))
            {
                if let Some(name) = rest.split(['(', '<']).next() {
                    push_sym(format!("fn {}()", name.trim()));
                }
            }
        }

        // 2. SQL tables (also embedded inside Rust/Python/Java strings)
        let upper = trimmed.to_ascii_uppercase();
        if upper.contains("CREATE TABLE") || upper.contains("CREATE VIRTUAL TABLE") {
            let after = upper
                .split("CREATE VIRTUAL TABLE")
                .nth(1)
                .or_else(|| upper.split("CREATE TABLE").nth(1))
                .unwrap_or("");
            let cleaned = after
                .replace("IF NOT EXISTS", "")
                .trim()
                .to_string();
            if let Some(tbl_token) = cleaned.split(['(', ' ', ';']).find(|s| !s.is_empty()) {
                let model = format!("SQL Table `{}` ({})", tbl_token.to_lowercase(), rel_path);
                if data_models.len() < 40 && !data_models.contains(&model) {
                    data_models.push(model);
                }
                push_sym(format!("table:{}", tbl_token.to_lowercase()));
            }
        }

        // 3. Java / Kotlin annotations & classes
        if matches!(ext, "java" | "kt" | "kts") {
            for ann in [
                "@GetMapping",
                "@PostMapping",
                "@PutMapping",
                "@DeleteMapping",
                "@RequestMapping",
                "@PatchMapping",
            ] {
                if trimmed.starts_with(ann) {
                    let ep = format!("{trimmed} ({rel_path})");
                    if api_endpoints.len() < 60 && !api_endpoints.contains(&ep) {
                        api_endpoints.push(ep);
                    }
                    push_sym(trimmed.to_string());
                }
            }
            if trimmed.starts_with("@Entity") || trimmed.starts_with("@Table") {
                let model = format!("{trimmed} in {rel_path}");
                if data_models.len() < 40 && !data_models.contains(&model) {
                    data_models.push(model);
                }
            }
            if let Some(pos) = trimmed.find("class ").or_else(|| trimmed.find("interface ")) {
                let after = &trimmed[pos..];
                if let Some(tok) = after.split_whitespace().nth(1) {
                    push_sym(tok.trim_end_matches('{').to_string());
                }
            }
        }

        // 4. TS / JS / Vue
        if matches!(ext, "ts" | "tsx" | "js" | "jsx" | "vue") {
            if let Some(rest) = trimmed
                .strip_prefix("export async function ")
                .or_else(|| trimmed.strip_prefix("export function "))
            {
                if let Some(name) = rest.split(['(', '<']).next() {
                    push_sym(format!("export fn {}()", name.trim()));
                }
            } else if let Some(rest) = trimmed.strip_prefix("export interface ") {
                if let Some(name) = rest.split([' ', '{', '<']).next() {
                    let iface = name.trim();
                    push_sym(format!("interface {iface}"));
                    if data_models.len() < 40 {
                        let m = format!("interface `{iface}` ({rel_path})");
                        if !data_models.contains(&m) {
                            data_models.push(m);
                        }
                    }
                }
            } else if let Some(rest) = trimmed.strip_prefix("export class ") {
                if let Some(name) = rest.split([' ', '{', '<']).next() {
                    push_sym(format!("class {}", name.trim()));
                }
            } else if trimmed.contains("invoke<") || trimmed.contains("invoke(") {
                if let Some(start) = trimmed.find('\'') {
                    if let Some(end) = trimmed[start + 1..].find('\'') {
                        let cmd_name = &trimmed[start + 1..start + 1 + end];
                        if !cmd_name.is_empty() {
                            push_sym(format!("invoke:{cmd_name}"));
                        }
                    }
                }
            } else if trimmed.contains("router.get(")
                || trimmed.contains("router.post(")
                || trimmed.contains("app.get(")
                || trimmed.contains("app.post(")
            {
                let ep = format!("{} ({rel_path})", trimmed.chars().take(72).collect::<String>());
                if api_endpoints.len() < 60 && !api_endpoints.contains(&ep) {
                    api_endpoints.push(ep);
                }
            }
        }

        // 5. Python / Go
        if ext == "py" {
            if trimmed.starts_with("@app.") || trimmed.starts_with("@router.") {
                let ep = format!("{trimmed} ({rel_path})");
                if api_endpoints.len() < 60 && !api_endpoints.contains(&ep) {
                    api_endpoints.push(ep);
                }
            }
            if let Some(rest) = trimmed.strip_prefix("class ") {
                if let Some(name) = rest.split(['(', ':']).next() {
                    push_sym(format!("class {}", name.trim()));
                }
            } else if let Some(rest) = trimmed
                .strip_prefix("async def ")
                .or_else(|| trimmed.strip_prefix("def "))
            {
                if let Some(name) = rest.split('(').next() {
                    if !name.starts_with('_') {
                        push_sym(format!("def {}()", name.trim()));
                    }
                }
            }
        }

        if ext == "go" {
            if let Some(rest) = trimmed.strip_prefix("func ") {
                if let Some(sig) = rest.split('{').next() {
                    push_sym(format!("func {}", sig.trim().chars().take(48).collect::<String>()));
                }
            } else if trimmed.starts_with("type ") && trimmed.contains(" struct") {
                if let Some(name) = trimmed.strip_prefix("type ").and_then(|s| s.split_whitespace().next()) {
                    push_sym(format!("struct {name}"));
                    let m = format!("struct `{name}` ({rel_path})");
                    if data_models.len() < 40 && !data_models.contains(&m) {
                        data_models.push(m);
                    }
                }
            }
        }
    }

    symbols
}

fn build_code_snippet(content: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for line in content.lines() {
        let trimmed = line.trim();
        // 跳过超长纯导入行块过密部分仍保留结构
        if out.chars().count() + line.chars().count() + 1 > max_chars {
            break;
        }
        if trimmed.is_empty() && out.ends_with("\n\n") {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.trim().to_string()
}

fn read_git_commits(root: &Path) -> Vec<String> {
    let mut cmd = Command::new("git");
    cmd.args(["log", "-n", "25", "--oneline", "--no-decorate"])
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

struct WalkAccumulator<'a> {
    root: &'a Path,
    extra_ignored_dirs: &'a HashSet<String>,
    file_count: usize,
    total_lines: usize,
    lang_counts: HashMap<&'static str, (usize, usize)>,
    module_acc: BTreeMap<String, (usize, usize, HashMap<&'static str, usize>)>,
    tree_lines: Vec<String>,
    tech_stack: Vec<String>,
    manifest_files: Vec<String>,
    api_endpoints: Vec<String>,
    data_models: Vec<String>,
    candidates: Vec<ScannedFileDigest>,
}

fn scan_dir_recursive(dir: &Path, depth: usize, acc: &mut WalkAccumulator<'_>) {
    if depth > 10 || acc.file_count >= 10000 {
        return;
    }

    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    let mut items: Vec<_> = entries.flatten().collect();
    items.sort_by_key(|e| e.file_name());

    for entry in items {
        if acc.file_count >= 10000 {
            break;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let name_lower = name.to_lowercase();

        if path.is_dir() {
            if IGNORED_DIRS.iter().any(|&d| d.eq_ignore_ascii_case(&name))
                || acc.extra_ignored_dirs.contains(&name_lower)
            {
                continue;
            }
            if depth <= 4 && acc.tree_lines.len() < 180 {
                let indent = "  ".repeat(depth);
                acc.tree_lines.push(format!("{indent}{name}/"));
            }
            scan_dir_recursive(&path, depth + 1, acc);
        } else if path.is_file() {
            if IGNORED_LOCK_OR_NOISE_FILES.iter().any(|&f| f == name_lower) {
                continue;
            }

            let rel = path
                .strip_prefix(acc.root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let rel_lower = rel.to_lowercase();
            if is_secret_or_sensitive_file(&name_lower, &rel_lower) {
                continue;
            }

            acc.file_count += 1;

            if depth <= 3 && acc.tree_lines.len() < 180 {
                let indent = "  ".repeat(depth);
                acc.tree_lines.push(format!("{indent}{name}"));
            }

            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_lowercase())
                .unwrap_or_default();

            let lang_opt = map_ext_to_lang(&ext).or_else(|| {
                if name_lower == "dockerfile" {
                    Some("Docker")
                } else {
                    None
                }
            });

            let module_path = infer_module_path(&rel);
            let mut line_count = 0usize;

            if is_readable_text_ext(&ext, &name_lower) {
                if let Ok(meta) = fs::metadata(&path) {
                    if meta.len() <= 512 * 1024 {
                        if let Ok(text) = fs::read_to_string(&path) {
                            line_count = text.lines().count();
                            acc.total_lines += line_count;

                            if MANIFEST_NAMES.iter().any(|&m| m == name_lower) {
                                detect_tech_from_manifest(&name_lower, &text, &mut acc.tech_stack);
                                if !acc.manifest_files.contains(&rel) {
                                    acc.manifest_files.push(rel.clone());
                                }
                            }

                            let (category, base_score) = classify_file(&rel, &name_lower, &ext);
                            let symbols = extract_code_signals(
                                &rel,
                                &ext,
                                &text,
                                &mut acc.api_endpoints,
                                &mut acc.data_models,
                            );

                            // 信息密度加权：包含更多导出符号与合理长度的真实代码文件优先
                            let line_bonus = (line_count.min(400) / 25) as i32;
                            let sym_bonus = (symbols.len().min(10) * 3) as i32;
                            let final_score = base_score + line_bonus + sym_bonus;

                            if acc.candidates.len() < 400 || final_score >= 60 {
                                let snippet_budget = if category == "docs" { 650 } else { 1150 };
                                acc.candidates.push(ScannedFileDigest {
                                    relative_path: rel.clone(),
                                    module_path: module_path.clone(),
                                    category: category.to_string(),
                                    language: lang_opt.unwrap_or("Text").to_string(),
                                    line_count,
                                    symbols,
                                    snippet: build_code_snippet(&text, snippet_budget),
                                    score: final_score,
                                });
                            }
                        }
                    }
                }
            }

            if let Some(lang) = lang_opt {
                let entry = acc.lang_counts.entry(lang).or_insert((0, 0));
                entry.0 += 1;
                entry.1 += line_count;
            }

            let mod_entry = acc
                .module_acc
                .entry(module_path)
                .or_insert_with(|| (0, 0, HashMap::new()));
            mod_entry.0 += 1;
            mod_entry.1 += line_count;
            if let Some(lang) = lang_opt {
                *mod_entry.2.entry(lang).or_insert(0) += 1;
            }
        }
    }
}

fn select_balanced_core_files(mut candidates: Vec<ScannedFileDigest>, limit: usize) -> Vec<ScannedFileDigest> {
    candidates.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| b.line_count.cmp(&a.line_count)));

    let mut picked = Vec::new();
    let mut seen = HashSet::new();
    let mut per_module: HashMap<String, usize> = HashMap::new();
    let mut docs_count = 0usize;

    // 第一轮：按模块均衡选取，避免单一目录或文档垄断
    for item in &candidates {
        if picked.len() >= limit {
            break;
        }
        if item.category == "docs" && docs_count >= 2 {
            continue;
        }
        let mod_cnt = per_module.get(&item.module_path).copied().unwrap_or(0);
        if mod_cnt >= 4 {
            continue;
        }
        if seen.insert(item.relative_path.clone()) {
            *per_module.entry(item.module_path.clone()).or_insert(0) += 1;
            if item.category == "docs" {
                docs_count += 1;
            }
            picked.push(item.clone());
        }
    }

    // 第二轮：若尚未达到 limit，按总分补齐非文档核心代码
    for item in candidates {
        if picked.len() >= limit {
            break;
        }
        if item.category == "docs" && docs_count >= 2 {
            continue;
        }
        if seen.insert(item.relative_path.clone()) {
            if item.category == "docs" {
                docs_count += 1;
            }
            picked.push(item);
        }
    }

    picked
}

pub fn build_prompt_context(
    project_name: &str,
    root_path_str: &str,
    file_count: usize,
    total_lines: usize,
    tech_stack: &[String],
    languages: &[LangStat],
    modules: &[ModuleStat],
    directory_tree: &str,
    api_endpoints: &[String],
    data_models: &[String],
    git_commits: &[String],
    core_files: &[ScannedFileDigest],
) -> String {
    let mut ctx = String::new();
    ctx.push_str(&format!("## 全项目代码级扫描报告：{project_name}\n"));
    ctx.push_str(&format!("- 项目路径：{root_path_str}\n"));
    ctx.push_str(&format!(
        "- 工程规模：{file_count} 个文件，约 {total_lines} 行源码/配置，{} 个功能模块\n",
        modules.len()
    ));
    if !tech_stack.is_empty() {
        ctx.push_str(&format!("- 全栈技术栈：{}\n", tech_stack.join(" / ")));
    }
    if !languages.is_empty() {
        let lang_str = languages
            .iter()
            .map(|l| format!("{}({}文件/{}行)", l.language, l.count, l.lines))
            .collect::<Vec<_>>()
            .join(", ");
        ctx.push_str(&format!("- 语言与代码量分布：{lang_str}\n"));
    }

    if !modules.is_empty() {
        ctx.push_str("\n### 模块架构拆解\n");
        for m in modules.iter().take(18) {
            ctx.push_str(&format!(
                "- `{}` [{}]: {} 个文件, {} 行, 主语言 {}\n",
                m.path, m.role, m.file_count, m.line_count, m.primary_language
            ));
        }
    }

    if !directory_tree.is_empty() {
        ctx.push_str(&format!(
            "\n### 深层目录结构\n```\n{}\n```\n",
            directory_tree.chars().take(2400).collect::<String>()
        ));
    }

    if !api_endpoints.is_empty() {
        ctx.push_str("\n### 识别到的接口 / 命令 / 路由能力\n");
        for ep in api_endpoints.iter().take(35) {
            ctx.push_str(&format!("- {ep}\n"));
        }
    }

    if !data_models.is_empty() {
        ctx.push_str("\n### 识别到的数据模型与存储表结构\n");
        for dm in data_models.iter().take(25) {
            ctx.push_str(&format!("- {dm}\n"));
        }
    }

    if !git_commits.is_empty() {
        ctx.push_str("\n### 最近 Git 工程提交记录\n");
        for c in git_commits.iter().take(18) {
            ctx.push_str(&format!("- {c}\n"));
        }
    }

    if !core_files.is_empty() {
        ctx.push_str("\n### 跨模块核心源码与配置摘录（非仅 README）\n");
        for f in core_files {
            if ctx.chars().count() >= 17200 {
                break;
            }
            let sym_note = if f.symbols.is_empty() {
                String::new()
            } else {
                format!(" | 关键符号: {}", f.symbols.join(", "))
            };
            ctx.push_str(&format!(
                "#### {} [{} · {} · {}行{}]\n```\n{}\n```\n",
                f.relative_path,
                f.category,
                f.language,
                f.line_count,
                sym_note,
                f.snippet.chars().take(950).collect::<String>()
            ));
        }
    }

    ctx.chars().take(18000).collect()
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

    let extra_ignored_dirs = load_gitignore_dir_names(root);
    let mut acc = WalkAccumulator {
        root,
        extra_ignored_dirs: &extra_ignored_dirs,
        file_count: 0,
        total_lines: 0,
        lang_counts: HashMap::new(),
        module_acc: BTreeMap::new(),
        tree_lines: Vec::new(),
        tech_stack: Vec::new(),
        manifest_files: Vec::new(),
        api_endpoints: Vec::new(),
        data_models: Vec::new(),
        candidates: Vec::new(),
    };

    scan_dir_recursive(root, 0, &mut acc);

    let mut languages: Vec<LangStat> = acc
        .lang_counts
        .into_iter()
        .map(|(language, (count, lines))| LangStat {
            language: language.to_string(),
            count,
            lines,
        })
        .collect();
    languages.sort_by(|a, b| b.lines.cmp(&a.lines).then_with(|| b.count.cmp(&a.count)));
    languages.truncate(10);

    let mut modules: Vec<ModuleStat> = acc
        .module_acc
        .into_iter()
        .filter(|(_, (cnt, _, _))| *cnt > 0)
        .map(|(path, (file_count, line_count, lang_map))| {
            let primary_language = lang_map
                .into_iter()
                .max_by_key(|(_, c)| *c)
                .map(|(l, _)| l.to_string())
                .unwrap_or_else(|| "Mixed".to_string());
            let role = infer_module_role(&path, &primary_language);
            let name = path.split('/').last().unwrap_or(&path).to_string();
            ModuleStat {
                name,
                path,
                file_count,
                line_count,
                primary_language,
                role,
            }
        })
        .collect();
    modules.sort_by(|a, b| b.line_count.cmp(&a.line_count).then_with(|| b.file_count.cmp(&a.file_count)));
    modules.truncate(20);

    if acc.tech_stack.is_empty() {
        for l in languages.iter().take(4) {
            acc.tech_stack.push(l.language.clone());
        }
    }

    let git_commits = read_git_commits(root);
    let directory_tree = acc.tree_lines.join("\n");
    let core_files = select_balanced_core_files(acc.candidates, 22);

    let mut key_files = acc.manifest_files;
    for f in &core_files {
        if !key_files.contains(&f.relative_path) {
            key_files.push(f.relative_path.clone());
        }
    }

    let prompt_context = build_prompt_context(
        &project_name,
        root_path_str,
        acc.file_count,
        acc.total_lines,
        &acc.tech_stack,
        &languages,
        &modules,
        &directory_tree,
        &acc.api_endpoints,
        &acc.data_models,
        &git_commits,
        &core_files,
    );

    Ok(ProjectScanSummary {
        project_name,
        root_path: root_path_str.to_string(),
        file_count: acc.file_count,
        total_lines: acc.total_lines,
        languages,
        modules,
        tech_stack: acc.tech_stack,
        directory_tree,
        key_files,
        api_endpoints: acc.api_endpoints,
        data_models: acc.data_models,
        core_files,
        git_commits,
        prompt_context,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scan_project_scans_deep_source_modules_and_skips_ignored() {
        let tmp = std::env::temp_dir().join(format!(
            "zhimian_scan_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("src-tauri/src")).unwrap();
        fs::create_dir_all(tmp.join("src/views")).unwrap();
        fs::create_dir_all(tmp.join("node_modules/fake-pkg")).unwrap();

        fs::write(tmp.join("README.md"), "# Demo Project\nOnly short readme.").unwrap();
        fs::write(
            tmp.join("package.json"),
            r#"{"dependencies":{"vue":"3.5.0","element-plus":"2.9.0"}}"#,
        )
        .unwrap();
        fs::write(tmp.join(".env"), "SECRET_KEY=should_never_be_read").unwrap();
        fs::write(tmp.join("node_modules/fake-pkg/index.js"), "console.log(1);").unwrap();

        fs::write(
            tmp.join("src-tauri/src/commands.rs"),
            r#"
#[tauri::command]
pub async fn run_pipeline() -> Result<String, String> {
    Ok("ok".into())
}
pub struct PipelineEngine {
    pub workers: usize,
}
"#,
        )
        .unwrap();
        fs::write(
            tmp.join("src-tauri/src/db.rs"),
            "CREATE TABLE IF NOT EXISTS user_session (id INTEGER PRIMARY KEY);\n",
        )
        .unwrap();
        fs::write(
            tmp.join("src/views/DashboardView.vue"),
            "<script setup lang=\"ts\">\nexport function formatMetric(v: number) { return String(v); }\n</script>\n<template><div>Dashboard</div></template>\n",
        )
        .unwrap();

        let summary = scan_project(tmp.to_str().unwrap()).unwrap();
        assert!(summary.core_files.iter().any(|f| f.relative_path.ends_with("commands.rs")));
        assert!(summary.core_files.iter().any(|f| f.relative_path.ends_with("DashboardView.vue")));
        assert!(!summary.core_files.iter().any(|f| f.relative_path.contains("node_modules")));
        assert!(!summary.prompt_context.contains("should_never_be_read"));
        assert!(summary.api_endpoints.iter().any(|e| e.contains("run_pipeline")));
        assert!(summary.data_models.iter().any(|m| m.contains("user_session")));
        assert!(summary.modules.len() >= 2);

        let _ = fs::remove_dir_all(&tmp);
    }
}
