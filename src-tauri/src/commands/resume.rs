use super::*;

// ============================================================
// 5. 简历工坊（结构化编辑、AI STAR 生成、AI 诊断、版本快照）
// ============================================================

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumeVersionItem {
    pub id: i64,
    pub resume_id: i64,
    pub version_no: i64,
    pub version_tag: String,
    pub source_type: String,
    pub template_code: String,
    pub theme_color: String,
    pub change_summary: String,
    pub content_json: String,
    pub created_at: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumeSummary {
    pub id: i64,
    pub title: String,
    pub target_role: String,
    pub target_jd: String,
    pub template_code: String,
    pub theme_color: String,
    pub current_version_id: Option<i64>,
    pub current_version_no: i64,
    pub updated_at: String,
    pub versions: Vec<ResumeVersionItem>,
}

fn default_resume_content_json() -> String {
    serde_json::json!({
        "basicInfo": {
            "name": "候选人姓名",
            "title": "高级 Java 后端开发工程师",
            "yearsOfExp": "5年经验",
            "location": "上海",
            "phone": "联系电话待填",
            "email": "电子邮箱待填",
            "website": "个人技术主页待填"
        },
        "summary": "5年高并发分布式后端架构经验，主导过千万级日活交易链路与缓存体系重构，擅长 Java 21、Spring Boot、MySQL 与 Redis 深度调优。",
        "skillGroups": [
            { "category": "后端核心", "items": ["Java 21", "Spring Boot 3", "MyBatis-Plus", "Netty", "JVM 调优"] },
            { "category": "存储与中间件", "items": ["MySQL 8 / InnoDB", "Redis Cluster", "Kafka", "SQLite FTS5"] }
        ],
        "workExperiences": [
            {
                "company": "示例科技有限公司",
                "role": "资深后端工程师",
                "period": "2022.06 - 至今",
                "highlights": [
                    "主导核心订单与库存系统高并发改造，通过多级缓存与分段锁将峰值 QPS 从 3,500 提升至 18,000，P99 延迟下降 62%。",
                    "建立 SQL 慢查询治理与索引规范，核心报表查询耗时由 4.2s 降至 180ms。"
                ]
            }
        ],
        "projectExperiences": [
            {
                "name": "高可用分布式交易与风控引擎",
                "role": "核心负责人",
                "period": "2023.03 - 2024.11",
                "techStack": "Java 21 / Spring Boot / Redis / Kafka / MySQL",
                "projectDir": "",
                "description": "面向千万级用户的实时交易路由与异步削峰平台。",
                "highlights": [
                    "设计本地缓存 + Redis + 布隆过滤器防击穿体系，大促期间缓存命中率稳定在 99.4%。",
                    "基于 Redisson 看门狗与幂等状态机解决跨服务并发扣减一致性问题，零资损上线。"
                ]
            }
        ],
        "educations": [
            { "school": "示例大学", "major": "计算机科学与技术", "degree": "本科", "period": "2017 - 2021", "honors": "校级一等奖学金" }
        ],
        "certifications": ["系统架构设计师（软考高级）"]
    })
    .to_string()
}

#[tauri::command]
pub fn list_resumes(db: State<DbState>) -> Result<Vec<ResumeSummary>, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let mut stmt = conn
        .prepare("SELECT id, title, target_role, target_jd, template_code, theme_color, current_version_id, current_version_no, updated_at FROM resume_doc ORDER BY id DESC")
        .map_err(|e| e.to_string())?;
    let raw: Vec<(i64, String, String, String, String, String, Option<i64>, i64, String)> = stmt
        .query_map([], |r| {
            Ok((
                r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?,
                r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?,
            ))
        })
        .map_err(|e| e.to_string())?
        .flatten()
        .collect();

    let mut out = Vec::new();
    for r in raw {
        let mut vstmt = conn
            .prepare("SELECT id, resume_id, version_no, version_tag, source_type, template_code, theme_color, change_summary, content_json, created_at FROM resume_version WHERE resume_id = ?1 ORDER BY version_no DESC")
            .map_err(|e| e.to_string())?;
        let versions = vstmt
            .query_map(params![r.0], |vr| {
                Ok(ResumeVersionItem {
                    id: vr.get(0)?,
                    resume_id: vr.get(1)?,
                    version_no: vr.get(2)?,
                    version_tag: vr.get(3)?,
                    source_type: vr.get(4)?,
                    template_code: vr.get(5)?,
                    theme_color: vr.get(6)?,
                    change_summary: vr.get(7)?,
                    content_json: vr.get(8)?,
                    created_at: vr.get(9)?,
                })
            })
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();

        out.push(ResumeSummary {
            id: r.0,
            title: r.1,
            target_role: r.2,
            target_jd: r.3,
            template_code: r.4,
            theme_color: r.5,
            current_version_id: r.6,
            current_version_no: r.7,
            updated_at: r.8,
            versions,
        });
    }
    Ok(out)
}

