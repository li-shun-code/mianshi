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
@TableName(value = "knowledge_doc", autoResultMap = true)
public class KnowledgeDoc {

    @TableId(type = IdType.AUTO)
    private Long id;

    private Long folderId;
    private String title;
    private String fileName;
    private String relativePath;
    private String fileType;
    private Long fileSize;
    private String fileHash;
    private String storagePath;

    @TableField(value = "toc_json", typeHandler = JacksonTypeHandler.class)
    private List<String> toc;

    private Integer chunkCount;
    private String status;
    private String errorMsg;

    @TableField(fill = FieldFill.INSERT)
    private String createdAt;

    @TableField(fill = FieldFill.INSERT_UPDATE)
    private String updatedAt;
}
