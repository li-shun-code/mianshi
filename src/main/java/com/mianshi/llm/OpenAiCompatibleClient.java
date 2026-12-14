package com.mianshi.llm;

import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import com.mianshi.service.LlmConfigService;
import lombok.extern.slf4j.Slf4j;
import org.springframework.stereotype.Component;

import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.nio.charset.StandardCharsets;
import java.time.Duration;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.function.Consumer;
import java.util.stream.Stream;

@Slf4j
@Component
public class OpenAiCompatibleClient implements LlmClient {

    private final LlmConfigService llmConfigService;
    private final ObjectMapper objectMapper;
    private final HttpClient httpClient;

    public OpenAiCompatibleClient(LlmConfigService llmConfigService, ObjectMapper objectMapper) {
        this.llmConfigService = llmConfigService;
        this.objectMapper = objectMapper;
        this.httpClient = HttpClient.newBuilder()
                .connectTimeout(Duration.ofSeconds(20))
                .followRedirects(HttpClient.Redirect.NORMAL)
                .build();
    }

    @Override
    public LlmResponse chat(List<LlmMessage> messages, double temperature, boolean jsonMode) {
        LlmConfigService.RuntimeLlmConfig cfg = llmConfigService.resolveRuntimeConfig();
        try {
            Map<String, Object> body = buildRequestBody(cfg, messages, temperature, false, jsonMode);
            String payload = objectMapper.writeValueAsString(body);
            HttpRequest request = buildHttpRequest(cfg, payload);

            HttpResponse<String> response = httpClient.send(request, HttpResponse.BodyHandlers.ofString(StandardCharsets.UTF_8));
            if (response.statusCode() < 200 || response.statusCode() >= 300) {
                throw new IllegalStateException("LLM API error HTTP " + response.statusCode() + ": " + response.body());
            }

            JsonNode root = objectMapper.readTree(response.body());
            String content = root.path("choices").path(0).path("message").path("content").asText("");
            JsonNode usage = root.path("usage");
            int promptTokens = usage.path("prompt_tokens").asInt(0);
            int completionTokens = usage.path("completion_tokens").asInt(0);
            int totalTokens = usage.path("total_tokens").asInt(promptTokens + completionTokens);
            String model = root.path("model").asText(cfg.model());
            return new LlmResponse(content, promptTokens, completionTokens, totalTokens, model);
        } catch (Exception e) {
            if (e instanceof InterruptedException) {
                Thread.currentThread().interrupt();
            }
            throw new IllegalStateException("Failed to call LLM chat API: " + e.getMessage(), e);
        }
    }

    @Override
    public LlmResponse streamChat(List<LlmMessage> messages, double temperature, Consumer<String> onDelta) {
        LlmConfigService.RuntimeLlmConfig cfg = llmConfigService.resolveRuntimeConfig();
        try {
            Map<String, Object> body = buildRequestBody(cfg, messages, temperature, true, false);
            String payload = objectMapper.writeValueAsString(body);
            HttpRequest request = buildHttpRequest(cfg, payload);

            HttpResponse<Stream<String>> response = httpClient.send(request, HttpResponse.BodyHandlers.ofLines());
            if (response.statusCode() < 200 || response.statusCode() >= 300) {
                String errBody = String.join("\n", response.body().toList());
                throw new IllegalStateException("LLM Stream API error HTTP " + response.statusCode() + ": " + errBody);
            }

            StringBuilder fullContent = new StringBuilder();
            int[] tokens = new int[3];
            String[] modelHolder = new String[]{cfg.model()};

            try (Stream<String> lines = response.body()) {
                lines.forEach(rawLine -> {
                    String line = rawLine.trim();
                    if (line.isEmpty() || !line.startsWith("data:")) {
                        return;
                    }
                    String data = line.substring(5).trim();
                    if ("[DONE]".equals(data)) {
                        return;
                    }
                    try {
                        JsonNode root = objectMapper.readTree(data);
                        if (root.hasNonNull("model")) {
                            modelHolder[0] = root.path("model").asText(modelHolder[0]);
                        }
                        JsonNode choices = root.path("choices");
                        if (choices.isArray() && !choices.isEmpty()) {
                            JsonNode deltaNode = choices.get(0).path("delta").path("content");
                            if (!deltaNode.isMissingNode() && !deltaNode.isNull()) {
                                String piece = deltaNode.asText();
                                if (!piece.isEmpty()) {
                                    fullContent.append(piece);
                                    if (onDelta != null) {
                                        onDelta.accept(piece);
                                    }
                                }
                            }
                        }
                        JsonNode usage = root.path("usage");
                        if (!usage.isMissingNode() && !usage.isNull()) {
                            tokens[0] = usage.path("prompt_tokens").asInt(tokens[0]);
                            tokens[1] = usage.path("completion_tokens").asInt(tokens[1]);
                            tokens[2] = usage.path("total_tokens").asInt(tokens[0] + tokens[1]);
                        }
                    } catch (Exception parseEx) {
                        log.debug("Skipping non-JSON SSE line: {}", data);
                    }
                });
            }

            return new LlmResponse(fullContent.toString(), tokens[0], tokens[1], tokens[2], modelHolder[0]);
        } catch (Exception e) {
            if (e instanceof InterruptedException) {
                Thread.currentThread().interrupt();
            }
            throw new IllegalStateException("Failed to call LLM stream API: " + e.getMessage(), e);
        }
    }

    private Map<String, Object> buildRequestBody(LlmConfigService.RuntimeLlmConfig cfg,
                                                 List<LlmMessage> messages, double temperature,
                                                 boolean stream, boolean jsonMode) {
        Map<String, Object> body = new LinkedHashMap<>();
        body.put("model", cfg.model());
        body.put("messages", messages.stream()
                .map(m -> Map.of("role", m.role(), "content", m.content()))
                .toList());
        body.put("temperature", temperature);
        body.put("stream", stream);
        if (jsonMode) {
            body.put("response_format", Map.of("type", "json_object"));
        }
        return body;
    }

    private HttpRequest buildHttpRequest(LlmConfigService.RuntimeLlmConfig cfg, String payload) {
        String baseUrl = cfg.baseUrl();
        if (baseUrl == null || baseUrl.isBlank()) {
            throw new IllegalStateException("尚未配置大模型 Base URL，请先在「模型配置」页面完成配置。");
        }
        if (baseUrl.endsWith("/")) {
            baseUrl = baseUrl.substring(0, baseUrl.length() - 1);
        }
        String endpoint = baseUrl + "/chat/completions";
        HttpRequest.Builder builder = HttpRequest.newBuilder()
                .uri(URI.create(endpoint))
                .timeout(Duration.ofSeconds(cfg.timeoutSeconds()))
                .header("Content-Type", "application/json; charset=UTF-8")
                .header("Accept", "text/event-stream, application/json")
                .POST(HttpRequest.BodyPublishers.ofString(payload, StandardCharsets.UTF_8));
        if (cfg.apiKey() != null && !cfg.apiKey().isBlank()) {
            builder.header("Authorization", "Bearer " + cfg.apiKey().trim());
        }
        return builder.build();
    }
}