#[tauri::command]
pub fn create_resume(
    db: State<DbState>,
    title: String,
    target_role: String,
    content_json: Option<String>,
    source_type: Option<String>,
) -> Result<i64, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let now = now_str();
    let content = content_json.unwrap_or_else(default_resume_content_json);
    let src = source_type.unwrap_or_else(|| "MANUAL_SAVE".to_string());

    conn.execute(
        "INSERT INTO resume_doc (title, target_role, target_jd, template_code, theme_color, current_version_no, created_at, updated_at)
         VALUES (?1, ?2, '', 'modern-minimal', '#2563eb', 1, ?3, ?4)",
        params![title.trim(), target_role.trim(), now, now],
    )
    .map_err(|e| e.to_string())?;
    let rid = conn.last_insert_rowid();

    conn.execute(
        "INSERT INTO resume_version (resume_id, version_no, version_tag, source_type, template_code, theme_color, change_summary, content_json, created_at)
         VALUES (?1, 1, '初始版本', ?2, 'modern-minimal', '#2563eb', '创建初始简历', ?3, ?4)",
        params![rid, src, content, now],
    )
    .map_err(|e| e.to_string())?;
    let vid = conn.last_insert_rowid();

    conn.execute(
        "UPDATE resume_doc SET current_version_id = ?1 WHERE id = ?2",
        params![vid, rid],
    )
    .map_err(|e| e.to_string())?;
    Ok(rid)
}

#[tauri::command]
pub fn save_resume_version(
    db: State<DbState>,
    resume_id: i64,
    title: String,
    target_role: String,
    target_jd: String,
    template_code: String,
    theme_color: String,
    version_tag: String,
    change_summary: String,
    source_type: String,
    content_json: String,
    create_new_version: bool,
) -> Result<i64, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let now = now_str();
    let (cur_vid, cur_vno): (Option<i64>, i64) = conn
        .query_row(
            "SELECT current_version_id, current_version_no FROM resume_doc WHERE id = ?1",
            params![resume_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| "简历不存在".to_string())?;

    let (next_vid, next_vno) = if create_new_version || cur_vid.is_none() {
        let vno = cur_vno + 1;
        conn.execute(
            "INSERT INTO resume_version (resume_id, version_no, version_tag, source_type, template_code, theme_color, change_summary, content_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                resume_id, vno, version_tag, source_type, template_code, theme_color,
                change_summary, content_json, now
            ],
        )
        .map_err(|e| e.to_string())?;
        (conn.last_insert_rowid(), vno)
    } else {
        let vid = cur_vid.unwrap();
        conn.execute(
            "UPDATE resume_version SET template_code=?1, theme_color=?2, content_json=?3 WHERE id=?4",
            params![template_code, theme_color, content_json, vid],
        )
        .map_err(|e| e.to_string())?;
        (vid, cur_vno)
    };

    conn.execute(
        "UPDATE resume_doc SET title=?1, target_role=?2, target_jd=?3, template_code=?4, theme_color=?5, current_version_id=?6, current_version_no=?7, updated_at=?8 WHERE id=?9",
        params![
            title, target_role, target_jd, template_code, theme_color, next_vid, next_vno, now, resume_id
        ],
    )
    .map_err(|e| e.to_string())?;

    Ok(next_vid)
}

