package com.mianshi.rag;

import com.baomidou.mybatisplus.core.conditions.query.LambdaQueryWrapper;
import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import com.mianshi.entity.KnowledgeChunk;
import com.mianshi.entity.KnowledgeDoc;
import com.mianshi.llm.LlmClient;
import com.mianshi.llm.LlmMessage;
import com.mianshi.llm.LlmResponse;
import com.mianshi.mapper.KnowledgeChunkMapper;
import com.mianshi.mapper.KnowledgeDocMapper;
import com.mianshi.mapper.KnowledgeFtsMapper;
import lombok.RequiredArgsConstructor;
import lombok.extern.slf4j.Slf4j;
import org.springframework.stereotype.Service;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.*;
import java.util.function.Function;
import java.util.stream.Collectors;

@Slf4j
@Service
@RequiredArgsConstructor
public class VectorlessRagService {

    private final DocumentParser documentParser;
    private final StructuralChunker structuralChunker;
    private final ChineseTextTokenizer tokenizer;
    private final KnowledgeDocMapper docMapper;
    private final KnowledgeChunkMapper chunkMapper;
    private final KnowledgeFtsMapper ftsMapper;
    private final LlmClient llmClient;
    private final ObjectMapper objectMapper;

    public record RagHit(
            Long chunkId,
            Long docId,
            String docTitle,
            String relativePath,
            String headingPath,
            String content,
            double bm25Score
    ) {}

    public record RagSearchResult(
            String query,
            List<String> expandedKeywords,
            List<RagHit> hits
    ) {}

    public KnowledgeDoc indexDocument(
            Path filePath,
            Long folderId,
            String relativePath,
            String fileHash
    ) {
        String fileName = filePath.getFileName().toString();
        String title = stripExtension(fileName);
        String ext = documentParser.getExtension(fileName);
        long size = 0L;
        try {
            size = Files.size(filePath);
        } catch (Exception ignored) {}

        KnowledgeDoc doc = KnowledgeDoc.builder()
                .folderId(folderId == null ? 0L : folderId)
                .title(title)
                .fileName(fileName)
                .relativePath(relativePath)
                .fileType(ext)
                .fileSize(size)
                .fileHash(fileHash)
                .storagePath(filePath.toAbsolutePath().normalize().toString())
                .toc(List.of())
                .chunkCount(0)
                .status("INDEXING")
                .build();
        docMapper.insert(doc);

        try {
            String rawText = documentParser.parseText(filePath);
            StructuralChunker.ChunkingResult chunking = structuralChunker.chunk(relativePath, rawText);

            for (StructuralChunker.ChunkDraft draft : chunking.chunks()) {
                String tokenizedContent = tokenizer.tokenizeForIndex(draft.content());
                String headingTokens = tokenizer.tokenizeForIndex(draft.headingPath());

                KnowledgeChunk chunk = KnowledgeChunk.builder()
                        .docId(doc.getId())
                        .chunkIndex(draft.chunkIndex())
                        .headingPath(draft.headingPath())
                        .content(draft.content())
                        .tokenizedContent(tokenizedContent)
                        .charCount(draft.content().length())
                        .build();
                chunkMapper.insert(chunk);
                ftsMapper.insertFts(chunk.getId(), doc.getId(), headingTokens, tokenizedContent);
            }

            doc.setToc(chunking.toc());
            doc.setChunkCount(chunking.chunks().size());
            doc.setStatus("READY");
            doc.setErrorMsg(null);
            docMapper.updateById(doc);
            return doc;
        } catch (Exception e) {
            doc.setStatus("FAILED");
            doc.setErrorMsg(e.getMessage());
            docMapper.updateById(doc);
            throw e;
        }
    }

    public void deleteDocumentIndex(Long docId) {
        ftsMapper.deleteByDocId(docId);
        chunkMapper.delete(new LambdaQueryWrapper<KnowledgeChunk>().eq(KnowledgeChunk::getDocId, docId));
    }

