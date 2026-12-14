-- 1. 用户表
CREATE TABLE IF NOT EXISTS sys_user (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    username TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    salt TEXT NOT NULL,
    nickname TEXT NOT NULL,
    role TEXT NOT NULL DEFAULT 'USER',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

-- 2. 多面试官配置表
CREATE TABLE IF NOT EXISTS interviewer (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    role_title TEXT NOT NULL,
    difficulty TEXT NOT NULL DEFAULT '中级',
    avatar_emoji TEXT NOT NULL DEFAULT '🧑‍💻',
    system_prompt TEXT NOT NULL,
    dimensions_json TEXT NOT NULL DEFAULT '[]',
    max_rounds INTEGER NOT NULL DEFAULT 10,
    tts_voice TEXT NOT NULL DEFAULT 'zh-CN-YunxiNeural',
    tts_rate TEXT NOT NULL DEFAULT '+0%',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

-- 3. 树形资料目录表
CREATE TABLE IF NOT EXISTS knowledge_folder (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    parent_id INTEGER NOT NULL DEFAULT 0,
    name TEXT NOT NULL,
    full_path TEXT NOT NULL,
    source_archive TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_knowledge_folder_parent ON knowledge_folder(parent_id);

-- 4. 资料文档表
CREATE TABLE IF NOT EXISTS knowledge_doc (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    folder_id INTEGER NOT NULL DEFAULT 0,
    title TEXT NOT NULL,
    file_name TEXT NOT NULL,
    relative_path TEXT NOT NULL,
    file_type TEXT NOT NULL,
    file_size INTEGER NOT NULL DEFAULT 0,
    file_hash TEXT,
    storage_path TEXT NOT NULL,
    toc_json TEXT NOT NULL DEFAULT '[]',
    chunk_count INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'READY',
    error_msg TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_knowledge_doc_folder ON knowledge_doc(folder_id);
CREATE INDEX IF NOT EXISTS idx_knowledge_doc_hash ON knowledge_doc(file_hash);

-- 5. 文档切片表
CREATE TABLE IF NOT EXISTS knowledge_chunk (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    doc_id INTEGER NOT NULL,
    chunk_index INTEGER NOT NULL,
    heading_path TEXT NOT NULL DEFAULT '',
    content TEXT NOT NULL,
    tokenized_content TEXT NOT NULL,
    char_count INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_knowledge_chunk_doc ON knowledge_chunk(doc_id, chunk_index);

-- 6. SQLite FTS5 无向量全文检索虚拟表
CREATE VIRTUAL TABLE IF NOT EXISTS knowledge_chunk_fts USING fts5(
    chunk_id UNINDEXED,
    doc_id UNINDEXED,
    heading_path_tokens,
    tokenized_content
);

-- 7. 大文件分片上传断点续传任务表
CREATE TABLE IF NOT EXISTS upload_task (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    file_hash TEXT NOT NULL UNIQUE,
    file_name TEXT NOT NULL,
    file_size INTEGER NOT NULL,
    chunk_size INTEGER NOT NULL,
    total_chunks INTEGER NOT NULL,
    uploaded_chunks_json TEXT NOT NULL DEFAULT '[]',
    target_folder_id INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'UPLOADING',
    error_msg TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

-- 8. 面试官 <-> 资料/目录多对多绑定表
CREATE TABLE IF NOT EXISTS interviewer_knowledge_rel (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    interviewer_id INTEGER NOT NULL,
    target_type TEXT NOT NULL,
    target_id INTEGER NOT NULL,
    created_at TEXT NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS uk_interviewer_knowledge ON interviewer_knowledge_rel(interviewer_id, target_type, target_id);

-- 9. 面试会话表
CREATE TABLE IF NOT EXISTS interview_session (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL,
    interviewer_id INTEGER NOT NULL,
    candidate_name TEXT NOT NULL,
    resume_id INTEGER,
    resume_version_id INTEGER,
    resume_text TEXT,
    current_stage TEXT NOT NULL DEFAULT 'OPENING',
    round_count INTEGER NOT NULL DEFAULT 0,
    follow_up_count INTEGER NOT NULL DEFAULT 0,
    stage_summary TEXT DEFAULT '',
    status TEXT NOT NULL DEFAULT 'IN_PROGRESS',
    created_at TEXT NOT NULL,
    finished_at TEXT
);
CREATE INDEX IF NOT EXISTS idx_interview_session_user ON interview_session(user_id, created_at);

-- 10. 面试对话流水表
CREATE TABLE IF NOT EXISTS interview_message (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id INTEGER NOT NULL,
    stage TEXT NOT NULL,
    role TEXT NOT NULL,
    content TEXT NOT NULL,
    agent_action TEXT,
    thought_json TEXT,
    cited_chunk_ids_json TEXT DEFAULT '[]',
    tts_audio_path TEXT,
    prompt_tokens INTEGER DEFAULT 0,
    completion_tokens INTEGER DEFAULT 0,
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_interview_message_session ON interview_message(session_id, id);

-- 11. 逐题暗中评估表
CREATE TABLE IF NOT EXISTS question_evaluation (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id INTEGER NOT NULL,
    stage TEXT NOT NULL,
    dimension TEXT NOT NULL,
    question_summary TEXT NOT NULL,
    score INTEGER NOT NULL,
    strengths TEXT,
    weaknesses TEXT,
    cited_chunk_ids_json TEXT DEFAULT '[]',
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_question_eval_session ON question_evaluation(session_id);

-- 12. 最终面试复盘报告表
CREATE TABLE IF NOT EXISTS interview_report (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id INTEGER NOT NULL UNIQUE,
    overall_score INTEGER NOT NULL,
    recommendation TEXT NOT NULL,
    dimension_scores_json TEXT NOT NULL DEFAULT '[]',
    report_markdown TEXT NOT NULL,
    created_at TEXT NOT NULL
);

-- 13. 简历主表
CREATE TABLE IF NOT EXISTS resume_doc (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL,
    title TEXT NOT NULL,
    target_role TEXT,
    target_jd TEXT,
    template_code TEXT NOT NULL DEFAULT 'modern-minimal',
    theme_color TEXT NOT NULL DEFAULT '#2563eb',
    current_version_no INTEGER NOT NULL DEFAULT 1,
    current_version_id INTEGER,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

-- 14. 简历不可变版本快照表
CREATE TABLE IF NOT EXISTS resume_version (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    resume_id INTEGER NOT NULL,
    version_no INTEGER NOT NULL,
    version_tag TEXT,
    source_type TEXT NOT NULL DEFAULT 'MANUAL_SAVE',
    change_summary TEXT,
    template_code TEXT NOT NULL,
    theme_color TEXT NOT NULL,
    content_json TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_resume_version_doc ON resume_version(resume_id, version_no);

-- 15. 简历 AI 诊断与优化日志表
CREATE TABLE IF NOT EXISTS resume_optimization_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    resume_id INTEGER NOT NULL,
    version_id INTEGER,
    diagnosis_score INTEGER NOT NULL DEFAULT 0,
    diagnosis_json TEXT NOT NULL,
    diff_suggestions_json TEXT NOT NULL,
    created_at TEXT NOT NULL
);

-- 16. 大模型加密配置表（API Key 使用 AES-256-GCM 密文存储）
CREATE TABLE IF NOT EXISTS llm_config (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    provider_name TEXT NOT NULL,
    base_url TEXT NOT NULL,
    api_key_encrypted TEXT NOT NULL,
    api_key_masked TEXT NOT NULL,
    model_name TEXT NOT NULL,
    timeout_seconds INTEGER NOT NULL DEFAULT 120,
    is_active INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_llm_config_active ON llm_config(is_active);
