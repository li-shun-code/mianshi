package com.mianshi.web;

import com.baomidou.mybatisplus.core.conditions.query.LambdaQueryWrapper;
import com.baomidou.mybatisplus.extension.plugins.pagination.Page;
import com.fasterxml.jackson.databind.ObjectMapper;
import com.mianshi.agent.InterviewAgent;
import com.mianshi.agent.InterviewStage;
import com.mianshi.auth.SessionKeys;
import com.mianshi.entity.*;
import com.mianshi.mapper.*;
import com.mianshi.rag.DocumentParser;
import com.mianshi.service.InterviewerService;
import jakarta.servlet.http.HttpSession;
import lombok.RequiredArgsConstructor;
import lombok.extern.slf4j.Slf4j;
import org.springframework.http.HttpHeaders;
import org.springframework.http.MediaType;
import org.springframework.http.ResponseEntity;
import org.springframework.stereotype.Controller;
import org.springframework.ui.Model;
import org.springframework.web.bind.annotation.*;
import org.springframework.web.multipart.MultipartFile;
import org.springframework.web.servlet.mvc.method.annotation.SseEmitter;

import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.*;
import java.util.function.Function;
import java.util.stream.Collectors;

@Slf4j
@Controller
@RequiredArgsConstructor
public class InterviewController {

    private final InterviewAgent interviewAgent;
    private final InterviewSessionMapper sessionMapper;
    private final InterviewMessageMapper messageMapper;
    private final QuestionEvaluationMapper evaluationMapper;
    private final InterviewReportMapper reportMapper;
    private final InterviewerMapper interviewerMapper;
    private final InterviewerService interviewerService;
    private final KnowledgeChunkMapper chunkMapper;
    private final DocumentParser documentParser;
    private final ObjectMapper objectMapper;

    @GetMapping("/interview/{sessionId}")
    public String interviewRoom(@PathVariable Long sessionId, HttpSession httpSession, Model model) {
        InterviewSession session = sessionMapper.selectById(sessionId);
        if (session == null) {
            return "redirect:/";
        }
        Interviewer interviewer = interviewerMapper.selectById(session.getInterviewerId());
        List<InterviewMessage> messages = messageMapper.selectList(
                new LambdaQueryWrapper<InterviewMessage>()
                        .eq(InterviewMessage::getSessionId, sessionId)
                        .orderByAsc(InterviewMessage::getId)
        );

        // Preload chunk citations for existing messages
        Set<Long> allChunkIds = new LinkedHashSet<>();
        for (InterviewMessage m : messages) {
            if (m.getCitedChunkIds() != null) {
                allChunkIds.addAll(m.getCitedChunkIds());
            }
        }
        Map<Long, KnowledgeChunk> chunkMap = allChunkIds.isEmpty() ? Map.of()
                : chunkMapper.selectByIds(allChunkIds).stream()
                .collect(Collectors.toMap(KnowledgeChunk::getId, Function.identity()));

        List<Map<String, Object>> messageViews = new ArrayList<>();
        for (InterviewMessage m : messages) {
            List<Map<String, Object>> citations = new ArrayList<>();
            if (m.getCitedChunkIds() != null) {
                for (Long cid : m.getCitedChunkIds()) {
                    KnowledgeChunk ch = chunkMap.get(cid);
                    if (ch != null) {
                        citations.add(Map.of(
                                "chunkId", ch.getId(),
                                "headingPath", ch.getHeadingPath(),
                                "content", ch.getContent()
                        ));
                    }
                }
            }
            Map<String, Object> mv = new LinkedHashMap<>();
            mv.put("id", m.getId());
            mv.put("role", m.getRole());
            mv.put("stage", m.getStage());
            mv.put("content", m.getContent());
            mv.put("citations", citations);
            mv.put("createdAt", m.getCreatedAt());
            messageViews.add(mv);
        }

        String messagesJson = "[]";
        try {
            messagesJson = objectMapper.writeValueAsString(messageViews);
        } catch (Exception ignored) {}

        model.addAttribute("activeNav", "home");
        model.addAttribute("nickname", httpSession.getAttribute(SessionKeys.NICKNAME));
        model.addAttribute("username", httpSession.getAttribute(SessionKeys.USERNAME));
        model.addAttribute("interviewSession", session);
        model.addAttribute("interviewer", interviewer);
        model.addAttribute("boundDocCount", interviewerService.resolveAllowedDocIds(interviewer.getId()).size());
        model.addAttribute("stages", InterviewStage.values());
        model.addAttribute("messagesJson", messagesJson);
        return "interview";
    }

