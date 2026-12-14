package com.mianshi.entity;

import com.baomidou.mybatisplus.annotation.FieldFill;
import com.baomidou.mybatisplus.annotation.IdType;
import com.baomidou.mybatisplus.annotation.TableField;
import com.baomidou.mybatisplus.annotation.TableId;
import com.baomidou.mybatisplus.annotation.TableName;
import com.baomidou.mybatisplus.extension.handlers.JacksonTypeHandler;
import lombok.AllArgsConstructor;
import lombok.Builder;
import lombok.Data;
import lombok.NoArgsConstructor;

import java.util.List;

@Data
@Builder
@NoArgsConstructor
@AllArgsConstructor
@TableName(value = "interview_message", autoResultMap = true)
public class InterviewMessage {

    @TableId(type = IdType.AUTO)
    private Long id;

    private Long sessionId;
    private String stage;
    private String role;
    private String content;
    private String agentAction;
    private String thoughtJson;

    @TableField(value = "cited_chunk_ids_json", typeHandler = JacksonTypeHandler.class)
    private List<Long> citedChunkIds;

    private String ttsAudioPath;
    private Integer promptTokens;
    private Integer completionTokens;

    @TableField(fill = FieldFill.INSERT)
    private String createdAt;
}
