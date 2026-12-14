use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct DbState(pub Mutex<Connection>);
pub struct DbPathState(pub PathBuf);

pub fn init_db(data_dir: &Path) -> Result<Connection, String> {
    std::fs::create_dir_all(data_dir).map_err(|e| format!("创建数据目录失败: {e}"))?;
    let db_path = data_dir.join("zhimian.db");
    let conn = Connection::open(&db_path).map_err(|e| format!("打开 SQLite 数据库失败: {e}"))?;

    conn.execute_batch(
        r#"
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA temp_store = MEMORY;
        PRAGMA busy_timeout = 10000;
        PRAGMA foreign_keys = ON;

        CREATE TABLE IF NOT EXISTS ai_provider (
            id                INTEGER PRIMARY KEY AUTOINCREMENT,
            name              TEXT NOT NULL,
            provider_type     TEXT NOT NULL, -- openai_api | claude_code | codex | pi | custom_cli
            base_url          TEXT DEFAULT '',
            api_key_encrypted TEXT DEFAULT '',
            api_key_masked    TEXT DEFAULT '',
            model_name        TEXT DEFAULT '',
            cli_command       TEXT DEFAULT '',
            cli_args          TEXT DEFAULT '',
            working_dir       TEXT DEFAULT '',
            timeout_seconds   INTEGER NOT NULL DEFAULT 120,
            is_active         INTEGER NOT NULL DEFAULT 0,
            created_at        TEXT NOT NULL,
            updated_at        TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS interviewer (
            id              INTEGER PRIMARY KEY AUTOINCREMENT,
            name            TEXT NOT NULL,
            role_title      TEXT NOT NULL,
            difficulty      TEXT NOT NULL DEFAULT '中高级',
            avatar_emoji    TEXT NOT NULL DEFAULT '🧑‍💻',
            system_prompt   TEXT NOT NULL,
            dimensions_json TEXT NOT NULL DEFAULT '[]',
            max_rounds      INTEGER NOT NULL DEFAULT 10,
            tts_voice       TEXT NOT NULL DEFAULT 'zh-CN-YunxiNeural',
            tts_rate        TEXT NOT NULL DEFAULT '+0%',
            created_at      TEXT NOT NULL,
            updated_at      TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS knowledge_folder (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            parent_id   INTEGER NOT NULL DEFAULT 0,
            name        TEXT NOT NULL,
            full_path   TEXT NOT NULL,
            created_at  TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS knowledge_doc (
            id            INTEGER PRIMARY KEY AUTOINCREMENT,
            folder_id     INTEGER NOT NULL DEFAULT 0,
            file_name     TEXT NOT NULL,
            relative_path TEXT NOT NULL,
            file_type     TEXT NOT NULL,
            file_size     INTEGER NOT NULL DEFAULT 0,
            chunk_count   INTEGER NOT NULL DEFAULT 0,
            status        TEXT NOT NULL DEFAULT 'READY',
            created_at    TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS knowledge_chunk (
            id            INTEGER PRIMARY KEY AUTOINCREMENT,
            doc_id        INTEGER NOT NULL,
            chunk_index   INTEGER NOT NULL,
            heading_path  TEXT NOT NULL,
            content       TEXT NOT NULL,
            tokens_text   TEXT NOT NULL,
            created_at    TEXT NOT NULL,
            FOREIGN KEY (doc_id) REFERENCES knowledge_doc(id) ON DELETE CASCADE
        );

        CREATE VIRTUAL TABLE IF NOT EXISTS knowledge_fts USING fts5(
            chunk_id UNINDEXED,
            doc_id UNINDEXED,
            heading_path,
            tokens_text
        );

        CREATE TABLE IF NOT EXISTS interviewer_knowledge_rel (
            id             INTEGER PRIMARY KEY AUTOINCREMENT,
            interviewer_id INTEGER NOT NULL,
            target_type    TEXT NOT NULL, -- FOLDER | DOC
            target_id      INTEGER NOT NULL,
            FOREIGN KEY (interviewer_id) REFERENCES interviewer(id) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS interview_session (
            id              INTEGER PRIMARY KEY AUTOINCREMENT,
            interviewer_id  INTEGER NOT NULL,
            candidate_name  TEXT NOT NULL,
            resume_text     TEXT DEFAULT '',
            current_stage   TEXT NOT NULL DEFAULT 'OPENING',
            round_count     INTEGER NOT NULL DEFAULT 0,
            status          TEXT NOT NULL DEFAULT 'IN_PROGRESS',
            created_at      TEXT NOT NULL,
            updated_at      TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS interview_message (
            id             INTEGER PRIMARY KEY AUTOINCREMENT,
            session_id     INTEGER NOT NULL,
            role           TEXT NOT NULL, -- USER | ASSISTANT
            stage          TEXT NOT NULL,
            content        TEXT NOT NULL,
            citations_json TEXT NOT NULL DEFAULT '[]',
            created_at     TEXT NOT NULL,
            FOREIGN KEY (session_id) REFERENCES interview_session(id) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS interview_report (
            id                    INTEGER PRIMARY KEY AUTOINCREMENT,
            session_id            INTEGER NOT NULL UNIQUE,
            overall_score         INTEGER NOT NULL DEFAULT 75,
            recommendation        TEXT NOT NULL DEFAULT '建议进一步评估',
            dimension_scores_json TEXT NOT NULL DEFAULT '[]',
            report_markdown       TEXT NOT NULL,
            created_at            TEXT NOT NULL,
            FOREIGN KEY (session_id) REFERENCES interview_session(id) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS resume_doc (
            id                 INTEGER PRIMARY KEY AUTOINCREMENT,
            title              TEXT NOT NULL,
            target_role        TEXT NOT NULL DEFAULT '',
            target_jd          TEXT NOT NULL DEFAULT '',
            template_code      TEXT NOT NULL DEFAULT 'modern-minimal',
            theme_color        TEXT NOT NULL DEFAULT '#2563eb',
            current_version_id INTEGER,
            current_version_no INTEGER NOT NULL DEFAULT 1,
            created_at         TEXT NOT NULL,
            updated_at         TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS resume_version (
            id             INTEGER PRIMARY KEY AUTOINCREMENT,
            resume_id      INTEGER NOT NULL,
            version_no     INTEGER NOT NULL,
            version_tag    TEXT NOT NULL DEFAULT '',
            source_type    TEXT NOT NULL DEFAULT 'MANUAL_SAVE',
            template_code  TEXT NOT NULL DEFAULT 'modern-minimal',
            theme_color    TEXT NOT NULL DEFAULT '#2563eb',
            change_summary TEXT NOT NULL DEFAULT '',
            content_json   TEXT NOT NULL,
            created_at     TEXT NOT NULL,
            FOREIGN KEY (resume_id) REFERENCES resume_doc(id) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS quiz_session (
            id                INTEGER PRIMARY KEY AUTOINCREMENT,
            title             TEXT NOT NULL,
            difficulty        TEXT NOT NULL DEFAULT '中高级',
            focus_topic       TEXT NOT NULL DEFAULT '',
            resume_text       TEXT NOT NULL DEFAULT '',
            folder_id         INTEGER NOT NULL DEFAULT 0,
            matched_docs_json TEXT NOT NULL DEFAULT '[]',
            questions_json    TEXT NOT NULL DEFAULT '[]',
            states_json       TEXT NOT NULL DEFAULT '{}',
            active_index      INTEGER NOT NULL DEFAULT 0,
            created_at        TEXT NOT NULL,
            updated_at        TEXT NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_knowledge_folder_parent ON knowledge_folder(parent_id);
        CREATE INDEX IF NOT EXISTS idx_knowledge_doc_folder ON knowledge_doc(folder_id);
        CREATE INDEX IF NOT EXISTS idx_knowledge_doc_name ON knowledge_doc(file_name);
        CREATE INDEX IF NOT EXISTS idx_knowledge_chunk_doc ON knowledge_chunk(doc_id);
        CREATE INDEX IF NOT EXISTS idx_interview_msg_session ON interview_message(session_id);
        "#,
    )
    .map_err(|e| format!("初始化 SQLite 表结构失败: {e}"))?;

    seed_default_data(&conn)?;
    Ok(conn)
}

fn seed_default_data(conn: &Connection) -> Result<(), String> {
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM interviewer", [], |r| r.get(0))
        .unwrap_or(0);

    if count == 0 {
        let defaults = [
            (
                "林架构",
                "Java 资深后端架构面试官",
                "高级/架构",
                "🧑‍💻",
                "你是一位严谨、直击本质的一线大厂 Java 架构面试官。注重高并发、JVM 底层原理、MySQL 锁与索引、Redis 缓存架构及真实项目排障。每次只问一个聚焦问题，善于顺着候选人的回答层层追问到底层机制。",
                r#"["Java并发与JUC","JVM与性能调优","MySQL索引与事务","Redis高并发架构","系统设计"]"#,
                10,
                "zh-CN-YunxiNeural",
                "+0%",
            ),
            (
                "苏总监",
                "前端与跨端架构面试官",
                "中高级",
                "👩‍💼",
                "你是一位注重工程化与交互体验的前端技术总监。重点考察 TypeScript、Vue/React 原理、浏览器渲染性能、状态管理、微前端与桌面端跨平台架构。语气温和但追问深入。",
                r#"["框架响应式原理","浏览器渲染与性能","工程化与构建","复杂交互设计"]"#,
                8,
                "zh-CN-XiaoxiaoNeural",
                "+5%",
            ),
            (
                "陈算法",
                "AI 应用与 Agent 工程面试官",
                "中高级",
                "🤖",
                "你是一位专注大模型应用落地的 AI 架构师。重点考察 RAG 检索优化、Agent 状态机编排、Prompt 工程、上下文压缩与评测体系，重视真实工程权衡与幻觉治理。",
                r#"["RAG检索架构","Agent编排与工具调用","Prompt与评测","高可用与成本优化"]"#,
                8,
                "zh-CN-YunjianNeural",
                "+0%",
            ),
        ];

        for d in defaults {
            conn.execute(
                "INSERT INTO interviewer (name, role_title, difficulty, avatar_emoji, system_prompt, dimensions_json, max_rounds, tts_voice, tts_rate, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                rusqlite::params![d.0, d.1, d.2, d.3, d.4, d.5, d.6, d.7, d.8, now, now],
            )
            .map_err(|e| format!("初始化默认面试官失败: {e}"))?;
        }
    }

    Ok(())
}
