package com.mianshi.llm;

import java.util.List;
import java.util.function.Consumer;

public interface LlmClient {

    LlmResponse chat(List<LlmMessage> messages, double temperature, boolean jsonMode);

    default LlmResponse chat(List<LlmMessage> messages) {
        return chat(messages, 0.7, false);
    }

    /**
     * Streams completion deltas synchronously on the calling (virtual) thread and returns the full response.
     */
    LlmResponse streamChat(List<LlmMessage> messages, double temperature, Consumer<String> onDelta);
}
