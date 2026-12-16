use super::*;

// ============================================================
// 1. AI 引擎配置与本地 CLI 探测（加密存储 + 热切换）
// ============================================================

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderView {
    pub id: i64,
    pub name: String,
    pub provider_type: String,
    pub base_url: String,
    pub api_key_masked: String,
    pub model_name: String,
    pub cli_command: String,
    pub cli_args: String,
    pub working_dir: String,
    pub timeout_seconds: u64,
    pub active: bool,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveAiProviderReq {
    pub id: Option<i64>,
    pub name: String,
    pub provider_type: String,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub model_name: Option<String>,
    pub cli_command: Option<String>,
    pub cli_args: Option<String>,
    pub working_dir: Option<String>,
    pub timeout_seconds: Option<u64>,
    pub active: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestAiProviderReq {
    pub id: Option<i64>,
    pub provider_type: Option<String>,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub model_name: Option<String>,
    pub cli_command: Option<String>,
    pub cli_args: Option<String>,
    pub working_dir: Option<String>,
    pub timeout_seconds: Option<u64>,
}

pub(crate) fn load_active_runtime_provider(
    db: &DbState,
    crypto: &CryptoState,
) -> Result<RuntimeProvider, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let row = conn
        .query_row(
            "SELECT id, name, provider_type, base_url, api_key_encrypted, model_name, cli_command, cli_args, working_dir, timeout_seconds
             FROM ai_provider WHERE is_active = 1 ORDER BY id DESC LIMIT 1",
            [],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, i64>(9)?,
                ))
            },
        )
        .optional()
        .map_err(|e| format!("查询启用模型失败: {e}"))?;

    let Some(r) = row else {
        return Err("尚未启用任何 AI 引擎，请先前往「AI 引擎配置」接入自定义模型或 Claude Code / Codex / Pi 本地 AI。".to_string());
    };

    let decrypted_key = if r.4.is_empty() {
        String::new()
    } else {
        crypto.0.decrypt(&r.4)?
    };

    Ok(RuntimeProvider {
        id: Some(r.0),
        name: r.1,
        provider_type: r.2,
        base_url: r.3,
        api_key: decrypted_key,
        model_name: r.5,
        cli_command: r.6,
        cli_args: r.7,
        working_dir: r.8,
        timeout_seconds: r.9.max(15) as u64,
    })
}

#[tauri::command]
pub async fn detect_local_ai_clis() -> Result<Vec<LocalCliStatus>, String> {
    Ok(ai_engine::detect_local_clis().await)
}

#[tauri::command]
pub fn list_ai_providers(db: State<DbState>) -> Result<Vec<AiProviderView>, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT id, name, provider_type, base_url, api_key_masked, model_name, cli_command, cli_args, working_dir, timeout_seconds, is_active, updated_at
             FROM ai_provider ORDER BY is_active DESC, id DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(AiProviderView {
                id: r.get(0)?,
                name: r.get(1)?,
                provider_type: r.get(2)?,
                base_url: r.get(3)?,
                api_key_masked: r.get(4)?,
                model_name: r.get(5)?,
                cli_command: r.get(6)?,
                cli_args: r.get(7)?,
                working_dir: r.get(8)?,
                timeout_seconds: r.get::<_, i64>(9)?.max(15) as u64,
                active: r.get::<_, i64>(10)? == 1,
                updated_at: r.get(11)?,
            })
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.flatten().collect())
}

