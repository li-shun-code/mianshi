package com.mianshi.agent.tool;

import java.util.List;
import java.util.Map;

/**
 * Minimal self-built Agent tool contract (zero external agent frameworks).
 */
public interface AgentTool {

    String name();

    String description();

    ToolResult execute(ToolContext context, Map<String, Object> args);

    record ToolContext(Long sessionId, Long interviewerId, List<Long> allowedDocIds) {}

    record ToolResult(boolean success, String summary, Object data) {}
}
