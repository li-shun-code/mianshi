package com.mianshi;

import com.baomidou.mybatisplus.core.conditions.query.LambdaQueryWrapper;
import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import com.mianshi.auth.CaptchaGenerator;
import com.mianshi.auth.PasswordEncoder;
import com.mianshi.entity.Interviewer;
import com.mianshi.entity.SysUser;
import com.mianshi.llm.LlmClient;
import com.mianshi.llm.LlmMessage;
import com.mianshi.llm.LlmResponse;
import com.mianshi.mapper.InterviewerMapper;
import com.mianshi.mapper.SysUserMapper;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.test.context.SpringBootTest;

import javax.sql.DataSource;
import java.sql.Connection;
import java.sql.ResultSet;
import java.sql.Statement;
import java.util.ArrayList;
import java.util.List;

import static org.assertj.core.api.Assertions.assertThat;

@SpringBootTest
class Phase1RealIntegrationTest {

    @Autowired
    private DataSource dataSource;

    @Autowired
    private SysUserMapper sysUserMapper;

    @Autowired
    private InterviewerMapper interviewerMapper;

    @Autowired
    private PasswordEncoder passwordEncoder;

    @Autowired
    private CaptchaGenerator captchaGenerator;

    @Autowired
    private LlmClient llmClient;

    @Autowired
    private ObjectMapper objectMapper;

    @Test
    void sqliteWalFts5AndSeedDataWork() throws Exception {
        try (Connection conn = dataSource.getConnection();
             Statement stmt = conn.createStatement()) {
            try (ResultSet rs = stmt.executeQuery("PRAGMA journal_mode;")) {
                assertThat(rs.next()).isTrue();
                assertThat(rs.getString(1)).isEqualToIgnoringCase("wal");
            }
            try (ResultSet rs = stmt.executeQuery(
                    "SELECT name FROM sqlite_master WHERE type='table' AND name='knowledge_chunk_fts';")) {
                assertThat(rs.next()).isTrue();
            }
        }

        SysUser admin = sysUserMapper.selectOne(new LambdaQueryWrapper<SysUser>().eq(SysUser::getUsername, "admin"));
        assertThat(admin).isNotNull();
        assertThat(passwordEncoder.matches("admin123", admin.getSalt(), admin.getPasswordHash())).isTrue();

        List<Interviewer> interviewers = interviewerMapper.selectList(new LambdaQueryWrapper<>());
        assertThat(interviewers).hasSizeGreaterThanOrEqualTo(2);
        assertThat(interviewers.getFirst().getDimensions()).isNotEmpty();

        CaptchaGenerator.CaptchaResult captcha = captchaGenerator.generate();
        assertThat(captcha.code()).hasSize(4);
        assertThat(captcha.pngBytes().length).isGreaterThan(500);
    }

    @Test
    void realLlmSyncJsonDecisionWorks() throws Exception {
        LlmResponse response = llmClient.chat(List.of(
                LlmMessage.system("""
                        你是一个技术面试官决策器。请严格只输出合法 JSON，不要包含 markdown 代码块，字段如下：
                        {"action":"FOLLOW_UP","score":4,"reason":"简短中文原因"}
                        """),
                LlmMessage.user("候选人回答：ConcurrentHashMap 在 JDK 1.8 中使用 CAS + synchronized 锁住链表或红黑树头节点，提升了并发度。")
        ), 0.2, true);

        System.out.println("[REAL LLM JSON] model=" + response.model() + " content=" + response.content());
        assertThat(response.content()).isNotBlank();
        String cleaned = response.content().trim();
        if (cleaned.startsWith("```")) {
            cleaned = cleaned.replaceAll("^```(?:json)?\\s*", "").replaceAll("\\s*```$", "").trim();
        }
        JsonNode node = objectMapper.readTree(cleaned);
        assertThat(node.has("action")).isTrue();
        assertThat(node.has("score")).isTrue();
    }

    @Test
    void realLlmStreamingChatWorks() {
        List<String> chunks = new ArrayList<>();
        LlmResponse response = llmClient.streamChat(List.of(
                LlmMessage.system("你是一位专业简洁的 Java 面试官，用不超过 40 个中文字向候选人打招呼并请他做自我介绍。"),
                LlmMessage.user("面试官你好，我准备好开始面试了。")
        ), 0.7, chunks::add);

        System.out.println("[REAL LLM STREAM] chunks=" + chunks.size() + " content=" + response.content());
        assertThat(chunks).isNotEmpty();
        assertThat(response.content()).isNotBlank();
        assertThat(String.join("", chunks)).isEqualTo(response.content());
    }
}