    public RagSearchResult search(String query, List<Long> allowedDocIds, int topK, boolean expandWithLlm) {
        if (query == null || query.isBlank()) {
            return new RagSearchResult("", List.of(), List.of());
        }
        if (allowedDocIds != null && allowedDocIds.isEmpty()) {
            return new RagSearchResult(query, List.of(), List.of());
        }

        List<String> expandedKeywords = expandWithLlm ? expandKeywordsWithLlm(query) : List.of();
        String matchQuery = tokenizer.buildFtsQuery(query, expandedKeywords);
        if (matchQuery.isBlank()) {
            return new RagSearchResult(query, expandedKeywords, List.of());
        }

        List<KnowledgeFtsMapper.FtsHit> ftsHits = ftsMapper.search(matchQuery, allowedDocIds, Math.max(topK * 2, 8));
        if (ftsHits.isEmpty()) {
            return new RagSearchResult(query, expandedKeywords, List.of());
        }

        List<Long> topChunkIds = ftsHits.stream().limit(topK).map(KnowledgeFtsMapper.FtsHit::getChunkId).toList();
        Map<Long, KnowledgeChunk> chunkMap = chunkMapper.selectByIds(topChunkIds).stream()
                .collect(Collectors.toMap(KnowledgeChunk::getId, Function.identity()));

        Set<Long> docIds = chunkMap.values().stream().map(KnowledgeChunk::getDocId).collect(Collectors.toSet());
        Map<Long, KnowledgeDoc> docMap = docIds.isEmpty() ? Map.of()
                : docMapper.selectByIds(docIds).stream().collect(Collectors.toMap(KnowledgeDoc::getId, Function.identity()));

        List<RagHit> hits = new ArrayList<>();
        for (KnowledgeFtsMapper.FtsHit fh : ftsHits) {
            if (hits.size() >= topK) {
                break;
            }
            KnowledgeChunk chunk = chunkMap.get(fh.getChunkId());
            if (chunk == null) {
                continue;
            }
            KnowledgeDoc doc = docMap.get(chunk.getDocId());
            String mergedContent = enrichWithNeighborContext(chunk);
            hits.add(new RagHit(
                    chunk.getId(),
                    chunk.getDocId(),
                    doc != null ? doc.getTitle() : "未知文档",
                    doc != null ? doc.getRelativePath() : "",
                    chunk.getHeadingPath(),
                    mergedContent,
                    fh.getScore() != null ? fh.getScore() : 0.0
            ));
        }
        return new RagSearchResult(query, expandedKeywords, hits);
    }

    /**
     * Pulls the next chunk in the same document when the current chunk is short, preventing cut-off answers.
     */
    private String enrichWithNeighborContext(KnowledgeChunk chunk) {
        if (chunk.getCharCount() != null && chunk.getCharCount() >= 550) {
            return chunk.getContent();
        }
        KnowledgeChunk next = chunkMapper.selectOne(new LambdaQueryWrapper<KnowledgeChunk>()
                .eq(KnowledgeChunk::getDocId, chunk.getDocId())
                .eq(KnowledgeChunk::getChunkIndex, chunk.getChunkIndex() + 1)
                .last("LIMIT 1"));
        if (next == null) {
            return chunk.getContent();
        }
        String combined = chunk.getContent() + "\n" + next.getContent();
        return combined.length() > 1100 ? combined.substring(0, 1100) + "..." : combined;
    }

    private List<String> expandKeywordsWithLlm(String query) {
        try {
            LlmResponse response = llmClient.chat(List.of(
                    LlmMessage.system("""
                            你是技术文档全文检索的查询扩展器。根据用户的问题，提炼 4 到 6 个最核心的专业术语、英文缩写或同义检索词，用于 BM25 关键词召回。
                            严格只输出合法 JSON，格式：{"keywords":["词1","词2","词3"]}
                            """),
                    LlmMessage.user(query)
            ), 0.1, true);
            String raw = response.content().trim();
            if (raw.startsWith("```")) {
                raw = raw.replaceAll("^```(?:json)?\\s*", "").replaceAll("\\s*```$", "").trim();
            }
            JsonNode root = objectMapper.readTree(raw);
            JsonNode arr = root.path("keywords");
            List<String> keywords = new ArrayList<>();
            if (arr.isArray()) {
                for (JsonNode n : arr) {
                    String kw = n.asText("").trim();
                    if (!kw.isEmpty()) {
                        keywords.add(kw);
                    }
                }
            }
            return keywords;
        } catch (Exception e) {
            log.warn("LLM keyword expansion failed, falling back to raw query: {}", e.getMessage());
            return List.of();
        }
    }

    private String stripExtension(String fileName) {
        int dot = fileName.lastIndexOf('.');
        return dot > 0 ? fileName.substring(0, dot) : fileName;
    }
}
