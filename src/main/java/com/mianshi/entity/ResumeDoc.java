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
@TableName("resume_doc")
public class ResumeDoc {

    @TableId(type = IdType.AUTO)
    private Long id;

    private Long userId;
    private String title;
    private String targetRole;
    private String targetJd;
    private String templateCode;
    private String themeColor;
    private Integer currentVersionNo;
    private Long currentVersionId;

    @TableField(fill = FieldFill.INSERT)
    private String createdAt;

    @TableField(fill = FieldFill.INSERT_UPDATE)
    private String updatedAt;
}
