use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const ACP_PROTOCOL_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionDecision {
    AllowOnce,
    AllowSession,
    AllowAlways,
    Deny,
}

impl PermissionDecision {
    pub fn as_option_id(&self) -> &'static str {
        match self {
            Self::AllowOnce => "allow_once",
            Self::AllowSession => "allow_session",
            Self::AllowAlways => "allow_always",
            Self::Deny => "deny",
        }
    }

    pub fn from_option_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "allow_once" | "once" => Some(Self::AllowOnce),
            "allow_session" | "session" => Some(Self::AllowSession),
            "allow_always" | "always" => Some(Self::AllowAlways),
            "deny" | "reject" | "reject_once" | "reject_always" => Some(Self::Deny),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptStopReason {
    EndTurn,
    Cancelled,
    MaxTokens,
    Refusal,
    Unknown(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IncomingPermissionRequest {
    pub rpc_id: Value,
    pub session_id: String,
    pub tool_name: String,
    pub command_or_path: String,
    pub risk_level: String,
    pub options: Vec<PermissionDecision>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum InboundAcpMessage {
    Response {
        id: Value,
        result: Option<Value>,
        error: Option<Value>,
    },
    SessionUpdate {
        session_id: String,
        update_kind: String,
        payload: Value,
    },
    PermissionRequest(IncomingPermissionRequest),
    Unknown(Value),
}

pub fn build_initialize_request(id: u64) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "initialize",
        "params": {
            "protocolVersion": ACP_PROTOCOL_VERSION,
            "clientCapabilities": {
                "fs": {
                    "readTextFile": true,
                    "writeTextFile": true
                },
                "terminal": true
            },
            "clientInfo": {
                "name": "ls-agent",
                "version": env!("CARGO_PKG_VERSION")
            }
        }
    })
}

pub fn build_session_new_request(id: u64, cwd: &str, mcp_servers: Vec<Value>) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "session/new",
        "params": {
            "cwd": cwd,
            "mcpServers": mcp_servers
        }
    })
}

pub fn build_session_prompt_request(id: u64, session_id: &str, text: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "session/prompt",
        "params": {
            "sessionId": session_id,
            "prompt": [
                {
                    "type": "text",
                    "text": text
                }
            ]
        }
    })
}

pub fn build_session_cancel_request(id: u64, session_id: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "session/cancel",
        "params": {
            "sessionId": session_id
        }
    })
}

pub fn build_permission_response(rpc_id: Value, decision: &PermissionDecision) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": rpc_id,
        "result": {
            "outcome": {
                "outcome": "selected",
                "optionId": decision.as_option_id()
            }
        }
    })
}

