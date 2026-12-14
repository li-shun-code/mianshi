package com.mianshi.mapper;

import lombok.Data;
import org.apache.ibatis.annotations.*;

import java.util.List;

@Mapper
public interface KnowledgeFtsMapper {

    @Insert("""
            INSERT INTO knowledge_chunk_fts(chunk_id, doc_id, heading_path_tokens, tokenized_content)
            VALUES(#{chunkId}, #{docId}, #{headingPathTokens}, #{tokenizedContent})
            """)
    void insertFts(
            @Param("chunkId") Long chunkId,
            @Param("docId") Long docId,
            @Param("headingPathTokens") String headingPathTokens,
            @Param("tokenizedContent") String tokenizedContent
    );

    @Delete("DELETE FROM knowledge_chunk_fts WHERE doc_id = #{docId}")
    void deleteByDocId(@Param("docId") Long docId);

    @Select("""
            <script>
            SELECT chunk_id AS chunkId,
                   doc_id AS docId,
                   bm25(knowledge_chunk_fts, 2.0, 1.0) AS score
            FROM knowledge_chunk_fts
            WHERE knowledge_chunk_fts MATCH #{matchQuery}
            <if test="docIds != null and docIds.size() > 0">
              AND doc_id IN
              <foreach collection="docIds" item="id" open="(" separator="," close=")">
                #{id}
              </foreach>
            </if>
            ORDER BY score ASC
            LIMIT #{limit}
            </script>
            """)
    List<FtsHit> search(
            @Param("matchQuery") String matchQuery,
            @Param("docIds") List<Long> docIds,
            @Param("limit") int limit
    );

    @Data
    class FtsHit {
        private Long chunkId;
        private Long docId;
        private Double score;
    }
}
