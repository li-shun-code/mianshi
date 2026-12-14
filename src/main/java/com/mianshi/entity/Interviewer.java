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
@TableName(value = "interviewer", autoResultMap = true)
public class Interviewer {

    @TableId(type = IdType.AUTO)
    private Long id;

    private String name;
    private String roleTitle;
    private String difficulty;
    private String avatarEmoji;
    private String systemPrompt;

    @TableField(value = "dimensions_json", typeHandler = JacksonTypeHandler.class)
    private List<String> dimensions;

    private Integer maxRounds;
    private String ttsVoice;
    private String ttsRate;

    @TableField(fill = FieldFill.INSERT)
    private String createdAt;

    @TableField(fill = FieldFill.INSERT_UPDATE)
    private String updatedAt;
}
