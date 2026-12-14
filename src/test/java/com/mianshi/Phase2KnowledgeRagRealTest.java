package com.mianshi;

import com.baomidou.mybatisplus.core.conditions.query.LambdaQueryWrapper;
import com.mianshi.entity.KnowledgeDoc;
import com.mianshi.entity.KnowledgeFolder;
import com.mianshi.entity.UploadTask;
import com.mianshi.mapper.KnowledgeDocMapper;
import com.mianshi.mapper.KnowledgeFolderMapper;
import com.mianshi.rag.VectorlessRagService;
import com.mianshi.service.ChunkUploadService;
import com.mianshi.service.KnowledgeFolderService;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.test.context.SpringBootTest;
import org.springframework.mock.web.MockMultipartFile;

import java.io.ByteArrayOutputStream;
import java.nio.charset.StandardCharsets;
import java.util.List;
import java.util.zip.ZipEntry;
import java.util.zip.ZipOutputStream;

import static org.assertj.core.api.Assertions.assertThat;

@SpringBootTest
class Phase2KnowledgeRagRealTest {

    @Autowired
    private ChunkUploadService chunkUploadService;

    @Autowired
    private KnowledgeFolderService folderService;

    @Autowired
    private KnowledgeFolderMapper folderMapper;

    @Autowired
    private KnowledgeDocMapper docMapper;

    @Autowired
    private VectorlessRagService ragService;

    @Test
    void resumableArchiveUploadPreservesHierarchyAndSupportsRealVectorlessRag() throws Exception {
        byte[] zipBytes = buildSampleMultiLevelZip();
        int mid = zipBytes.length / 2;
        byte[] part0 = new byte[mid];
        byte[] part1 = new byte[zipBytes.length - mid];
        System.arraycopy(zipBytes, 0, part0, 0, mid);
        System.arraycopy(zipBytes, mid, part1, 0, part1.length);

        String fileHash = "phase2_test_zip_" + System.currentTimeMillis();

        // Step 1: Initial check
        ChunkUploadService.CheckResult check1 = chunkUploadService.checkUpload(
                fileHash, "Java面经合集.zip", zipBytes.length, mid, 2, 0L);
        assertThat(check1.instantUpload()).isFalse();
        assertThat(check1.uploadedChunks()).isEmpty();

        // Step 2: Upload chunk 0 only, then simulate disconnect & resume check
        chunkUploadService.saveChunk(fileHash, 0, new MockMultipartFile("file", "p0", "application/octet-stream", part0));
        ChunkUploadService.CheckResult checkResume = chunkUploadService.checkUpload(
                fileHash, "Java面经合集.zip", zipBytes.length, mid, 2, 0L);
        assertThat(checkResume.uploadedChunks()).containsExactly(0);

        // Step 3: Upload missing chunk 1 & trigger merge + async extraction/indexing
        chunkUploadService.saveChunk(fileHash, 1, new MockMultipartFile("file", "p1", "application/octet-stream", part1));
        UploadTask merged = chunkUploadService.mergeAndProcess(fileHash);

        // Step 4: Poll until async virtual thread finishes READY
        UploadTask finalTask = merged;
        for (int i = 0; i < 40; i++) {
            Thread.sleep(200);
            finalTask = chunkUploadService.getTask(merged.getId());
            if ("READY".equals(finalTask.getStatus()) || "FAILED".equals(finalTask.getStatus())) {
                break;
            }
        }
        assertThat(finalTask.getStatus())
                .withFailMessage("Upload task failed: %s", finalTask.getErrorMsg())
                .isEqualTo("READY");

        // Step 5: Verify original multi-level folder hierarchy is preserved!
        KnowledgeFolder rootFolder = folderMapper.selectOne(new LambdaQueryWrapper<KnowledgeFolder>()
                .eq(KnowledgeFolder::getName, "Java面经")
                .eq(KnowledgeFolder::getParentId, 0L)
                .last("LIMIT 1"));
        assertThat(rootFolder).isNotNull();

        KnowledgeFolder concFolder = folderMapper.selectOne(new LambdaQueryWrapper<KnowledgeFolder>()
                .eq(KnowledgeFolder::getParentId, rootFolder.getId())
                .eq(KnowledgeFolder::getName, "并发编程")
                .last("LIMIT 1"));
        assertThat(concFolder).isNotNull();
        assertThat(concFolder.getFullPath()).isEqualTo("/Java面经/并发编程");

        List<Long> descendantDocIds = folderService.listDescendantDocIds(rootFolder.getId());
        assertThat(descendantDocIds).hasSizeGreaterThanOrEqualTo(2);

        KnowledgeDoc aqsDoc = docMapper.selectOne(new LambdaQueryWrapper<KnowledgeDoc>()
                .eq(KnowledgeDoc::getFolderId, concFolder.getId())
                .eq(KnowledgeDoc::getFileName, "AQS原理.md")
                .last("LIMIT 1"));
        assertThat(aqsDoc).isNotNull();
        assertThat(aqsDoc.getRelativePath()).isEqualTo("Java面经/并发编程/AQS原理.md");
        assertThat(aqsDoc.getChunkCount()).isGreaterThan(0);

        // Step 6: Real Vectorless RAG with LLM query expansion (colloquial query -> AQS!)
        VectorlessRagService.RagSearchResult result = ragService.search(
                "Java 多线程排队抢锁底层是怎么实现的？",
                descendantDocIds,
                3,
                true
        );
        System.out.println("[REAL RAG EXPANDED KEYWORDS] " + result.expandedKeywords());
        result.hits().forEach(h -> System.out.println("[REAL RAG HIT] path=" + h.headingPath() + " score=" + h.bm25Score()));

        assertThat(result.expandedKeywords()).isNotEmpty();
        assertThat(result.hits()).isNotEmpty();
        assertThat(result.hits().getFirst().headingPath()).contains("AQS");

        // Step 7: Recursive folder deletion cleans up folders, docs & FTS5 index
        folderService.deleteFolderRecursive(rootFolder.getId());
        assertThat(folderMapper.selectById(concFolder.getId())).isNull();
        assertThat(docMapper.selectById(aqsDoc.getId())).isNull();
        VectorlessRagService.RagSearchResult afterDelete = ragService.search("AQS CLH 同步队列", descendantDocIds, 3, false);
        assertThat(afterDelete.hits()).isEmpty();
    }

