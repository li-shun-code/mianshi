package com.mianshi.agent;

import com.baomidou.mybatisplus.core.conditions.query.LambdaQueryWrapper;
import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import com.mianshi.agent.tool.AgentTool;
import com.mianshi.agent.tool.ToolRegistry;
import com.mianshi.config.MybatisPlusConfig;
import com.mianshi.entity.*;
import com.mianshi.llm.LlmClient;
import com.mianshi.llm.LlmMessage;
import com.mianshi.llm.LlmResponse;
import com.mianshi.mapper.*;
import com.mianshi.rag.VectorlessRagService;
import com.mianshi.service.InterviewerService;
import lombok.RequiredArgsConstructor;
import lombok.extern.slf4j.Slf4j;
import org.springframework.stereotype.Service;

import java.time.LocalDateTime;
import java.util.*;
import java.util.function.Consumer;

/**
 * Pure hand-written AI Interviewer Agent kernel (zero external agent frameworks).
 * Combines an explicit 6-stage FSM with a two-step Planner (JSON) + Speaker (SSE stream) loop,
 * self-built ToolRegistry, hierarchical memory, and vectorless RAG grounding.
 */
@Slf4j
@Service
@RequiredArgsConstructor
public class InterviewAgent {

    private final InterviewerMapper interviewerMapper;
    private final InterviewerService interviewerService;
    private final InterviewSessionMapper sessionMapper;
    private final InterviewMessageMapper messageMapper;
    private final QuestionEvaluationMapper evaluationMapper;
    private final InterviewReportMapper reportMapper;
    private final ToolRegistry toolRegistry;
    private final MemoryManager memoryManager;
    private final PromptBuilder promptBuilder;
    private final LlmClient llmClient;
    private final ObjectMapper objectMapper;

    public record TurnMetadata(
            Long messageId,
            String stage,
            String stageLabel,
            int roundCount,
            int maxRounds,
            String action,
            boolean finished,
            List<VectorlessRagService.RagHit> citations
    ) {}

    public InterviewSession startInterview(
            Long userId,
            Long interviewerId,
            String candidateName,
            Long resumeId,
            Long resumeVersionId,
            String resumeText
    ) {
        Interviewer interviewer = interviewerMapper.selectById(interviewerId);
        if (interviewer == null) {
            throw new IllegalArgumentException("所选面试官不存在");
        }
        String finalCandidate = (candidateName == null || candidateName.isBlank()) ? "候选人" : candidateName.trim();

        InterviewSession session = InterviewSession.builder()
                .userId(userId)
                .interviewerId(interviewerId)
                .candidateName(finalCandidate)
                .resumeId(resumeId)
                .resumeVersionId(resumeVersionId)
                .resumeText(resumeText == null ? "" : resumeText.trim())
                .currentStage(InterviewStage.OPENING.name())
                .roundCount(0)
                .followUpCount(0)
                .stageSummary("")
                .status("IN_PROGRESS")
                .build();
        sessionMapper.insert(session);

        List<LlmMessage> openingMsgs = promptBuilder.buildOpeningMessages(interviewer, session);
        LlmResponse resp = llmClient.chat(openingMsgs, 0.7, false);

        messageMapper.insert(InterviewMessage.builder()
                .sessionId(session.getId())
                .stage(InterviewStage.OPENING.name())
                .role("ASSISTANT")
                .content(resp.content().trim())
                .agentAction("OPENING")
                .citedChunkIds(List.of())
                .promptTokens(resp.promptTokens())
                .completionTokens(resp.completionTokens())
                .build());

        return session;
    }