#[tauri::command]
pub fn rollback_resume_version(
    db: State<DbState>,
    resume_id: i64,
    target_version_id: i64,
) -> Result<i64, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let now = now_str();
    let (vno_old, tpl, color, content): (i64, String, String, String) = conn
        .query_row(
            "SELECT version_no, template_code, theme_color, content_json FROM resume_version WHERE id = ?1 AND resume_id = ?2",
            params![target_version_id, resume_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .map_err(|_| "目标版本不存在".to_string())?;
    let cur_vno: i64 = conn
        .query_row(
            "SELECT current_version_no FROM resume_doc WHERE id = ?1",
            params![resume_id],
            |r| r.get(0),
        )
        .unwrap_or(1);
    let next_vno = cur_vno + 1;

    conn.execute(
        "INSERT INTO resume_version (resume_id, version_no, version_tag, source_type, template_code, theme_color, change_summary, content_json, created_at)
         VALUES (?1, ?2, ?3, 'ROLLBACK', ?4, ?5, ?6, ?7, ?8)",
        params![
            resume_id,
            next_vno,
            format!("回滚自 v{vno_old}"),
            tpl,
            color,
            format!("基于历史版本 v{vno_old} 无损回滚生成"),
            content,
            now
        ],
    )
    .map_err(|e| e.to_string())?;
    let next_vid = conn.last_insert_rowid();

    conn.execute(
        "UPDATE resume_doc SET template_code=?1, theme_color=?2, current_version_id=?3, current_version_no=?4, updated_at=?5 WHERE id=?6",
        params![tpl, color, next_vid, next_vno, now, resume_id],
    )
    .map_err(|e| e.to_string())?;

    Ok(next_vid)
}

#[tauri::command]
pub fn delete_resume(db: State<DbState>, resume_id: i64) -> Result<(), String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    conn.execute("DELETE FROM resume_doc WHERE id = ?1", params![resume_id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub(crate) fn extract_json_block(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(start) = trimmed.find("```json") {
        let after = &trimmed[start + 7..];
        if let Some(end) = after.find("```") {
            return after[..end].trim();
        }
    }
    if let Some(start) = trimmed.find('{') {
        if let Some(end) = trimmed.rfind('}') {
            if end > start {
                return &trimmed[start..=end];
            }
        }
    }
    trimmed
}

#[tauri::command]
pub async fn ai_generate_resume(
    app: AppHandle,
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    streams: State<'_, ActiveStreamsState>,
    title: String,
    target_role: String,
    target_jd: String,
    raw_background: String,
) -> Result<i64, String> {
    let provider = load_active_runtime_provider(&db, &crypto)?;
    let prompt = format!(
        "请根据候选人背景与项目工程资料按 STAR 法则生成一份专业、架构清晰、量化成果突出的结构化简历，并严格只输出一个合法 JSON 对象（不要输出任何额外说明），结构如下：
{{\"basicInfo\":{{\"name\":\"\",\"title\":\"\",\"yearsOfExp\":\"\",\"location\":\"\",\"phone\":\"\",\"email\":\"\",\"website\":\"\"}},\"summary\":\"\",\"skillGroups\":[{{\"category\":\"\",\"items\":[\"\"]}}],\"workExperiences\":[{{\"company\":\"\",\"role\":\"\",\"period\":\"\",\"highlights\":[\"\"]}}],\"projectExperiences\":[{{\"name\":\"\",\"role\":\"\",\"period\":\"\",\"techStack\":\"\",\"description\":\"\",\"highlights\":[\"\"]}}],\"educations\":[{{\"school\":\"\",\"major\":\"\",\"degree\":\"\",\"period\":\"\",\"honors\":\"\"}}],\"certifications\":[\"\"]}}

要求：
- 若下方包含「全项目代码级扫描报告」，请综合所有扫描到的模块架构、技术栈、接口能力、数据模型与核心源码机制（如并发、存储、检索、加密、流式处理、前后端分层等）进行深度提炼，禁止只复述 README 文档的片面描述。
- 对真实工程规模（文件数、代码行数、接口数、模块数）可转化为客观、不夸大的量化成果表达。

目标岗位：{target_role}
目标 JD：{target_jd}
候选人背景与工程资料：
{}",
        raw_background.chars().take(18000).collect::<String>()
    );

    let (_guard, cancel_rx) = register_stream(&streams, "resume-generate");
    let app_clone = app.clone();
    let reply = ai_engine::stream_chat_with_cancel(
        &provider,
        &[
            ChatMessage {
                role: "system".to_string(),
                content: "你是资深技术简历优化专家与系统架构师，擅长从完整代码仓库中提炼工程亮点，只输出严格合法的 JSON。".to_string(),
            },
            ChatMessage {
                role: "user".to_string(),
                content: prompt,
            },
        ],
        0.5,
        Some(cancel_rx),
        move |delta| {
            let _ = app_clone.emit(
                "resume-generate-stream",
                TextStreamDelta {
                    delta: delta.to_string(),
                },
            );
        },
    )
    .await?;

    let json_str = extract_json_block(&reply);
    let parsed: serde_json::Value = serde_json::from_str(json_str)
        .map_err(|e| format!("AI 返回的简历 JSON 格式异常，请重试: {e}"))?;

    let final_title = if title.trim().is_empty() {
        format!("{}-AI生成版", target_role.trim())
    } else {
        title.trim().to_string()
    };

    create_resume(
        db,
        final_title,
        target_role,
        Some(parsed.to_string()),
        Some("AI_GENERATE".to_string()),
    )
}

#[tauri::command]
pub async fn ai_optimize_resume(
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    target_role: String,
    target_jd: String,
    content_json: String,
) -> Result<serde_json::Value, String> {
    let provider = load_active_runtime_provider(&db, &crypto)?;
    let prompt = format!(
        "请对以下结构化简历结合目标岗位与 JD 进行深度 ATS 诊断，并给出 3-5 条具体的逐句 STAR 改写建议。严格只输出一个 JSON 对象：
{{\"diagnosisScore\":82,\"summaryComment\":\"总体点评\",\"missingKeywords\":[\"关键词1\"],\"suggestions\":[{{\"id\":\"s1\",\"section\":\"工作经历\",\"label\":\"建议标题\",\"reason\":\"优化原因\",\"before\":\"原句\",\"after\":\"STAR 量化改写后的句子\"}}]}}

目标岗位：{target_role}
目标 JD：{target_jd}
当前简历 JSON：{content_json}"
    );

    let reply = ai_engine::chat_complete(
        &provider,
        &[
            ChatMessage {
                role: "system".to_string(),
                content: "你是资深大厂面试官与简历顾问，只输出严格合法的 JSON。".to_string(),
            },
            ChatMessage {
                role: "user".to_string(),
                content: prompt,
            },
        ],
        0.4,
    )
    .await?;

    let json_str = extract_json_block(&reply);
    serde_json::from_str(json_str)
        .map_err(|e| format!("AI 诊断结果 JSON 解析失败，请重试: {e}"))
}

#[tauri::command]
pub fn read_local_text_file(path: String) -> Result<String, String> {
    std::fs::read_to_string(&path).map_err(|e| format!("读取本地文件失败: {e}"))
}

#[tauri::command]
pub fn save_text_file(path: String, content: String) -> Result<(), String> {
    std::fs::write(&path, content).map_err(|e| format!("写入本地文件失败: {e}"))
}

#[tauri::command]
pub async fn save_binary_file(path: String, base64_data: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        use base64::Engine as _;
        let trimmed_path = path.trim();
        if trimmed_path.is_empty() {
            return Err("保存路径不能为空".to_string());
        }
        if base64_data.len() > 40 * 1024 * 1024 {
            return Err("导出文件体积超过 30MB 限制".to_string());
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(base64_data.trim())
            .map_err(|e| format!("二进制内容 Base64 解码失败: {e}"))?;
        let target = std::path::Path::new(trimmed_path);
        if let Some(parent) = target.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| format!("创建目标目录失败: {e}"))?;
            }
        }
        std::fs::write(target, bytes).map_err(|e| format!("写入二进制文件失败: {e}"))
    })
    .await
    .map_err(|e| format!("后台保存二进制文件任务异常: {e}"))?
}

