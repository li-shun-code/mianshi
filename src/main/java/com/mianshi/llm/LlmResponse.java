package com.mianshi.llm;

public record LlmResponse(
        String content,
        int promptTokens,
        int completionTokens,
        int totalTokens,
        String model
) {}