#[tauri::command]
pub fn save_ai_provider(
    db: State<DbState>,
    crypto: State<CryptoState>,
    req: SaveAiProviderReq,
) -> Result<AiProviderView, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let now = now_str();
    let ptype = req.provider_type.trim().to_string();
    let name = if req.name.trim().is_empty() {
        ptype.clone()
    } else {
        req.name.trim().to_string()
    };
    let base_url = req.base_url.unwrap_or_default().trim().trim_end_matches('/').to_string();
    let model_name = req.model_name.unwrap_or_default().trim().to_string();
    let cli_command = req.cli_command.unwrap_or_default().trim().to_string();
    let cli_args = req.cli_args.unwrap_or_default().trim().to_string();
    let working_dir = req.working_dir.unwrap_or_default().trim().to_string();
    let default_timeout = match ptype.as_str() {
        "claude_code" | "codex" | "pi" | "custom_cli" => 300,
        _ => 120,
    };
    let timeout = req.timeout_seconds.unwrap_or(default_timeout).clamp(15, 1800) as i64;
    let activate = req.active.unwrap_or(false);

    if ptype == "openai_api" && (base_url.is_empty() || model_name.is_empty()) {
        return Err("自定义 API 模式必须填写 Base URL 和模型名称".to_string());
    }
    if activate {
        conn.execute("UPDATE ai_provider SET is_active = 0", [])
            .map_err(|e| e.to_string())?;
    }

    let saved_id = if let Some(id) = req.id {
        let existing_keys: (String, String, i64) = conn
            .query_row(
                "SELECT api_key_encrypted, api_key_masked, is_active FROM ai_provider WHERE id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(|_| format!("未找到配置 #{id}"))?;

        let raw_key = req.api_key.unwrap_or_default();
        let (enc_key, mask_key) = if !raw_key.trim().is_empty() {
            (
                crypto.0.encrypt(raw_key.trim())?,
                CryptoService::mask_secret(raw_key.trim()),
            )
        } else {
            (existing_keys.0, existing_keys.1)
        };
        let next_active = if activate { 1 } else { existing_keys.2 };

        conn.execute(
            "UPDATE ai_provider
             SET name=?1, provider_type=?2, base_url=?3, api_key_encrypted=?4, api_key_masked=?5,
                 model_name=?6, cli_command=?7, cli_args=?8, working_dir=?9, timeout_seconds=?10,
                 is_active=?11, updated_at=?12
             WHERE id=?13",
            params![
                name, ptype, base_url, enc_key, mask_key, model_name, cli_command, cli_args,
                working_dir, timeout, next_active, now, id
            ],
        )
        .map_err(|e| e.to_string())?;
        id
    } else {
        let raw_key = req.api_key.unwrap_or_default();
        if ptype == "openai_api" && raw_key.trim().is_empty() {
            return Err("新建自定义 API 配置必须填写 API Key".to_string());
        }
        let (enc_key, mask_key) = if raw_key.trim().is_empty() {
            (String::new(), "本地免密".to_string())
        } else {
            (
                crypto.0.encrypt(raw_key.trim())?,
                CryptoService::mask_secret(raw_key.trim()),
            )
        };
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM ai_provider", [], |r| r.get(0))
            .unwrap_or(0);
        let should_active = if activate || count == 0 { 1 } else { 0 };
        conn.execute(
            "INSERT INTO ai_provider (name, provider_type, base_url, api_key_encrypted, api_key_masked, model_name, cli_command, cli_args, working_dir, timeout_seconds, is_active, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            params![
                name, ptype, base_url, enc_key, mask_key, model_name, cli_command, cli_args,
                working_dir, timeout, should_active, now, now
            ],
        )
        .map_err(|e| e.to_string())?;
        conn.last_insert_rowid()
    };

    conn.query_row(
        "SELECT id, name, provider_type, base_url, api_key_masked, model_name, cli_command, cli_args, working_dir, timeout_seconds, is_active, updated_at
         FROM ai_provider WHERE id = ?1",
        params![saved_id],
        |r| {
            Ok(AiProviderView {
                id: r.get(0)?,
                name: r.get(1)?,
                provider_type: r.get(2)?,
                base_url: r.get(3)?,
                api_key_masked: r.get(4)?,
                model_name: r.get(5)?,
                cli_command: r.get(6)?,
                cli_args: r.get(7)?,
                working_dir: r.get(8)?,
                timeout_seconds: r.get::<_, i64>(9)?.max(15) as u64,
                active: r.get::<_, i64>(10)? == 1,
                updated_at: r.get(11)?,
            })
        },
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn activate_ai_provider(db: State<DbState>, id: i64) -> Result<(), String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    conn.execute("UPDATE ai_provider SET is_active = 0", [])
        .map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE ai_provider SET is_active = 1, updated_at = ?1 WHERE id = ?2",
        params![now_str(), id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn delete_ai_provider(db: State<DbState>, id: i64) -> Result<(), String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let was_active: i64 = conn
        .query_row(
            "SELECT is_active FROM ai_provider WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    conn.execute("DELETE FROM ai_provider WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    if was_active == 1 {
        let _ = conn.execute(
            "UPDATE ai_provider SET is_active = 1 WHERE id = (SELECT id FROM ai_provider ORDER BY id DESC LIMIT 1)",
            [],
        );
    }
    Ok(())
}

#[tauri::command]
pub async fn test_ai_provider(
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    req: TestAiProviderReq,
) -> Result<ProviderTestResult, String> {
    let runtime = {
        let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
        let mut ptype = req.provider_type.unwrap_or_else(|| "openai_api".to_string());
        let mut base_url = req.base_url.unwrap_or_default();
        let mut api_key = req.api_key.unwrap_or_default();
        let mut model_name = req.model_name.unwrap_or_default();
        let mut cli_command = req.cli_command.unwrap_or_default();
        let mut cli_args = req.cli_args.unwrap_or_default();
        let mut working_dir = req.working_dir.unwrap_or_default();
        let mut timeout = req.timeout_seconds.unwrap_or(45);

        if let Some(id) = req.id {
            if let Ok(saved) = conn.query_row(
                "SELECT provider_type, base_url, api_key_encrypted, model_name, cli_command, cli_args, working_dir, timeout_seconds FROM ai_provider WHERE id = ?1",
                params![id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, i64>(7)?,
                    ))
                },
            ) {
                if ptype.is_empty() { ptype = saved.0; }
                if base_url.is_empty() { base_url = saved.1; }
                if api_key.is_empty() && !saved.2.is_empty() {
                    api_key = crypto.0.decrypt(&saved.2)?;
                }
                if model_name.is_empty() { model_name = saved.3; }
                if cli_command.is_empty() { cli_command = saved.4; }
                if cli_args.is_empty() { cli_args = saved.5; }
                if working_dir.is_empty() { working_dir = saved.6; }
                timeout = saved.7.clamp(15, 90) as u64;
            }
        }

        RuntimeProvider {
            id: req.id,
            name: "测试连接".to_string(),
            provider_type: ptype,
            base_url,
            api_key,
            model_name,
            cli_command,
            cli_args,
            working_dir,
            timeout_seconds: timeout,
        }
    };

    Ok(ai_engine::test_provider(&runtime).await)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchAiModelsReq {
    pub id: Option<i64>,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub timeout_seconds: Option<u64>,
}

#[tauri::command]
pub async fn fetch_ai_provider_models(
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    req: FetchAiModelsReq,
) -> Result<Vec<String>, String> {
    let (base_url, api_key, timeout) = {
        let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
        let mut base_url = req.base_url.unwrap_or_default().trim().to_string();
        let mut api_key = req.api_key.unwrap_or_default().trim().to_string();
        let mut timeout = req.timeout_seconds.unwrap_or(20);

        if let Some(id) = req.id {
            if let Ok((saved_base, saved_enc, saved_timeout)) = conn.query_row(
                "SELECT base_url, api_key_encrypted, timeout_seconds FROM ai_provider WHERE id = ?1",
                params![id],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)),
            ) {
                if base_url.is_empty() {
                    base_url = saved_base;
                }
                if api_key.is_empty() && !saved_enc.is_empty() {
                    api_key = crypto.0.decrypt(&saved_enc)?;
                }
                timeout = saved_timeout.clamp(10, 45) as u64;
            }
        }
        (base_url, api_key, timeout)
    };

    ai_engine::fetch_openai_models(&base_url, &api_key, timeout).await
}

