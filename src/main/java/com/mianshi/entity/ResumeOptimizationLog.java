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
@TableName("resume_optimization_log")
public class ResumeOptimizationLog {

    @TableId(type = IdType.AUTO)
    private Long id;

    private Long resumeId;
    private Long versionId;
    private Integer diagnosisScore;
    private String diagnosisJson;
    private String diffSuggestionsJson;

    @TableField(fill = FieldFill.INSERT)
    private String createdAt;
}
