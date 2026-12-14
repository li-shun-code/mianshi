package com.mianshi.agent.tool;

import com.mianshi.rag.VectorlessRagService;
import lombok.RequiredArgsConstructor;
import org.springframework.stereotype.Component;

import java.util.List;
import java.util.Map;

@Component
@RequiredArgsConstructor
public class KnowledgeSearchTool implements AgentTool {

    private final VectorlessRagService ragService;

    @Override
    public String name() {
        return "knowledge_search";
    }

    @Override
    public String description() {
        return "从当前面试官绑定的无向量知识库（SQLite FTS5）中检索参考资料切片，返回带目录章节来源的片段。";
    }

    @Override
    public ToolResult execute(ToolContext context, Map<String, Object> args) {
        if (context.allowedDocIds() == null || context.allowedDocIds().isEmpty()) {
            return new ToolResult(true, "当前面试官未绑定专属资料", List.of());
        }
        String query = String.valueOf(args.getOrDefault("query", "")).trim();
        int topK = args.get("topK") instanceof Number n ? n.intValue() : 4;
        boolean expand = Boolean.parseBoolean(String.valueOf(args.getOrDefault("expandWithLlm", false)));

        VectorlessRagService.RagSearchResult result = ragService.search(query, context.allowedDocIds(), topK, expand);
        return new ToolResult(
                true,
                "命中 " + result.hits().size() + " 条参考切片",
                result.hits()
        );
    }
}
