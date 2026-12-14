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
@TableName(value = "upload_task", autoResultMap = true)
public class UploadTask {

    @TableId(type = IdType.AUTO)
    private Long id;

    private String fileHash;
    private String fileName;
    private Long fileSize;
    private Integer chunkSize;
    private Integer totalChunks;

    @TableField(value = "uploaded_chunks_json", typeHandler = JacksonTypeHandler.class)
    private List<Integer> uploadedChunks;

    private Long targetFolderId;
    private String status;
    private String errorMsg;

    @TableField(fill = FieldFill.INSERT)
    private String createdAt;

    @TableField(fill = FieldFill.INSERT_UPDATE)
    private String updatedAt;
}