pub fn parse_stop_reason(result: &Value) -> PromptStopReason {
    let raw = result
        .get("stopReason")
        .or_else(|| result.get("stop_reason"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    match raw {
        "end_turn" => PromptStopReason::EndTurn,
        "cancelled" => PromptStopReason::Cancelled,
        "max_tokens" => PromptStopReason::MaxTokens,
        "refusal" => PromptStopReason::Refusal,
        other => PromptStopReason::Unknown(other.to_string()),
    }
}

pub fn parse_inbound_line(line: &str) -> Result<InboundAcpMessage, String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Err("empty line".to_string());
    }
    let value: Value = serde_json::from_str(trimmed).map_err(|e| format!("invalid json: {e}"))?;

    let method = value.get("method").and_then(|v| v.as_str());
    let has_id = value.get("id").is_some();

    if method.is_none() && has_id {
        return Ok(InboundAcpMessage::Response {
            id: value.get("id").cloned().unwrap_or(Value::Null),
            result: value.get("result").cloned(),
            error: value.get("error").cloned(),
        });
    }

    match method {
        Some("session/update") => {
            let params = value.get("params").cloned().unwrap_or_else(|| json!({}));
            let session_id = params
                .get("sessionId")
                .or_else(|| params.get("session_id"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let update = params.get("update").cloned().unwrap_or_else(|| json!({}));
            let update_kind = update
                .get("sessionUpdate")
                .or_else(|| update.get("type"))
                .and_then(|v| v.as_str())
                .unwrap_or("unknown")
                .to_string();
            Ok(InboundAcpMessage::SessionUpdate {
                session_id,
                update_kind,
                payload: update,
            })
        }
        Some("session/request_permission") => {
            let rpc_id = value.get("id").cloned().unwrap_or(Value::Null);
            let params = value.get("params").cloned().unwrap_or_else(|| json!({}));
            let session_id = params
                .get("sessionId")
                .or_else(|| params.get("session_id"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let tool_call = params.get("toolCall").cloned().unwrap_or_else(|| json!({}));
            let tool_name = tool_call
                .get("title")
                .or_else(|| tool_call.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("tool")
                .to_string();
            let raw_input = tool_call.get("rawInput").unwrap_or(&Value::Null);
            let command_or_path = raw_input
                .get("command")
                .or_else(|| raw_input.get("path"))
                .or_else(|| raw_input.get("file_path"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| raw_input.to_string());
            let risk_level = tool_call
                .get("riskLevel")
                .or_else(|| params.get("riskLevel"))
                .and_then(|v| v.as_str())
                .unwrap_or("high")
                .to_string();

            let mut options = Vec::new();
            if let Some(arr) = params.get("options").and_then(|v| v.as_array()) {
                for item in arr {
                    let key = item
                        .get("optionId")
                        .or_else(|| item.get("kind"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    if let Some(dec) = PermissionDecision::from_option_str(key) {
                        if !options.contains(&dec) {
                            options.push(dec);
                        }
                    }
                }
            }
            if options.is_empty() {
                options = vec![
                    PermissionDecision::AllowOnce,
                    PermissionDecision::AllowSession,
                    PermissionDecision::AllowAlways,
                    PermissionDecision::Deny,
                ];
            }

            Ok(InboundAcpMessage::PermissionRequest(
                IncomingPermissionRequest {
                    rpc_id,
                    session_id,
                    tool_name,
                    command_or_path,
                    risk_level,
                    options,
                },
            ))
        }
        _ => Ok(InboundAcpMessage::Unknown(value)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initialize_request_includes_protocol_version_1() {
        let req = build_initialize_request(1);
        assert_eq!(req["jsonrpc"], "2.0");
        assert_eq!(req["id"], 1);
        assert_eq!(req["method"], "initialize");
        assert_eq!(req["params"]["protocolVersion"], 1);
    }

    #[test]
    fn session_new_request_uses_array_mcp_servers_and_cwd() {
        let req = build_session_new_request(2, "E:\\code\\project\\mianshi", vec![]);
        assert_eq!(req["method"], "session/new");
        assert_eq!(req["params"]["cwd"], "E:\\code\\project\\mianshi");
        assert!(req["params"]["mcpServers"].is_array());
        assert_eq!(req["params"]["mcpServers"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn parse_stop_reason_detects_refusal_explicitly() {
        let payload = json!({ "stopReason": "refusal" });
        assert_eq!(parse_stop_reason(&payload), PromptStopReason::Refusal);
        let ok_payload = json!({ "stopReason": "end_turn" });
        assert_eq!(parse_stop_reason(&ok_payload), PromptStopReason::EndTurn);
    }

    #[test]
    fn parse_inbound_line_decodes_session_update_and_permission_request() {
        let update_line = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"sess-1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"hello"}}}}"#;
        match parse_inbound_line(update_line).unwrap() {
            InboundAcpMessage::SessionUpdate {
                session_id,
                update_kind,
                ..
            } => {
                assert_eq!(session_id, "sess-1");
                assert_eq!(update_kind, "agent_message_chunk");
            }
            other => panic!("unexpected variant: {other:?}"),
        }

        let perm_line = r#"{"jsonrpc":"2.0","id":99,"method":"session/request_permission","params":{"sessionId":"sess-1","toolCall":{"title":"terminal","rawInput":{"command":"rm -rf tmp"}},"options":[{"optionId":"allow_once","kind":"allow_once"},{"optionId":"allow_session","kind":"allow_session"},{"optionId":"deny","kind":"reject_once"}]}}"#;
        match parse_inbound_line(perm_line).unwrap() {
            InboundAcpMessage::PermissionRequest(req) => {
                assert_eq!(req.rpc_id, json!(99));
                assert_eq!(req.session_id, "sess-1");
                assert_eq!(req.tool_name, "terminal");
                assert!(req.command_or_path.contains("rm -rf tmp"));
                assert!(req.options.contains(&PermissionDecision::AllowOnce));
                assert!(req.options.contains(&PermissionDecision::AllowSession));
                assert!(req.options.contains(&PermissionDecision::Deny));
            }
            other => panic!("unexpected variant: {other:?}"),
        }
    }

    #[test]
    fn build_permission_response_formats_selected_option_id() {
        let resp = build_permission_response(json!(99), &PermissionDecision::AllowSession);
        assert_eq!(resp["jsonrpc"], "2.0");
        assert_eq!(resp["id"], 99);
        assert_eq!(resp["result"]["outcome"]["outcome"], "selected");
        assert_eq!(resp["result"]["outcome"]["optionId"], "allow_session");
    }
}
