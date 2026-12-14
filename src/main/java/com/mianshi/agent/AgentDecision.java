package com.mianshi.agent;

import lombok.AllArgsConstructor;
import lombok.Builder;
import lombok.Data;
import lombok.NoArgsConstructor;

import java.util.List;

@Data
@Builder
@NoArgsConstructor
@AllArgsConstructor
public class AgentDecision {

    /** FOLLOW_UP | HINT | NEXT_QUESTION | ADVANCE_STAGE | FINISH */
    private String action;

    private List<String> searchKeywords;

    private EvaluationDraft evaluation;

    private String nextInstruction;

    @Data
    @Builder
    @NoArgsConstructor
    @AllArgsConstructor
    public static class EvaluationDraft {
        private String dimension;
        private String questionSummary;
        private Integer score; // 1-5
        private String strengths;
        private String weaknesses;
    }
}