    @SuppressWarnings("unchecked")
    public TurnMetadata handleCandidateMessage(
            Long sessionId,
            String candidateText,
            Consumer<String> onDelta
    ) {
        InterviewSession session = sessionMapper.selectById(sessionId);
        if (session == null) {
            throw new IllegalArgumentException("面试会话不存在");
        }
        if ("FINISHED".equals(session.getStatus())) {
            throw new IllegalStateException("该场面试已结束");
        }
        Interviewer interviewer = interviewerMapper.selectById(session.getInterviewerId());
        InterviewStage currentStage = InterviewStage.of(session.getCurrentStage());

        // 1. Save candidate message
        messageMapper.insert(InterviewMessage.builder()
                .sessionId(sessionId)
                .stage(currentStage.name())
                .role("USER")
                .content(candidateText.trim())
                .citedChunkIds(List.of())
                .build());

        int newRoundCount = (session.getRoundCount() == null ? 0 : session.getRoundCount()) + 1;
        session.setRoundCount(newRoundCount);

        // 2. Planner step (non-streaming structured JSON)
        List<InterviewMessage> recentWindow = memoryManager.getRecentWindow(sessionId, 8);
        AgentDecision decision = runPlanner(interviewer, session, currentStage, recentWindow, candidateText);

        // 3. FSM Guardrails (prevent infinite loops or stalled interviews)
        InterviewStage targetStage = applyGuardrails(interviewer, session, currentStage, decision);

        // 4. Execute self-built ToolRegistry: knowledge_search against interviewer's bound tree/docs
        List<Long> allowedDocIds = interviewerService.resolveAllowedDocIds(interviewer.getId());
        List<VectorlessRagService.RagHit> ragHits = List.of();
        if (!allowedDocIds.isEmpty() && targetStage != InterviewStage.FINISHED) {
            String searchQuery = buildSearchQuery(decision, candidateText);
            AgentTool.ToolResult toolRes = toolRegistry.invoke(
                    "knowledge_search",
                    new AgentTool.ToolContext(sessionId, interviewer.getId(), allowedDocIds),
                    Map.of("query", searchQuery, "topK", 4, "expandWithLlm", false)
            );
            if (toolRes.success() && toolRes.data() instanceof List<?> list) {
                ragHits = (List<VectorlessRagService.RagHit>) list;
            }
        }
        List<Long> citedIds = ragHits.stream().map(VectorlessRagService.RagHit::chunkId).toList();

        // 5. Persist hidden evaluation (skip pure opening greeting if no technical score)
        if (decision.getEvaluation() != null
                && decision.getEvaluation().getScore() != null
                && currentStage != InterviewStage.OPENING) {
            AgentDecision.EvaluationDraft ev = decision.getEvaluation();
            evaluationMapper.insert(QuestionEvaluation.builder()
                    .sessionId(sessionId)
                    .stage(currentStage.name())
                    .dimension(defaultStr(ev.getDimension(), currentStage.getLabel()))
                    .questionSummary(defaultStr(ev.getQuestionSummary(), "本轮问答"))
                    .score(Math.max(1, Math.min(5, ev.getScore())))
                    .strengths(defaultStr(ev.getStrengths(), ""))
                    .weaknesses(defaultStr(ev.getWeaknesses(), ""))
                    .citedChunkIds(citedIds)
                    .build());
        }

        // 6. Compress memory summary on stage transition
        if (targetStage != currentStage) {
            List<InterviewMessage> stageMsgs = messageMapper.selectList(
                    new LambdaQueryWrapper<InterviewMessage>()
                            .eq(InterviewMessage::getSessionId, sessionId)
                            .eq(InterviewMessage::getStage, currentStage.name())
                            .orderByAsc(InterviewMessage::getId)
            );
            session.setStageSummary(memoryManager.appendStageSummary(session, currentStage, stageMsgs));
            session.setCurrentStage(targetStage.name());
            session.setFollowUpCount(0);
        } else if ("FOLLOW_UP".equals(decision.getAction())) {
            session.setFollowUpCount((session.getFollowUpCount() == null ? 0 : session.getFollowUpCount()) + 1);
        } else {
            session.setFollowUpCount(0);
        }

        // 7. Speaker step (real SSE streaming)
        List<LlmMessage> speakerMsgs = promptBuilder.buildSpeakerMessages(
                interviewer, session, targetStage, decision, recentWindow, ragHits);
        LlmResponse streamResp = llmClient.streamChat(speakerMsgs, 0.7, onDelta);

        String thoughtJson = "";
        try {
            thoughtJson = objectMapper.writeValueAsString(decision);
        } catch (Exception ignored) {}

        InterviewMessage assistantMsg = InterviewMessage.builder()
                .sessionId(sessionId)
                .stage(targetStage.name())
                .role("ASSISTANT")
                .content(streamResp.content().trim())
                .agentAction(decision.getAction())
                .thoughtJson(thoughtJson)
                .citedChunkIds(citedIds)
                .promptTokens(streamResp.promptTokens())
                .completionTokens(streamResp.completionTokens())
                .build();
        messageMapper.insert(assistantMsg);

        boolean finished = targetStage == InterviewStage.FINISHED || "FINISH".equals(decision.getAction());
        if (finished) {
            session.setCurrentStage(InterviewStage.FINISHED.name());
            session.setStatus("FINISHED");
            session.setFinishedAt(LocalDateTime.now().format(MybatisPlusConfig.ISO_FORMATTER));
        }
        sessionMapper.updateById(session);

        if (finished) {
            generateReportIfAbsent(sessionId);
        }

        return new TurnMetadata(
                assistantMsg.getId(),
                targetStage.name(),
                targetStage.getLabel(),
                session.getRoundCount(),
                interviewer.getMaxRounds(),
                decision.getAction(),
                finished,
                ragHits
        );
    }