    @GetMapping("/report/{sessionId}")
    public String reportPage(@PathVariable Long sessionId, HttpSession httpSession, Model model) {
        InterviewSession session = sessionMapper.selectById(sessionId);
        if (session == null) {
            return "redirect:/history";
        }
        Interviewer interviewer = interviewerMapper.selectById(session.getInterviewerId());
        InterviewReport report = interviewAgent.finishAndGenerateReport(sessionId);
        List<QuestionEvaluation> evals = evaluationMapper.selectList(
                new LambdaQueryWrapper<QuestionEvaluation>()
                        .eq(QuestionEvaluation::getSessionId, sessionId)
                        .orderByAsc(QuestionEvaluation::getId)
        );
        List<InterviewMessage> messages = messageMapper.selectList(
                new LambdaQueryWrapper<InterviewMessage>()
                        .eq(InterviewMessage::getSessionId, sessionId)
                        .orderByAsc(InterviewMessage::getId)
        );

        // Map cited chunk IDs to heading paths for display
        Set<Long> chunkIds = new LinkedHashSet<>();
        for (QuestionEvaluation e : evals) {
            if (e.getCitedChunkIds() != null) chunkIds.addAll(e.getCitedChunkIds());
        }
        Map<Long, String> chunkSourceMap = chunkIds.isEmpty() ? Map.of()
                : chunkMapper.selectByIds(chunkIds).stream()
                .collect(Collectors.toMap(KnowledgeChunk::getId, KnowledgeChunk::getHeadingPath));

        model.addAttribute("activeNav", "history");
        model.addAttribute("nickname", httpSession.getAttribute(SessionKeys.NICKNAME));
        model.addAttribute("username", httpSession.getAttribute(SessionKeys.USERNAME));
        model.addAttribute("interviewSession", session);
        model.addAttribute("interviewer", interviewer);
        model.addAttribute("report", report);
        model.addAttribute("evaluations", evals);
        model.addAttribute("chunkSourceMap", chunkSourceMap);
        model.addAttribute("messages", messages);
        return "report";
    }

    @GetMapping("/history")
    public String historyPage(
            @RequestParam(defaultValue = "1") int page,
            @RequestParam(required = false) String status,
            HttpSession httpSession,
            Model model
    ) {
        Long userId = (Long) httpSession.getAttribute(SessionKeys.USER_ID);
        LambdaQueryWrapper<InterviewSession> wrapper = new LambdaQueryWrapper<InterviewSession>()
                .eq(InterviewSession::getUserId, userId)
                .orderByDesc(InterviewSession::getId);
        if (status != null && !status.isBlank()) {
            wrapper.eq(InterviewSession::getStatus, status);
        }
        Page<InterviewSession> result = sessionMapper.selectPage(new Page<>(page, 12), wrapper);

        Map<Long, Interviewer> interviewerMap = interviewerMapper.selectList(new LambdaQueryWrapper<>())
                .stream().collect(Collectors.toMap(Interviewer::getId, Function.identity()));
        Map<Long, InterviewReport> reportMap = reportMapper.selectList(new LambdaQueryWrapper<>())
                .stream().collect(Collectors.toMap(InterviewReport::getSessionId, Function.identity(), (a, b) -> a));

        model.addAttribute("activeNav", "history");
        model.addAttribute("nickname", httpSession.getAttribute(SessionKeys.NICKNAME));
        model.addAttribute("username", httpSession.getAttribute(SessionKeys.USERNAME));
        model.addAttribute("pageData", result);
        model.addAttribute("statusFilter", status == null ? "" : status);
        model.addAttribute("interviewerMap", interviewerMap);
        model.addAttribute("reportMap", reportMap);
        return "history";
    }

    @PostMapping("/api/interview/start")
    @ResponseBody
    public Map<String, Object> startInterview(@RequestBody Map<String, Object> body, HttpSession httpSession) {
        Long userId = (Long) httpSession.getAttribute(SessionKeys.USER_ID);
        Long interviewerId = Long.parseLong(body.get("interviewerId").toString());
        String candidateName = String.valueOf(body.getOrDefault("candidateName", "候选人"));
        String resumeText = String.valueOf(body.getOrDefault("resumeText", ""));
        Long resumeId = body.get("resumeId") == null || body.get("resumeId").toString().isBlank()
                ? null : Long.parseLong(body.get("resumeId").toString());
        Long resumeVersionId = body.get("resumeVersionId") == null || body.get("resumeVersionId").toString().isBlank()
                ? null : Long.parseLong(body.get("resumeVersionId").toString());

        InterviewSession session = interviewAgent.startInterview(
                userId, interviewerId, candidateName, resumeId, resumeVersionId, resumeText);
        return Map.of("success", true, "sessionId", session.getId());
    }

