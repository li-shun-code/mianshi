package com.mianshi;

import com.mianshi.entity.KnowledgeDoc;
import com.mianshi.entity.KnowledgeFolder;
import com.mianshi.rag.VectorlessRagService;
import com.mianshi.service.InterviewerService;
import com.mianshi.service.KnowledgeFolderService;
import com.mianshi.tts.EdgeTtsService;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.test.context.SpringBootTest;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;

import static org.assertj.core.api.Assertions.assertThat;

@SpringBootTest
class Phase3InterviewerTtsRealTest {

    @Autowired
    private InterviewerService interviewerService;

    @Autowired
    private KnowledgeFolderService folderService;

    @Autowired
    private VectorlessRagService ragService;

    @Autowired
    private EdgeTtsService edgeTtsService;

    @Test
    void interviewerFolderBindingAndDuplicateWork() throws Exception {
        KnowledgeFolder root = folderService.createFolder(0L, "Phase3测试目录_" + System.currentTimeMillis(), null);
        KnowledgeFolder sub = folderService.createFolder(root.getId(), "Redis专题", null);

        Path tempMd = Files.createTempFile("redis_test_", ".md");
        Files.writeString(tempMd, "# Redis 持久化\nRDB 是全量快照，AOF 是追加日志。", StandardCharsets.UTF_8);
        KnowledgeDoc doc = ragService.indexDocument(tempMd, sub.getId(), root.getName() + "/Redis专题/redis.md", null);

        InterviewerService.InterviewerSaveRequest req = new InterviewerService.InterviewerSaveRequest();
        req.setName("测试高并发面试官");
        req.setRoleTitle("Redis & 分布式面试官");
        req.setDifficulty("高级");
        req.setAvatarEmoji("🔥");
        req.setSystemPrompt("严格按照绑定的 Redis 资料提问与评分。");
        req.setDimensions(List.of("Redis持久化", "缓存一致性"));
        req.setMaxRounds(6);
        req.setTtsVoice("zh-CN-YunjianNeural");
        req.setTtsRate("+5%");
        req.setBoundFolderIds(List.of(root.getId()));

        InterviewerService.InterviewerView created = interviewerService.create(req);
        assertThat(created.getResolvedDocCount()).isEqualTo(1);
        assertThat(interviewerService.resolveAllowedDocIds(created.getId())).containsExactly(doc.getId());

        InterviewerService.InterviewerView copy = interviewerService.duplicate(created.getId());
        assertThat(copy.getName()).contains("副本");
        assertThat(copy.getBoundFolderIds()).containsExactly(root.getId());
        assertThat(copy.getResolvedDocCount()).isEqualTo(1);

        // Cleanup
        interviewerService.delete(copy.getId());
        interviewerService.delete(created.getId());
        folderService.deleteFolderRecursive(root.getId());
        Files.deleteIfExists(tempMd);
    }

    @Test
    void realEdgeTtsWebSocketSynthesisAndDiskCacheWork() {
        String text = "你好，欢迎参加今天的 Java 架构师模拟面试，请先简单介绍一下你的核心项目。";
        byte[] mp3First = edgeTtsService.synthesize(text, "zh-CN-YunxiNeural", "+0%");
        System.out.println("[REAL EDGE-TTS] synthesized MP3 bytes = " + mp3First.length);
        assertThat(mp3First.length).isGreaterThan(2000);

        long t0 = System.nanoTime();
        byte[] mp3Cached = edgeTtsService.synthesize(text, "zh-CN-YunxiNeural", "+0%");
        long elapsedMs = (System.nanoTime() - t0) / 1_000_000;
        System.out.println("[REAL EDGE-TTS CACHE HIT] bytes = " + mp3Cached.length + " elapsedMs = " + elapsedMs);
        assertThat(mp3Cached).isEqualTo(mp3First);
    }
}
