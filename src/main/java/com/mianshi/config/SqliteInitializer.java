package com.mianshi.config;

import com.baomidou.mybatisplus.core.conditions.query.LambdaQueryWrapper;
import com.mianshi.auth.PasswordEncoder;
import com.mianshi.entity.Interviewer;
import com.mianshi.entity.SysUser;
import com.mianshi.mapper.InterviewerMapper;
import com.mianshi.mapper.SysUserMapper;
import jakarta.annotation.PostConstruct;
import lombok.RequiredArgsConstructor;
import lombok.extern.slf4j.Slf4j;
import org.springframework.core.io.ClassPathResource;
import org.springframework.stereotype.Component;

import javax.sql.DataSource;
import java.nio.charset.StandardCharsets;
import java.sql.Connection;
import java.sql.Statement;
import java.util.List;

@Slf4j
@Component
@RequiredArgsConstructor
public class SqliteInitializer {

    private final DataSource dataSource;
    private final SysUserMapper sysUserMapper;
    private final InterviewerMapper interviewerMapper;
    private final PasswordEncoder passwordEncoder;
    private final com.mianshi.service.LlmConfigService llmConfigService;

    @PostConstruct
    public void init() {
        initSchema();
        seedDefaultAdmin();
        seedDefaultInterviewers();
        llmConfigService.seedFromPropertiesIfEmpty();
    }

    private void initSchema() {
        try {
            ClassPathResource resource = new ClassPathResource("schema.sql");
            String sql = resource.getContentAsString(StandardCharsets.UTF_8);
            try (Connection conn = dataSource.getConnection();
                 Statement stmt = conn.createStatement()) {
                stmt.execute("PRAGMA journal_mode=WAL;");
                stmt.execute("PRAGMA busy_timeout=5000;");
                stmt.execute("PRAGMA foreign_keys=ON;");

                StringBuilder current = new StringBuilder();
                for (String rawLine : sql.split("\\R")) {
                    String trimmed = rawLine.trim();
                    if (trimmed.isEmpty() || trimmed.startsWith("--")) {
                        continue;
                    }
                    current.append(rawLine).append('\n');
                    if (trimmed.endsWith(";")) {
                        String statement = current.toString().trim();
                        stmt.execute(statement);
                        current.setLength(0);
                    }
                }
            }
            log.info("SQLite schema and FTS5 virtual table initialized successfully.");
        } catch (Exception e) {
            throw new IllegalStateException("Failed to initialize SQLite schema", e);
        }
    }

    private void seedDefaultAdmin() {
        Long count = sysUserMapper.selectCount(new LambdaQueryWrapper<>());
        if (count != null && count > 0) {
            return;
        }
        String salt = passwordEncoder.generateSalt();
        String hash = passwordEncoder.hash("admin123", salt);
        SysUser admin = SysUser.builder()
                .username("admin")
                .passwordHash(hash)
                .salt(salt)
                .nickname("系统管理员")
                .role("ADMIN")
                .build();
        sysUserMapper.insert(admin);
        log.info("Default admin account seeded: admin / admin123");
    }

    private void seedDefaultInterviewers() {
        Long count = interviewerMapper.selectCount(new LambdaQueryWrapper<>());
        if (count != null && count > 0) {
            return;
        }
        interviewerMapper.insert(Interviewer.builder()
                .name("林架构")
                .roleTitle("Java 后端架构面试官")
                .difficulty("中高级")
                .avatarEmoji("🧑‍💻")
                .systemPrompt("""
                        你是一位拥有 10 年大型互联网后端架构经验的资深 Java 面试官。
                        风格严谨务实，注重底层原理与生产实战，喜欢从候选人的项目经历切入，顺藤摸瓜深挖并发安全、JVM 调优、MySQL 索引与锁、Redis 缓存一致性以及高可用容灾设计。
                        提问简洁自然，一次只问一个核心问题，不直接泄露标准答案。
                        """)
                .dimensions(List.of("Java并发与JUC", "JVM原理与调优", "MySQL与事务锁", "Redis与缓存架构", "分布式与高可用"))
                .maxRounds(10)
                .ttsVoice("zh-CN-YunxiNeural")
                .ttsRate("+5%")
                .build());

        interviewerMapper.insert(Interviewer.builder()
                .name("苏总监")
                .roleTitle("全栈技术与工程效能面试官")
                .difficulty("中级")
                .avatarEmoji("👩‍💼")
                .systemPrompt("""
                        你是一位温和但考察精准的研发总监，关注候选人的工程落地能力、问题拆解思路、代码可维护性与团队协作意识。
                        当候选人卡壳时会给出恰当的引导提示，但要求回答具备清晰的因果逻辑与真实落地细节。
                        """)
                .dimensions(List.of("系统设计与拆解", "项目难点复盘", "代码质量与工程规范", "排障与性能优化", "沟通与协作"))
                .maxRounds(8)
                .ttsVoice("zh-CN-XiaoxiaoNeural")
                .ttsRate("+0%")
                .build());

        log.info("Seeded 2 default interviewers.");
    }
}
