package com.mianshi.agent;

import lombok.Getter;
import lombok.RequiredArgsConstructor;

@Getter
@RequiredArgsConstructor
public enum InterviewStage {
    OPENING("开场破冰", "欢迎候选人并引导简短自我介绍，了解技术背景", 1),
    PROJECT_DEEP_DIVE("项目深挖", "结合候选人简历或自我介绍中的核心项目，深挖架构设计、难点与个人贡献", 3),
    TECH_FOUNDATION("基础原理", "围绕岗位考察维度与绑定知识库，考察底层原理与机制理解", 3),
    SCENARIO_DESIGN("场景设计", "提出贴合岗位的生产故障排查或高并发系统设计场景，考察权衡能力", 2),
    CANDIDATE_QA("候选人反问", "邀请候选人反问 1 个问题，简明作答并礼貌结束面试", 1),
    FINISHED("面试结束", "面试已完成，汇总暗中评估生成复盘报告", 0);

    private final String label;
    private final String goal;
    private final int suggestedRounds;

    public InterviewStage next() {
        return switch (this) {
            case OPENING -> PROJECT_DEEP_DIVE;
            case PROJECT_DEEP_DIVE -> TECH_FOUNDATION;
            case TECH_FOUNDATION -> SCENARIO_DESIGN;
            case SCENARIO_DESIGN -> CANDIDATE_QA;
            case CANDIDATE_QA, FINISHED -> FINISHED;
        };
    }

    public static InterviewStage of(String name) {
        if (name == null || name.isBlank()) return OPENING;
        try {
            return InterviewStage.valueOf(name);
        } catch (IllegalArgumentException e) {
            return OPENING;
        }
    }
}
