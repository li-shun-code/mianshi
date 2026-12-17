use super::*;

// ============================================================
// 4. 面试 Agent 状态机、流式对话与复盘报告
// ============================================================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageView {
    pub id: i64,
    pub role: String,
    pub stage: String,
    pub content: String,
    pub citations: Vec<RagHit>,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InterviewSessionDetail {
    pub session_id: i64,
    pub interviewer: InterviewerView,
    pub candidate_name: String,
    pub resume_text: String,
    pub current_stage: String,
    pub round_count: i64,
    pub status: String,
    pub messages: Vec<MessageView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct StreamEventPayload {
    session_id: i64,
    delta: String,
}

fn next_stage(round: i64, max_rounds: i64) -> &'static str {
    if round <= 1 {
        "PROJECT_DEEP_DIVE"
    } else if round <= (max_rounds / 2).max(3) {
        "TECH_FOUNDATION"
    } else if round < max_rounds - 1 {
        "SCENARIO_DESIGN"
    } else if round < max_rounds {
        "CANDIDATE_QA"
    } else {
        "FINISHED"
    }
}

#[tauri::command]
pub async fn start_interview(
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    interviewer_id: i64,
    candidate_name: String,
    resume_text: String,
) -> Result<i64, String> {
    // 校验已配置并启用 AI 引擎，再毫秒级建档进入面试间，开场白改为页面内异步流式输出
    let _ = load_active_runtime_provider(&db, &crypto)?;
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let exists: bool = conn
        .query_row(
            "SELECT 1 FROM interviewer WHERE id = ?1",
            params![interviewer_id],
            |_| Ok(true),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .unwrap_or(false);
    if !exists {
        return Err("未找到指定面试官".to_string());
    }
    let cname = if candidate_name.trim().is_empty() {
        "候选人".to_string()
    } else {
        candidate_name.trim().to_string()
    };

    let now = now_str();
    conn.execute(
        "INSERT INTO interview_session (interviewer_id, candidate_name, resume_text, current_stage, round_count, status, created_at, updated_at)
         VALUES (?1, ?2, ?3, 'OPENING', 0, 'IN_PROGRESS', ?4, ?5)",
        params![interviewer_id, cname, resume_text, now, now],
    )
    .map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
}

#[tauri::command]
pub async fn generate_interview_opening(
    app: AppHandle,
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    streams: State<'_, ActiveStreamsState>,
    session_id: i64,
) -> Result<String, String> {
    let provider = load_active_runtime_provider(&db, &crypto)?;
    let (existing_opening, iname, irole, iprompt, candidate, resume_text) = {
        let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
        let existing: Option<String> = conn
            .query_row(
                "SELECT content FROM interview_message WHERE session_id = ?1 ORDER BY id ASC LIMIT 1",
                params![session_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        let (interviewer_id, cname, rtext): (i64, String, String) = conn
            .query_row(
                "SELECT interviewer_id, candidate_name, resume_text FROM interview_session WHERE id = ?1",
                params![session_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(|_| "未找到该面试会话".to_string())?;

        let (iname, irole, iprompt): (String, String, String) = conn
            .query_row(
                "SELECT name, role_title, system_prompt FROM interviewer WHERE id = ?1",
                params![interviewer_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(|_| "未找到指定面试官".to_string())?;

        (existing, iname, irole, iprompt, cname, rtext)
    };

    if let Some(content) = existing_opening {
        return Ok(content);
    }

    let sys = format!(
        "{iprompt}\n你是 {iname}（{irole}）。现在面试刚开始（开场破冰阶段），请用自然专业的一句话向候选人「{candidate}」打招呼，并结合其简历背景提出第一个开场问题（不超过120字）。"
    );
    let user_ctx = if resume_text.trim().is_empty() {
        "候选人未提供简历，请直接请候选人做简短自我介绍并分享最拿手的一个项目。".to_string()
    } else {
        format!(
            "候选人简历摘要如下：\n{}",
            resume_text.chars().take(1800).collect::<String>()
        )
    };

    let (_guard, cancel_rx) = register_stream(&streams, format!("interview:{session_id}"));
    let sid = session_id;
    let app_clone = app.clone();
    let opening = ai_engine::stream_chat_with_cancel(
        &provider,
        &[
            ChatMessage { role: "system".to_string(), content: sys },
            ChatMessage { role: "user".to_string(), content: user_ctx },
        ],
        0.7,
        Some(cancel_rx),
        move |delta| {
            let _ = app_clone.emit(
                "interview-stream",
                StreamEventPayload {
                    session_id: sid,
                    delta: delta.to_string(),
                },
            );
        },
    )
    .await?;

    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let now = now_str();
    conn.execute(
        "INSERT INTO interview_message (session_id, role, stage, content, citations_json, created_at)
         VALUES (?1, 'ASSISTANT', 'OPENING', ?2, '[]', ?3)",
        params![session_id, opening.trim(), now],
    )
    .map_err(|e| e.to_string())?;

    Ok(opening.trim().to_string())
}

#[tauri::command]
pub fn get_interview_session(
    db: State<DbState>,
    session_id: i64,
) -> Result<InterviewSessionDetail, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let interviewers = query_interviewers(&conn)?;

    let (interviewer_id, candidate_name, resume_text, current_stage, round_count, status): (
        i64, String, String, String, i64, String,
    ) = conn
        .query_row(
            "SELECT interviewer_id, candidate_name, resume_text, current_stage, round_count, status FROM interview_session WHERE id = ?1",
            params![session_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .map_err(|_| "未找到该面试会话".to_string())?;

    let interviewer = interviewers
        .into_iter()
        .find(|i| i.id == interviewer_id)
        .ok_or_else(|| "对应面试官已被删除".to_string())?;

    let mut stmt = conn
        .prepare("SELECT id, role, stage, content, citations_json, created_at FROM interview_message WHERE session_id = ?1 ORDER BY id ASC")
        .map_err(|e| e.to_string())?;
    let messages = stmt
        .query_map(params![session_id], |r| {
            let cjson: String = r.get(4)?;
            let citations: Vec<RagHit> = serde_json::from_str(&cjson).unwrap_or_default();
            Ok(MessageView {
                id: r.get(0)?,
                role: r.get(1)?,
                stage: r.get(2)?,
                content: r.get(3)?,
                citations,
                created_at: r.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?
        .flatten()
        .collect();

    Ok(InterviewSessionDetail {
        session_id,
        interviewer,
        candidate_name,
        resume_text,
        current_stage,
        round_count,
        status,
        messages,
    })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatTurnResult {
    pub reply: String,
    pub stage: String,
    pub round_count: i64,
    pub finished: bool,
    pub citations: Vec<RagHit>,
}

async fn run_interview_turn_reply(
    app: &AppHandle,
    db: &State<'_, DbState>,
    streams: &State<'_, ActiveStreamsState>,
    provider: &RuntimeProvider,
    session_id: i64,
    new_user_content: Option<&str>,
) -> Result<ChatTurnResult, String> {
    let (stage, next_round, max_rounds, citations, messages_for_llm) = {
        let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
        let (interviewer_id, resume_text, round_count): (i64, String, i64) = conn
            .query_row(
                "SELECT interviewer_id, resume_text, round_count FROM interview_session WHERE id = ?1",
                params![session_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(|_| "面试会话不存在".to_string())?;

        let (iname, irole, iprompt, max_rounds): (String, String, String, i64) = conn
            .query_row(
                "SELECT name, role_title, system_prompt, max_rounds FROM interviewer WHERE id = ?1",
                params![interviewer_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .map_err(|_| "面试官不存在".to_string())?;

        let (next_round, query_text) = if let Some(uc) = new_user_content {
            let nr = round_count + 1;
            let st = next_stage(nr, max_rounds).to_string();
            let now = now_str();
            conn.execute(
                "INSERT INTO interview_message (session_id, role, stage, content, citations_json, created_at)
                 VALUES (?1, 'USER', ?2, ?3, '[]', ?4)",
                params![session_id, st, uc.trim(), now],
            )
            .map_err(|e| e.to_string())?;
            (nr, uc.trim().to_string())
        } else {
            let last_user: String = conn
                .query_row(
                    "SELECT content FROM interview_message WHERE session_id = ?1 AND role = 'USER' ORDER BY id DESC LIMIT 1",
                    params![session_id],
                    |r| r.get(0),
                )
                .unwrap_or_default();
            let user_turns: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM interview_message WHERE session_id = ?1 AND role = 'USER'",
                    params![session_id],
                    |r| r.get(0),
                )
                .unwrap_or(round_count.max(1));
            (user_turns.max(1), last_user)
        };

        let stage = next_stage(next_round, max_rounds).to_string();
        let allowed_docs = rag::resolve_interviewer_doc_ids(&conn, interviewer_id);
        let citations = if allowed_docs.is_empty() || query_text.is_empty() {
            Vec::new()
        } else {
            rag::search_fts(&conn, &query_text, Some(&allowed_docs), 3).unwrap_or_default()
        };

        let mut rag_block = String::new();
        if !citations.is_empty() {
            rag_block.push_str("\n\n【参考资料库依据（请优先依据以下要点追问或验证，不要编造）】\n");
            for (i, hit) in citations.iter().enumerate() {
                rag_block.push_str(&format!(
                    "[{}] {}\n{}\n",
                    i + 1,
                    hit.heading_path,
                    hit.content.chars().take(450).collect::<String>()
                ));
            }
        }

        let sys_prompt = format!(
            "{iprompt}\n你是 {iname}（{irole}）。当前为第 {next_round}/{max_rounds} 轮，阶段：{stage}。\n规则：1) 先用1-2句话精准点评候选人刚才的回答；2) 提出下一个聚焦的技术追问或场景题（一次只问一个核心问题）；3) 严禁编造资料中不存在的结论。{rag_block}\n候选人简历参考：{}",
            resume_text.chars().take(1200).collect::<String>()
        );

        let mut msgs = vec![ChatMessage {
            role: "system".to_string(),
            content: sys_prompt,
        }];

        let mut mstmt = conn
            .prepare("SELECT role, content FROM interview_message WHERE session_id = ?1 ORDER BY id DESC LIMIT 12")
            .map_err(|e| e.to_string())?;
        let mut recent: Vec<(String, String)> = mstmt
            .query_map(params![session_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();
        recent.reverse();
        for (role, content) in recent {
            msgs.push(ChatMessage {
                role: if role == "USER" { "user" } else { "assistant" }.to_string(),
                content,
            });
        }

        (stage, next_round, max_rounds, citations, msgs)
    };

    let (_guard, cancel_rx) = register_stream(streams, format!("interview:{session_id}"));
    let sid = session_id;
    let app_clone = app.clone();
    let reply = ai_engine::stream_chat_with_cancel(
        provider,
        &messages_for_llm,
        0.7,
        Some(cancel_rx),
        move |delta| {
            let _ = app_clone.emit(
                "interview-stream",
                StreamEventPayload {
                    session_id: sid,
                    delta: delta.to_string(),
                },
            );
        },
    )
    .await?;

    let finished = next_round >= max_rounds || stage == "FINISHED";
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let now = now_str();
    let citations_json = serde_json::to_string(&citations).unwrap_or_else(|_| "[]".to_string());
    conn.execute(
        "INSERT INTO interview_message (session_id, role, stage, content, citations_json, created_at)
         VALUES (?1, 'ASSISTANT', ?2, ?3, ?4, ?5)",
        params![session_id, stage, reply.trim(), citations_json, now],
    )
    .map_err(|e| e.to_string())?;

    conn.execute(
        "UPDATE interview_session SET current_stage = ?1, round_count = ?2, updated_at = ?3 WHERE id = ?4",
        params![stage, next_round, now, session_id],
    )
    .map_err(|e| e.to_string())?;

    Ok(ChatTurnResult {
        reply,
        stage,
        round_count: next_round,
        finished,
        citations,
    })
}

#[tauri::command]
pub async fn send_interview_message(
    app: AppHandle,
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    streams: State<'_, ActiveStreamsState>,
    session_id: i64,
    user_content: String,
) -> Result<ChatTurnResult, String> {
    let provider = load_active_runtime_provider(&db, &crypto)?;
    run_interview_turn_reply(&app, &db, &streams, &provider, session_id, Some(&user_content)).await
}

#[tauri::command]
pub async fn retry_last_interview_reply(
    app: AppHandle,
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    streams: State<'_, ActiveStreamsState>,
    session_id: i64,
) -> Result<ChatTurnResult, String> {
    let provider = load_active_runtime_provider(&db, &crypto)?;
    let has_user_msg = {
        let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
        let last_msg: Option<(i64, String)> = conn
            .query_row(
                "SELECT id, role FROM interview_message WHERE session_id = ?1 ORDER BY id DESC LIMIT 1",
                params![session_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        if let Some((mid, role)) = last_msg {
            if role == "ASSISTANT" {
                conn.execute("DELETE FROM interview_message WHERE id = ?1", params![mid])
                    .map_err(|e| e.to_string())?;
            }
        }
        let user_cnt: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM interview_message WHERE session_id = ?1 AND role = 'USER'",
                params![session_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        user_cnt > 0
    };

    if !has_user_msg {
        let opening = generate_interview_opening(app, db, crypto, streams, session_id).await?;
        return Ok(ChatTurnResult {
            reply: opening,
            stage: "OPENING".to_string(),
            round_count: 0,
            finished: false,
            citations: Vec::new(),
        });
    }

    run_interview_turn_reply(&app, &db, &streams, &provider, session_id, None).await
}

#[tauri::command]
pub fn delete_interview_session(db: State<DbState>, session_id: i64) -> Result<(), String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    conn.execute("DELETE FROM interview_session WHERE id = ?1", params![session_id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InterviewReportView {
    pub session_id: i64,
    pub overall_score: i64,
    pub recommendation: String,
    pub report_markdown: String,
    pub created_at: String,
}

#[tauri::command]
pub async fn finish_interview(
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    session_id: i64,
) -> Result<InterviewReportView, String> {
    let provider = load_active_runtime_provider(&db, &crypto)?;
    let transcript = {
        let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
        let mut stmt = conn
            .prepare("SELECT role, content FROM interview_message WHERE session_id = ?1 ORDER BY id ASC")
            .map_err(|e| e.to_string())?;
        let lines: Vec<String> = stmt
            .query_map(params![session_id], |r| {
                let role: String = r.get(0)?;
                let content: String = r.get(1)?;
                Ok(format!("{}: {}", if role == "USER" { "候选人" } else { "面试官" }, content))
            })
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();
        lines.join("\n\n")
    };

    let prompt = format!(
        "请根据以下模拟面试完整对话生成一份结构化复盘报告。请在第一行严格按格式输出：`SCORE: <0-100整数> | REC: <强烈推荐/建议录用/待定观察/暂不建议>`，从第二行开始输出详细的 Markdown 复盘报告（包含：综合评价、核心亮点、主要薄弱点、逐题复盘与提升建议）。\n\n面试记录：\n{}",
        transcript.chars().take(6000).collect::<String>()
    );

    let raw = ai_engine::chat_complete(
        &provider,
        &[
            ChatMessage {
                role: "system".to_string(),
                content: "你是一位严谨客观的资深技术面试评估官。".to_string(),
            },
            ChatMessage {
                role: "user".to_string(),
                content: prompt,
            },
        ],
        0.3,
    )
    .await?;

    let mut score = 76i64;
    let mut rec = "建议进一步评估".to_string();
    let mut markdown = raw.trim().to_string();

    if let Some(first_line) = raw.lines().next() {
        if first_line.to_uppercase().contains("SCORE:") {
            for part in first_line.split('|') {
                let p = part.trim();
                if let Some(s) = p.strip_prefix("SCORE:").or_else(|| p.strip_prefix("score:")) {
                    if let Ok(v) = s.trim().parse::<i64>() {
                        score = v.clamp(0, 100);
                    }
                } else if let Some(r) = p.strip_prefix("REC:").or_else(|| p.strip_prefix("rec:")) {
                    if !r.trim().is_empty() {
                        rec = r.trim().to_string();
                    }
                }
            }
            markdown = raw.lines().skip(1).collect::<Vec<_>>().join("\n").trim().to_string();
        }
    }

    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let now = now_str();
    conn.execute(
        "UPDATE interview_session SET status = 'FINISHED', current_stage = 'FINISHED', updated_at = ?1 WHERE id = ?2",
        params![now, session_id],
    )
    .map_err(|e| e.to_string())?;

    conn.execute(
        "INSERT OR REPLACE INTO interview_report (session_id, overall_score, recommendation, dimension_scores_json, report_markdown, created_at)
         VALUES (?1, ?2, ?3, '[]', ?4, ?5)",
        params![session_id, score, rec, markdown, now],
    )
    .map_err(|e| e.to_string())?;

    Ok(InterviewReportView {
        session_id,
        overall_score: score,
        recommendation: rec,
        report_markdown: markdown,
        created_at: now,
    })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub session_id: i64,
    pub interviewer_name: String,
    pub interviewer_emoji: String,
    pub candidate_name: String,
    pub status: String,
    pub current_stage: String,
    pub round_count: i64,
    pub overall_score: Option<i64>,
    pub recommendation: Option<String>,
    pub created_at: String,
}

#[tauri::command]
pub fn list_interview_history(db: State<DbState>) -> Result<Vec<HistoryItem>, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT s.id, COALESCE(i.name, '已删除面试官'), COALESCE(i.avatar_emoji, '🤖'),
                    s.candidate_name, s.status, s.current_stage, s.round_count,
                    r.overall_score, r.recommendation, s.created_at
             FROM interview_session s
             LEFT JOIN interviewer i ON i.id = s.interviewer_id
             LEFT JOIN interview_report r ON r.session_id = s.id
             ORDER BY s.id DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(HistoryItem {
                session_id: r.get(0)?,
                interviewer_name: r.get(1)?,
                interviewer_emoji: r.get(2)?,
                candidate_name: r.get(3)?,
                status: r.get(4)?,
                current_stage: r.get(5)?,
                round_count: r.get(6)?,
                overall_score: r.get(7)?,
                recommendation: r.get(8)?,
                created_at: r.get(9)?,
            })
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.flatten().collect())
}

#[tauri::command]
pub fn get_interview_report(
    db: State<DbState>,
    session_id: i64,
) -> Result<Option<InterviewReportView>, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    conn.query_row(
        "SELECT session_id, overall_score, recommendation, report_markdown, created_at FROM interview_report WHERE session_id = ?1",
        params![session_id],
        |r| {
            Ok(InterviewReportView {
                session_id: r.get(0)?,
                overall_score: r.get(1)?,
                recommendation: r.get(2)?,
                report_markdown: r.get(3)?,
                created_at: r.get(4)?,
            })
        },
    )
    .optional()
    .map_err(|e| e.to_string())
}


// ============================================================
// 4b. 面试官语音播报（本地 edge-tts 合成 + 前端平滑回退）
// ============================================================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InterviewTtsResult {
    pub audio_data_url: String,
    pub engine: String,
    pub voice: String,
    pub rate: String,
}

pub(crate) fn sanitize_tts_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(1200));
    let mut in_code_block = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_code_block = !in_code_block;
            continue;
        }
        if in_code_block {
            continue;
        }
        let cleaned_line = trimmed
            .trim_start_matches(|c: char| matches!(c, '#' | '>' | '-' | '*' | '+'))
            .trim();
        if cleaned_line.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        // Strip markdown inline links [label](url) -> label, and formatting chars `*_~
        let chars: Vec<char> = cleaned_line.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == '[' {
                if let Some(close_bracket) = chars[i + 1..].iter().position(|&c| c == ']') {
                    let cb = i + 1 + close_bracket;
                    if cb + 1 < chars.len() && chars[cb + 1] == '(' {
                        if let Some(close_paren) = chars[cb + 2..].iter().position(|&c| c == ')') {
                            for &c in &chars[i + 1..cb] {
                                if !matches!(c, '`' | '*' | '_' | '~') {
                                    out.push(c);
                                }
                            }
                            i = cb + 2 + close_paren + 1;
                            continue;
                        }
                    }
                }
            }
            let c = chars[i];
            if !matches!(c, '`' | '*' | '_' | '~') {
                out.push(c);
            }
            i += 1;
        }
        if out.chars().count() >= 1200 {
            break;
        }
    }
    out.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(1200)
        .collect()
}

pub(crate) fn validate_tts_voice(raw: Option<&str>) -> Result<String, String> {
    let voice = raw.map(str::trim).filter(|s| !s.is_empty()).unwrap_or("zh-CN-XiaoxiaoNeural");
    let valid = voice.len() >= 3
        && voice.len() <= 64
        && !voice.starts_with('-')
        && voice
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    if !valid {
        return Err("语音音色名称包含非法字符".to_string());
    }
    Ok(voice.to_string())
}

pub(crate) fn validate_tts_rate(raw: Option<&str>) -> Result<String, String> {
    let rate = raw.map(str::trim).filter(|s| !s.is_empty()).unwrap_or("+0%");
    let body = rate.strip_suffix('%').ok_or_else(|| "语速格式需为 +0% / +10% / -10%".to_string())?;
    let digits = body
        .strip_prefix('+')
        .or_else(|| body.strip_prefix('-'))
        .unwrap_or(body);
    if digits.is_empty() || digits.len() > 3 || !digits.chars().all(|c| c.is_ascii_digit()) {
        return Err("语速数值非法（示例：+10% 或 -5%）".to_string());
    }
    let normalized = if rate.starts_with('+') || rate.starts_with('-') {
        rate.to_string()
    } else {
        format!("+{rate}")
    };
    Ok(normalized)
}

fn cleanup_stale_tts_temp_files() {
    let tmp_dir = std::env::temp_dir();
    let Ok(entries) = std::fs::read_dir(&tmp_dir) else {
        return;
    };
    let cutoff = std::time::Duration::from_secs(10 * 60);
    let now = std::time::SystemTime::now();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with("ls-agent-tts-") && name_str.ends_with(".mp3") {
            if let Ok(meta) = entry.metadata() {
                if let Ok(modified) = meta.modified() {
                    if now.duration_since(modified).unwrap_or_default() > cutoff {
                        let _ = std::fs::remove_file(entry.path());
                    }
                }
            }
        }
    }
}

#[tauri::command]
pub async fn synthesize_interview_tts(
    text: String,
    voice: Option<String>,
    rate: Option<String>,
) -> Result<InterviewTtsResult, String> {
    let clean_text = sanitize_tts_text(&text);
    if clean_text.is_empty() {
        return Err("播报文本为空".to_string());
    }
    let valid_voice = validate_tts_voice(voice.as_deref())?;
    let valid_rate = validate_tts_rate(rate.as_deref())?;

    cleanup_stale_tts_temp_files();

    let out_path = std::env::temp_dir().join(format!(
        "ls-agent-tts-{:032x}.mp3",
        rand::random::<u128>()
    ));

    let mut cmd = if let Some(bin) = ai_engine::resolve_executable("edge-tts") {
        let mut c = tokio::process::Command::new(bin);
        c.arg("--voice")
            .arg(&valid_voice)
            .arg(format!("--rate={valid_rate}"))
            .arg("--text")
            .arg(&clean_text)
            .arg("--write-media")
            .arg(&out_path);
        c
    } else if let Some(py) = ai_engine::resolve_executable("python3")
        .or_else(|| ai_engine::resolve_executable("python"))
    {
        let mut c = tokio::process::Command::new(py);
        c.arg("-m")
            .arg("edge_tts")
            .arg("--voice")
            .arg(&valid_voice)
            .arg(format!("--rate={valid_rate}"))
            .arg("--text")
            .arg(&clean_text)
            .arg("--write-media")
            .arg(&out_path);
        c
    } else {
        return Err("未检测到本机 edge-tts（请运行 pip install edge-tts）".to_string());
    };

    configure_tokio_no_window(&mut cmd);
    cmd.kill_on_drop(true);

    let output = tokio::time::timeout(std::time::Duration::from_secs(15), cmd.output())
        .await
        .map_err(|_| {
            let _ = std::fs::remove_file(&out_path);
            "edge-tts 语音合成超时（15秒）".to_string()
        })?
        .map_err(|e| {
            let _ = std::fs::remove_file(&out_path);
            format!("启动 edge-tts 失败: {e}")
        })?;

    if !output.status.success() {
        let _ = std::fs::remove_file(&out_path);
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "edge-tts 语音合成失败".to_string()
        } else {
            format!("edge-tts 合成失败: {stderr}")
        });
    }

    let bytes = std::fs::read(&out_path).map_err(|e| {
        let _ = std::fs::remove_file(&out_path);
        format!("读取合成音频失败: {e}")
    })?;
    let _ = std::fs::remove_file(&out_path);

    if bytes.is_empty() {
        return Err("edge-tts 返回空音频".to_string());
    }

    use base64::Engine;
    let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(InterviewTtsResult {
        audio_data_url: format!("data:audio/mpeg;base64,{encoded}"),
        engine: "edge-tts".to_string(),
        voice: valid_voice,
        rate: valid_rate,
    })
}

#[cfg(test)]
mod tts_tests {
    use super::*;

    #[test]
    fn sanitize_tts_text_strips_markdown_and_code_blocks() {
        let raw = "## 面试问题\n请解释 **Redis** [持久化机制](https://redis.io) 和 `AOF`。\n```rust\nfn main() {}\n```\n- 重点讲 RDB";
        let cleaned = sanitize_tts_text(raw);
        assert!(cleaned.contains("面试问题"));
        assert!(cleaned.contains("Redis 持久化机制 和 AOF"));
        assert!(cleaned.contains("重点讲 RDB"));
        assert!(!cleaned.contains("fn main"));
        assert!(!cleaned.contains("https://redis.io"));
        assert!(!cleaned.contains("**"));
    }

    #[test]
    fn validate_tts_voice_and_rate_reject_injection() {
        assert_eq!(validate_tts_voice(None).unwrap(), "zh-CN-XiaoxiaoNeural");
        assert_eq!(validate_tts_voice(Some("zh-CN-YunxiNeural")).unwrap(), "zh-CN-YunxiNeural");
        assert!(validate_tts_voice(Some("zh-CN; rm -rf /")).is_err());
        assert!(validate_tts_voice(Some("--evil-flag")).is_err());

        assert_eq!(validate_tts_rate(None).unwrap(), "+0%");
        assert_eq!(validate_tts_rate(Some("+15%")).unwrap(), "+15%");
        assert_eq!(validate_tts_rate(Some("-10%")).unwrap(), "-10%");
        assert_eq!(validate_tts_rate(Some("5%")).unwrap(), "+5%");
        assert!(validate_tts_rate(Some("+10%; whoami")).is_err());
        assert!(validate_tts_rate(Some("fast")).is_err());
    }
}