    public InterviewReport finishAndGenerateReport(Long sessionId) {
        InterviewSession session = sessionMapper.selectById(sessionId);
        if (session == null) {
            throw new IllegalArgumentException("面试会话不存在");
        }
        if (!"FINISHED".equals(session.getStatus())) {
            session.setCurrentStage(InterviewStage.FINISHED.name());
            session.setStatus("FINISHED");
            session.setFinishedAt(LocalDateTime.now().format(MybatisPlusConfig.ISO_FORMATTER));
            sessionMapper.updateById(session);
        }
        return generateReportIfAbsent(sessionId);
    }

    @SuppressWarnings("unchecked")
    private InterviewReport generateReportIfAbsent(Long sessionId) {
        InterviewReport existing = reportMapper.selectOne(
                new LambdaQueryWrapper<InterviewReport>().eq(InterviewReport::getSessionId, sessionId).last("LIMIT 1")
        );
        if (existing != null) {
            return existing;
        }
        InterviewSession session = sessionMapper.selectById(sessionId);
        Interviewer interviewer = interviewerMapper.selectById(session.getInterviewerId());
        List<QuestionEvaluation> evals = evaluationMapper.selectList(
                new LambdaQueryWrapper<QuestionEvaluation>()
                        .eq(QuestionEvaluation::getSessionId, sessionId)
                        .orderByAsc(QuestionEvaluation::getId)
        );
        List<InterviewMessage> allMsgs = messageMapper.selectList(
                new LambdaQueryWrapper<InterviewMessage>()
                        .eq(InterviewMessage::getSessionId, sessionId)
                        .orderByAsc(InterviewMessage::getId)
        );

        List<LlmMessage> prompt = promptBuilder.buildReportMessages(interviewer, session, evals, allMsgs);
        LlmResponse resp = llmClient.chat(prompt, 0.3, true);

        int overallScore = 75;
        String recommendation = "待定观察";
        List<Map<String, Object>> dimScores = List.of();
        String markdown = resp.content();

        try {
            String cleaned = stripCodeFence(resp.content());
            JsonNode root = objectMapper.readTree(cleaned);
            overallScore = Math.max(0, Math.min(100, root.path("overallScore").asInt(75)));
            recommendation = root.path("recommendation").asText("待定观察");
            markdown = root.path("reportMarkdown").asText(resp.content());
            if (root.path("dimensionScores").isArray()) {
                dimScores = objectMapper.convertValue(root.path("dimensionScores"), List.class);
            }
        } catch (Exception e) {
            log.warn("Failed to parse report JSON cleanly, saving raw markdown: {}", e.getMessage());
        }

        InterviewReport report = InterviewReport.builder()
                .sessionId(sessionId)
                .overallScore(overallScore)
                .recommendation(recommendation)
                .dimensionScores(dimScores)
                .reportMarkdown(markdown)
                .build();
        reportMapper.insert(report);
        return report;
    }

