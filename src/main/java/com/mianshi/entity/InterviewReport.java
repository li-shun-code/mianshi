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
import java.util.Map;

@Data
@Builder
@NoArgsConstructor
@AllArgsConstructor
@TableName(value = "interview_report", autoResultMap = true)
public class InterviewReport {

    @TableId(type = IdType.AUTO)
    private Long id;

    private Long sessionId;
    private Integer overallScore;
    private String recommendation;

    @TableField(value = "dimension_scores_json", typeHandler = JacksonTypeHandler.class)
    private List<Map<String, Object>> dimensionScores;

    private String reportMarkdown;

    @TableField(fill = FieldFill.INSERT)
    private String createdAt;
}
