package com.mianshi.agent.tool;

import org.springframework.stereotype.Component;

import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

@Component
public class ToolRegistry {

    private final Map<String, AgentTool> tools = new LinkedHashMap<>();

    public ToolRegistry(List<AgentTool> toolBeans) {
        for (AgentTool tool : toolBeans) {
            tools.put(tool.name(), tool);
        }
    }

    public AgentTool.ToolResult invoke(String toolName, AgentTool.ToolContext ctx, Map<String, Object> args) {
        AgentTool tool = tools.get(toolName);
        if (tool == null) {
            return new AgentTool.ToolResult(false, "未找到工具: " + toolName, null);
        }
        return tool.execute(ctx, args);
    }
}