#[tauri::command]
pub fn switch_active_provider_model(
    db: State<DbState>,
    id: i64,
    model_name: Option<String>,
) -> Result<AiProviderView, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let now = now_str();
    conn.execute("UPDATE ai_provider SET is_active = 0", [])
        .map_err(|e| e.to_string())?;

    if let Some(m) = model_name.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        conn.execute(
            "UPDATE ai_provider SET is_active = 1, model_name = ?1, updated_at = ?2 WHERE id = ?3",
            params![m, now, id],
        )
        .map_err(|e| e.to_string())?;
    } else {
        conn.execute(
            "UPDATE ai_provider SET is_active = 1, updated_at = ?1 WHERE id = ?2",
            params![now, id],
        )
        .map_err(|e| e.to_string())?;
    }

    conn.query_row(
        "SELECT id, name, provider_type, base_url, api_key_masked, model_name, cli_command, cli_args, working_dir, timeout_seconds, is_active, updated_at
         FROM ai_provider WHERE id = ?1",
        params![id],
        |r| {
            Ok(AiProviderView {
                id: r.get(0)?,
                name: r.get(1)?,
                provider_type: r.get(2)?,
                base_url: r.get(3)?,
                api_key_masked: r.get(4)?,
                model_name: r.get(5)?,
                cli_command: r.get(6)?,
                cli_args: r.get(7)?,
                working_dir: r.get(8)?,
                timeout_seconds: r.get::<_, i64>(9)?.max(15) as u64,
                active: r.get::<_, i64>(10)? == 1,
                updated_at: r.get(11)?,
            })
        },
    )
    .map_err(|_| format!("未找到配置 #{id}"))
}

