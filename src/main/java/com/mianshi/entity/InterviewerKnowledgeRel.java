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
@TableName("interviewer_knowledge_rel")
public class InterviewerKnowledgeRel {

    @TableId(type = IdType.AUTO)
    private Long id;

    private Long interviewerId;

    /** FOLDER or DOC */
    private String targetType;

    private Long targetId;

    @TableField(fill = FieldFill.INSERT)
    private String createdAt;
}