    @PostMapping("/api/interview/parse-resume-file")
    @ResponseBody
    public Map<String, Object> parseResumeFile(@RequestParam("file") MultipartFile file) {
        try {
            String origName = file.getOriginalFilename() == null ? "resume.txt" : file.getOriginalFilename();
            String ext = documentParser.getExtension(origName);
            Path tmp = Files.createTempFile("resume_upload_", "." + ext);
            try {
                file.transferTo(tmp);
                String text = documentParser.parseText(tmp);
                return Map.of("success", true, "text", text);
            } finally {
                Files.deleteIfExists(tmp);
            }
        } catch (Exception e) {
            return Map.of("success", false, "message", "解析简历文件失败：" + e.getMessage());
        }
    }

    @PostMapping(value = "/api/interview/{sessionId}/chat", produces = MediaType.TEXT_EVENT_STREAM_VALUE)
    public SseEmitter chatStream(@PathVariable Long sessionId, @RequestBody Map<String, String> body) {
        String content = body.getOrDefault("content", "").trim();
        SseEmitter emitter = new SseEmitter(180_000L);

        Thread.startVirtualThread(() -> {
            try {
                if (content.isEmpty()) {
                    emitter.send(SseEmitter.event().name("error").data("回答内容不能为空"));
                    emitter.complete();
                    return;
                }
                InterviewAgent.TurnMetadata meta = interviewAgent.handleCandidateMessage(sessionId, content, delta -> {
                    try {
                        String payload = objectMapper.writeValueAsString(Map.of("delta", delta));
                        emitter.send(SseEmitter.event().name("delta").data(payload));
                    } catch (Exception ignored) {}
                });
                emitter.send(SseEmitter.event().name("meta").data(objectMapper.writeValueAsString(meta)));
                emitter.send(SseEmitter.event().name("done").data("[DONE]"));
                emitter.complete();
            } catch (Exception e) {
                log.error("Interview SSE error on session {}", sessionId, e);
                try {
                    emitter.send(SseEmitter.event().name("error").data(
                            objectMapper.writeValueAsString(Map.of("message", e.getMessage()))));
                } catch (Exception ignored) {}
                emitter.complete();
            }
        });
        return emitter;
    }

    @PostMapping("/api/interview/{sessionId}/finish")
    @ResponseBody
    public Map<String, Object> finishInterview(@PathVariable Long sessionId) {
        InterviewReport report = interviewAgent.finishAndGenerateReport(sessionId);
        return Map.of("success", true, "reportId", report.getId(), "sessionId", sessionId);
    }

    @GetMapping("/api/report/{sessionId}/export-md")
    public ResponseEntity<byte[]> exportReportMarkdown(@PathVariable Long sessionId) {
        InterviewSession session = sessionMapper.selectById(sessionId);
        Interviewer interviewer = interviewerMapper.selectById(session.getInterviewerId());
        InterviewReport report = interviewAgent.finishAndGenerateReport(sessionId);

        StringBuilder md = new StringBuilder();
        md.append("# 模拟面试复盘报告\n\n");
        md.append("- **候选人**：").append(session.getCandidateName()).append("\n");
        md.append("- **面试官**：").append(interviewer.getName()).append("（").append(interviewer.getRoleTitle()).append("）\n");
        md.append("- **综合评分**：").append(report.getOverallScore()).append(" / 100\n");
        md.append("- **录用建议**：").append(report.getRecommendation()).append("\n\n");
        md.append(report.getReportMarkdown()).append("\n");

        String filename = URLEncoder.encode("面试复盘报告_" + session.getCandidateName() + "_" + sessionId + ".md", StandardCharsets.UTF_8);
        return ResponseEntity.ok()
                .header(HttpHeaders.CONTENT_DISPOSITION, "attachment; filename*=UTF-8''" + filename)
                .contentType(MediaType.parseMediaType("text/markdown; charset=UTF-8"))
                .body(md.toString().getBytes(StandardCharsets.UTF_8));
    }
}
