package com.mianshi;

import com.baomidou.mybatisplus.core.conditions.query.LambdaQueryWrapper;
import com.mianshi.agent.InterviewAgent;
import com.mianshi.entity.*;
import com.mianshi.mapper.InterviewMessageMapper;
import com.mianshi.mapper.InterviewSessionMapper;
import com.mianshi.mapper.QuestionEvaluationMapper;
import com.mianshi.rag.VectorlessRagService;
import com.mianshi.service.InterviewerService;
import com.mianshi.service.KnowledgeFolderService;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.test.context.SpringBootTest;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;

import static org.assertj.core.api.Assertions.assertThat;

@SpringBootTest
class Phase4InterviewAgentRealTest {

    @Autowired
    private InterviewAgent interviewAgent;

    @Autowired
    private InterviewerService interviewerService;

    @Autowired
    private KnowledgeFolderService folderService;

    @Autowired
    private VectorlessRagService ragService;

    @Autowired
    private InterviewSessionMapper sessionMapper;

    @Autowired
    private InterviewMessageMapper messageMapper;

    @Autowired
    private QuestionEvaluationMapper evaluationMapper;

    @Test
    void fullEndToEndSelfBuiltAgentInterviewWithGroundedRagAndReport() throws Exception {
        // 1. Upload & bind a specific knowledge doc so we can verify grounded citations
        KnowledgeFolder folder = folderService.createFolder(0L, "Phase4_Redis规范_" + System.currentTimeMillis(), null);
        Path tempMd = Files.createTempFile("redis_spec_", ".md");
        Files.writeString(tempMd, """
                # 团队 Redis 生产规范

                ## 缓存雪崩与穿透防护
                1. 缓存雪崩防护：所有热点 Key 的过期时间必须增加 10% 到 20% 的随机抖动值，禁止大批 Key 在整点同时失效。
                2. 缓存穿透防护：对高频不存在的 ID 使用布隆过滤器拦截，并缓存 60 秒空对象。
                3. 分布式锁规范：必须使用 Redisson 看门狗机制自动续期，锁默认过期时间为 30 秒，禁止手工写死 SETNX 无超时锁。
                """, StandardCharsets.UTF_8);
        ragService.indexDocument(tempMd, folder.getId(), folder.getName() + "/redis_spec.md", null);

        InterviewerService.InterviewerSaveRequest req = new InterviewerService.InterviewerSaveRequest();
        req.setName("陈架构（Phase4测试）");
        req.setRoleTitle("Java 后端架构面试官");
        req.setDifficulty("高级");
        req.setAvatarEmoji("🧪");
        req.setSystemPrompt("你是严谨的 Java 架构面试官，重点考察高并发与 Redis 规范，提问简洁。");
        req.setDimensions(List.of("Redis缓存规范", "高并发架构"));
        req.setMaxRounds(6);
        req.setTtsVoice("zh-CN-YunxiNeural");
        req.setTtsRate("+0%");
        req.setBoundFolderIds(List.of(folder.getId()));
        InterviewerService.InterviewerView interviewer = interviewerService.create(req);

        // 2. Start interview
        InterviewSession session = interviewAgent.startInterview(
                1L,
                interviewer.getId(),
                "张同学",
                null,
                null,
                "4 年 Java 后端经验，主导过日均千万级订单的 Redis 缓存与分布式锁改造。"
        );
        assertThat(session.getId()).isNotNull();
        List<InterviewMessage> initMsgs = messageMapper.selectList(
                new LambdaQueryWrapper<InterviewMessage>().eq(InterviewMessage::getSessionId, session.getId()));
        assertThat(initMsgs).hasSize(1);
        System.out.println("[REAL AGENT OPENING] " + initMsgs.getFirst().getContent());

        // 3. Round 1 (OPENING -> PROJECT_DEEP_DIVE)
        List<String> stream1 = new ArrayList<>();
        InterviewAgent.TurnMetadata meta1 = interviewAgent.handleCandidateMessage(
                session.getId(),
                "面试官你好，我叫张同学，4 年 Java 经验，最近在订单系统里做了 Redis 缓存雪崩和分布式锁改造。",
                stream1::add
        );
        System.out.println("[REAL AGENT ROUND 1] stage=" + meta1.stage() + " citations=" + meta1.citations().size()
                + " reply=" + String.join("", stream1));
        assertThat(stream1).isNotEmpty();
        assertThat(meta1.stage()).isEqualTo("PROJECT_DEEP_DIVE");
        assertThat(meta1.citations()).isNotEmpty();

        // 4. Round 2 (Technical answer -> hidden evaluation + RAG citation)
        List<String> stream2 = new ArrayList<>();
        InterviewAgent.TurnMetadata meta2 = interviewAgent.handleCandidateMessage(
                session.getId(),
                "我们给热点 Key 过期时间加了 15% 随机抖动防缓存雪崩，用布隆过滤器防穿透，分布式锁用的是 Redisson 看门狗自动续期。",
                stream2::add
        );
        System.out.println("[REAL AGENT ROUND 2] stage=" + meta2.stage() + " action=" + meta2.action()
                + " citations=" + meta2.citations().size() + " reply=" + String.join("", stream2));
        assertThat(stream2).isNotEmpty();
        assertThat(meta2.citations()).isNotEmpty();

        List<QuestionEvaluation> evals = evaluationMapper.selectList(
                new LambdaQueryWrapper<QuestionEvaluation>().eq(QuestionEvaluation::getSessionId, session.getId()));
        assertThat(evals).isNotEmpty();
        System.out.println("[REAL AGENT HIDDEN EVAL] dim=" + evals.getFirst().getDimension()
                + " score=" + evals.getFirst().getScore() + " strengths=" + evals.getFirst().getStrengths());

        // 5. Finish & generate structured report
        InterviewReport report = interviewAgent.finishAndGenerateReport(session.getId());
        System.out.println("[REAL AGENT REPORT] score=" + report.getOverallScore()
                + " rec=" + report.getRecommendation()
                + " dims=" + report.getDimensionScores().size());
        assertThat(report.getOverallScore()).isBetween(0, 100);
        assertThat(report.getRecommendation()).isNotBlank();
        assertThat(report.getReportMarkdown()).isNotBlank();

        // Cleanup test records
        sessionMapper.deleteById(session.getId());
        interviewerService.delete(interviewer.getId());
        folderService.deleteFolderRecursive(folder.getId());
        Files.deleteIfExists(tempMd);
    }
}