    private byte[] buildSampleMultiLevelZip() throws Exception {
        ByteArrayOutputStream baos = new ByteArrayOutputStream();
        try (ZipOutputStream zos = new ZipOutputStream(baos, StandardCharsets.UTF_8)) {
            addZipEntry(zos, "Java面经/并发编程/AQS原理.md", """
                    # AQS 抽象队列同步器

                    ## 核心数据结构
                    AQS（AbstractQueuedSynchronizer）底层维护了一个 volatile int state 状态变量和一个 FIFO 双向 CLH 同步队列。

                    ## 独占锁获取流程
                    当多个线程并发竞争独占锁（如 ReentrantLock）时，首先通过 CAS 尝试修改 state 从 0 变为 1。
                    竞争失败的线程会被封装为 Node 节点尾插进入 CLH 队列，并通过 LockSupport.park() 挂起等待前驱节点释放锁后唤醒。
                    """);
            addZipEntry(zos, "Java面经/存储引擎/MySQL索引与锁.md", """
                    # InnoDB 索引与行锁

                    ## 间隙锁与临键锁
                    在可重复读（RR）隔离级别下，InnoDB 默认使用 Next-Key Lock（临键锁 = 记录锁 + 间隙锁）防止幻读。
                    """);
            // macOS junk file should be ignored automatically
            addZipEntry(zos, "__MACOSX/Java面经/._AQS原理.md", "junk");
        }
        return baos.toByteArray();
    }

    private void addZipEntry(ZipOutputStream zos, String name, String content) throws Exception {
        zos.putNextEntry(new ZipEntry(name));
        zos.write(content.getBytes(StandardCharsets.UTF_8));
        zos.closeEntry();
    }
}
