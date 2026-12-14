package com.mianshi.entity;

import com.baomidou.mybatisplus.annotation.FieldFill;
import com.baomidou.mybatisplus.annotation.IdType;
import com.baomidou.mybatisplus.annotation.TableField;
import com.baomidou.mybatisplus.annotation.TableId;
import com.baomidou.mybatisplus.annotation.TableName;
import lombok.AllArgsConstructor;
import lombok.Builder;
import lombok.Data;
import lombok.NoArgsConstructor;

@Data
@Builder
@NoArgsConstructor
@AllArgsConstructor
@TableName("interview_session")
public class InterviewSession {

    @TableId(type = IdType.AUTO)
    private Long id;

    private Long userId;
    private Long interviewerId;
    private String candidateName;
    private Long resumeId;
    private Long resumeVersionId;
    private String resumeText;
    private String currentStage;
    private Integer roundCount;
    private Integer followUpCount;
    private String stageSummary;
    private String status;

    @TableField(fill = FieldFill.INSERT)
    private String createdAt;

    private String finishedAt;
}
