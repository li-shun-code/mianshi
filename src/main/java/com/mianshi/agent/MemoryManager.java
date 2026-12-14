package com.mianshi.agent;

import com.baomidou.mybatisplus.core.conditions.query.LambdaQueryWrapper;
import com.mianshi.entity.InterviewMessage;
import com.mianshi.entity.InterviewSession;
import com.mianshi.llm.LlmClient;
import com.mianshi.llm.LlmMessage;
import com.mianshi.llm.LlmResponse;
import com.mianshi.mapper.InterviewMessageMapper;
import lombok.RequiredArgsConstructor;
import lombok.extern.slf4j.Slf4j;
import org.springframework.stereotype.Component;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

@Slf4j
@Component
@RequiredArgsConstructor
public class MemoryManager {

    private final InterviewMessageMapper messageMapper;
    private final LlmClient llmClient;

    public List<InterviewMessage> getRecentWindow(Long sessionId, int maxMessages) {
        List<InterviewMessage> desc = messageMapper.selectList(
                new LambdaQueryWrapper<InterviewMessage>()
                        .eq(InterviewMessage::getSessionId, sessionId)
                        .orderByDesc(InterviewMessage::getId)
                        .last("LIMIT " + maxMessages)
        );
        List<InterviewMessage> asc = new ArrayList<>(desc);
        Collections.reverse(asc);
        return asc;
    }

    public String appendStageSummary(InterviewSession session, InterviewStage completedStage, List<InterviewMessage> stageMsgs) {
        if (stageMsgs == null || stageMsgs.isEmpty()) {
            return session.getStageSummary() == null ? "" : session.getStageSummary();
        }
        StringBuilder transcript = new StringBuilder();
        for (InterviewMessage m : stageMsgs) {
            transcript.append("USER".equals(m.getRole()) ? "候选人: " : "面试官: ")
                    .append(m.getContent()).append("\n");
        }
        try {
            LlmResponse resp = llmClient.chat(List.of(
                    LlmMessage.system("""
                            你是面试纪要压缩器。请将下面这一阶段的面试对话压缩为不超过 150 字的要点纪要，包含：已考察题目、候选人亮点、暴露短板。只输出纯文本要点，不要多余格式。
                            """),
                    LlmMessage.user("阶段：" + completedStage.getLabel() + "\n" + transcript)
            ), 0.2, false);
            String piece = "【" + completedStage.getLabel() + "】" + resp.content().trim();
            String existing = session.getStageSummary() == null ? "" : session.getStageSummary().trim();
            return existing.isEmpty() ? piece : existing + "\n" + piece;
        } catch (Exception e) {
            log.warn("Stage summary compression skipped: {}", e.getMessage());
            return session.getStageSummary() == null ? "" : session.getStageSummary();
        }
    }
}