    private AgentDecision runPlanner(
            Interviewer interviewer,
            InterviewSession session,
            InterviewStage currentStage,
            List<InterviewMessage> recentWindow,
            String candidateText
    ) {
        try {
            List<LlmMessage> msgs = promptBuilder.buildPlannerMessages(
                    interviewer, session, currentStage, recentWindow, candidateText);
            LlmResponse resp = llmClient.chat(msgs, 0.2, true);
            String cleaned = stripCodeFence(resp.content());
            AgentDecision parsed = objectMapper.readValue(cleaned, AgentDecision.class);
            if (parsed.getAction() == null || parsed.getAction().isBlank()) {
                parsed.setAction("NEXT_QUESTION");
            }
            if (parsed.getNextInstruction() == null || parsed.getNextInstruction().isBlank()) {
                parsed.setNextInstruction("围绕当前考察维度提出下一个聚焦的问题。");
            }
            return parsed;
        } catch (Exception e) {
            log.warn("Planner JSON parse fallback triggered: {}", e.getMessage());
            return AgentDecision.builder()
                    .action("NEXT_QUESTION")
                    .searchKeywords(List.of())
                    .nextInstruction("基于候选人回答继续深入提问。")
                    .build();
        }
    }

    private InterviewStage applyGuardrails(
            Interviewer interviewer,
            InterviewSession session,
            InterviewStage currentStage,
            AgentDecision decision
    ) {
        int maxRounds = interviewer.getMaxRounds() != null && interviewer.getMaxRounds() > 0
                ? interviewer.getMaxRounds() : 10;

        if (session.getRoundCount() >= maxRounds) {
            decision.setAction("FINISH");
            decision.setNextInstruction("本场面试轮次已满，请礼貌总结并结束本次面试。");
            return InterviewStage.FINISHED;
        }

        if ("FINISH".equals(decision.getAction())) {
            return InterviewStage.FINISHED;
        }

        if ("FOLLOW_UP".equals(decision.getAction()) && session.getFollowUpCount() != null && session.getFollowUpCount() >= 2) {
            decision.setAction("NEXT_QUESTION");
            decision.setNextInstruction("该题追问已达上限，请自然切换到新的考察维度或知识点。");
        }

        if (currentStage == InterviewStage.OPENING) {
            decision.setAction("ADVANCE_STAGE");
            return currentStage.next();
        }

        if ("ADVANCE_STAGE".equals(decision.getAction())) {
            return currentStage.next();
        }

        // Check per-stage round cap
        long stageUserMsgs = messageMapper.selectCount(new LambdaQueryWrapper<InterviewMessage>()
                .eq(InterviewMessage::getSessionId, session.getId())
                .eq(InterviewMessage::getStage, currentStage.name())
                .eq(InterviewMessage::getRole, "USER"));
        if (stageUserMsgs >= currentStage.getSuggestedRounds()) {
            decision.setAction("ADVANCE_STAGE");
            return currentStage.next();
        }

        return currentStage;
    }

    private String buildSearchQuery(AgentDecision decision, String candidateText) {
        StringBuilder sb = new StringBuilder();
        if (decision.getSearchKeywords() != null && !decision.getSearchKeywords().isEmpty()) {
            sb.append(String.join(" ", decision.getSearchKeywords())).append(" ");
        }
        if (decision.getNextInstruction() != null) {
            sb.append(decision.getNextInstruction()).append(" ");
        }
        sb.append(candidateText.length() > 160 ? candidateText.substring(0, 160) : candidateText);
        return sb.toString().trim();
    }

    private String stripCodeFence(String raw) {
        String s = raw == null ? "" : raw.trim();
        if (s.startsWith("```")) {
            s = s.replaceAll("^```(?:json)?\\s*", "").replaceAll("\\s*```$", "").trim();
        }
        return s;
    }

    private String defaultStr(String val, String fallback) {
        return (val == null || val.isBlank()) ? fallback : val.trim();
    }
}
