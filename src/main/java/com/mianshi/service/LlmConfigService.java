package com.mianshi.service;

import com.baomidou.mybatisplus.core.conditions.query.LambdaQueryWrapper;
import com.baomidou.mybatisplus.core.conditions.update.LambdaUpdateWrapper;
import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import com.mianshi.config.LlmProperties;
import com.mianshi.entity.LlmConfig;
import com.mianshi.mapper.LlmConfigMapper;
import com.mianshi.security.CryptoService;
import lombok.AllArgsConstructor;
import lombok.Builder;
import lombok.Data;
import lombok.NoArgsConstructor;
import lombok.RequiredArgsConstructor;
import lombok.extern.slf4j.Slf4j;
import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;

import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.nio.charset.StandardCharsets;
import java.time.Duration;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

@Slf4j
@Service
@RequiredArgsConstructor
public class LlmConfigService {

    private final LlmConfigMapper llmConfigMapper;
    private final CryptoService cryptoService;
    private final LlmProperties fallbackProperties;
    private final ObjectMapper objectMapper;

    private final HttpClient testHttpClient = HttpClient.newBuilder()
            .connectTimeout(Duration.ofSeconds(15))
            .followRedirects(HttpClient.Redirect.NORMAL)
            .build();

    public List<LlmConfigView> listAllViews() {
        return llmConfigMapper.selectList(
                        new LambdaQueryWrapper<LlmConfig>()
                                .orderByDesc(LlmConfig::getIsActive)
                                .orderByDesc(LlmConfig::getId)
                ).stream()
                .map(this::toSafeView)
                .toList();
    }

    public RuntimeLlmConfig resolveRuntimeConfig() {
        LlmConfig active = llmConfigMapper.selectOne(
                new LambdaQueryWrapper<LlmConfig>()
                        .eq(LlmConfig::getIsActive, 1)
                        .last("LIMIT 1")
        );
        if (active != null) {
            return new RuntimeLlmConfig(
                    active.getId(),
                    active.getProviderName(),
                    active.getBaseUrl(),
                    cryptoService.decrypt(active.getApiKeyEncrypted()),
                    active.getModelName(),
                    active.getTimeoutSeconds() != null ? active.getTimeoutSeconds() : 120,
                    "DATABASE"
            );
        }
        return new RuntimeLlmConfig(
                null,
                "配置文件默认模型",
                fallbackProperties.getBaseUrl(),
                fallbackProperties.getApiKey(),
                fallbackProperties.getModel(),
                fallbackProperties.getTimeoutSeconds(),
                "ENV_FALLBACK"
        );
    }

    /**
     * 若数据库尚无任何模型配置且环境变量/本地配置提供了 API Key，自动加密导入为默认启用配置
     */
    @Transactional
    public void seedFromPropertiesIfEmpty() {
        Long count = llmConfigMapper.selectCount(new LambdaQueryWrapper<>());
        if (count != null && count > 0) {
            return;
        }
        String key = fallbackProperties.getApiKey();
        if (key == null || key.isBlank() || "your-api-key-here".equals(key.trim())) {
            return;
        }
        save(null, "默认文本大模型", fallbackProperties.getBaseUrl(), key,
                fallbackProperties.getModel(), fallbackProperties.getTimeoutSeconds(), true);
        log.info("Encrypted and seeded initial LLM config from properties (model={}).", fallbackProperties.getModel());
    }

    @Transactional
    public LlmConfigView save(Long id, String providerName, String baseUrl, String rawApiKey,
                              String modelName, Integer timeoutSeconds, boolean activate) {
        if (baseUrl == null || baseUrl.isBlank()) {
            throw new IllegalArgumentException("API Base URL 不能为空");
        }
        if (modelName == null || modelName.isBlank()) {
            throw new IllegalArgumentException("模型名称不能为空");
        }
        String cleanUrl = baseUrl.trim().replaceAll("/+$", "");
        String cleanName = (providerName == null || providerName.isBlank()) ? modelName.trim() : providerName.trim();
        int safeTimeout = (timeoutSeconds == null || timeoutSeconds < 10) ? 120 : Math.min(timeoutSeconds, 600);

        if (activate) {
            deactivateAll();
        }

        LlmConfig entity;
        if (id == null) {
            if (rawApiKey == null || rawApiKey.isBlank()) {
                throw new IllegalArgumentException("新建模型配置必须填写 API Key");
            }
            String cleanKey = rawApiKey.trim();
            Long existingCount = llmConfigMapper.selectCount(new LambdaQueryWrapper<>());
            boolean shouldActivate = activate || existingCount == null || existingCount == 0;
            entity = LlmConfig.builder()
                    .providerName(cleanName)
                    .baseUrl(cleanUrl)
                    .apiKeyEncrypted(cryptoService.encrypt(cleanKey))
                    .apiKeyMasked(cryptoService.maskSecret(cleanKey))
                    .modelName(modelName.trim())
                    .timeoutSeconds(safeTimeout)
                    .isActive(shouldActivate ? 1 : 0)
                    .build();
            llmConfigMapper.insert(entity);
        } else {
            entity = llmConfigMapper.selectById(id);
            if (entity == null) {
                throw new IllegalArgumentException("模型配置不存在: " + id);
            }
            entity.setProviderName(cleanName);
            entity.setBaseUrl(cleanUrl);
            entity.setModelName(modelName.trim());
            entity.setTimeoutSeconds(safeTimeout);
            if (rawApiKey != null && !rawApiKey.isBlank()) {
                String cleanKey = rawApiKey.trim();
                entity.setApiKeyEncrypted(cryptoService.encrypt(cleanKey));
                entity.setApiKeyMasked(cryptoService.maskSecret(cleanKey));
            }
            if (activate) {
                entity.setIsActive(1);
            }
            llmConfigMapper.updateById(entity);
        }
        return toSafeView(entity);
    }

    @Transactional
    public void activate(Long id) {
        LlmConfig target = llmConfigMapper.selectById(id);
        if (target == null) {
            throw new IllegalArgumentException("模型配置不存在");
        }
        deactivateAll();
        target.setIsActive(1);
        llmConfigMapper.updateById(target);
    }

    @Transactional
    public void delete(Long id) {
        LlmConfig target = llmConfigMapper.selectById(id);
        if (target == null) return;
        boolean wasActive = Integer.valueOf(1).equals(target.getIsActive());
        llmConfigMapper.deleteById(id);
        if (wasActive) {
            LlmConfig next = llmConfigMapper.selectOne(
                    new LambdaQueryWrapper<LlmConfig>().orderByDesc(LlmConfig::getId).last("LIMIT 1"));
            if (next != null) {
                next.setIsActive(1);
                llmConfigMapper.updateById(next);
            }
        }
    }

    /**
     * 真实测试模型连通性（支持直接测试未保存表单，或测试已保存记录）
     */
    public Map<String, Object> testConnection(Long id, String baseUrl, String rawApiKey, String modelName, Integer timeoutSeconds) {
        String effectiveUrl = baseUrl;
        String effectiveKey = rawApiKey;
        String effectiveModel = modelName;
        int effectiveTimeout = (timeoutSeconds == null || timeoutSeconds < 5) ? 30 : Math.min(timeoutSeconds, 60);

        if (id != null) {
            LlmConfig saved = llmConfigMapper.selectById(id);
            if (saved != null) {
                if (effectiveUrl == null || effectiveUrl.isBlank()) effectiveUrl = saved.getBaseUrl();
                if (effectiveModel == null || effectiveModel.isBlank()) effectiveModel = saved.getModelName();
                if (effectiveKey == null || effectiveKey.isBlank()) {
                    effectiveKey = cryptoService.decrypt(saved.getApiKeyEncrypted());
                }
            }
        }
        if (effectiveUrl == null || effectiveUrl.isBlank() || effectiveModel == null || effectiveModel.isBlank()) {
            return Map.of("success", false, "message", "请填写完整的 Base URL 和模型名称");
        }

        long start = System.currentTimeMillis();
        try {
            String cleanUrl = effectiveUrl.trim().replaceAll("/+$", "");
            Map<String, Object> payloadMap = new LinkedHashMap<>();
            payloadMap.put("model", effectiveModel.trim());
            payloadMap.put("messages", List.of(Map.of("role", "user", "content", "请只回复OK")));
            payloadMap.put("temperature", 0.0);
            payloadMap.put("max_tokens", 16);
            String payload = objectMapper.writeValueAsString(payloadMap);

            HttpRequest.Builder reqBuilder = HttpRequest.newBuilder()
                    .uri(URI.create(cleanUrl + "/chat/completions"))
                    .timeout(Duration.ofSeconds(effectiveTimeout))
                    .header("Content-Type", "application/json; charset=UTF-8")
                    .POST(HttpRequest.BodyPublishers.ofString(payload, StandardCharsets.UTF_8));
            if (effectiveKey != null && !effectiveKey.isBlank()) {
                reqBuilder.header("Authorization", "Bearer " + effectiveKey.trim());
            }

            HttpResponse<String> resp = testHttpClient.send(reqBuilder.build(), HttpResponse.BodyHandlers.ofString(StandardCharsets.UTF_8));
            long elapsed = System.currentTimeMillis() - start;
            if (resp.statusCode() < 200 || resp.statusCode() >= 300) {
                String snippet = resp.body() != null && resp.body().length() > 240 ? resp.body().substring(0, 240) : resp.body();
                return Map.of("success", false, "elapsedMs", elapsed,
                        "message", "HTTP " + resp.statusCode() + ": " + snippet);
            }
            JsonNode root = objectMapper.readTree(resp.body());
            String reply = root.path("choices").path(0).path("message").path("content").asText("").trim();
            String echoedModel = root.path("model").asText(effectiveModel);
            return Map.of(
                    "success", true,
                    "elapsedMs", elapsed,
                    "model", echoedModel,
                    "reply", reply,
                    "message", "连接成功！响应耗时 " + elapsed + " ms"
            );
        } catch (Exception e) {
            long elapsed = System.currentTimeMillis() - start;
            return Map.of("success", false, "elapsedMs", elapsed, "message", "连接失败：" + e.getMessage());
        }
    }

    private void deactivateAll() {
        llmConfigMapper.update(null, new LambdaUpdateWrapper<LlmConfig>().set(LlmConfig::getIsActive, 0));
    }

    private LlmConfigView toSafeView(LlmConfig c) {
        return LlmConfigView.builder()
                .id(c.getId())
                .providerName(c.getProviderName())
                .baseUrl(c.getBaseUrl())
                .apiKeyMasked(c.getApiKeyMasked())
                .modelName(c.getModelName())
                .timeoutSeconds(c.getTimeoutSeconds())
                .active(Integer.valueOf(1).equals(c.getIsActive()))
                .updatedAt(c.getUpdatedAt())
                .build();
    }

    public record RuntimeLlmConfig(
            Long id,
            String providerName,
            String baseUrl,
            String apiKey,
            String model,
            int timeoutSeconds,
            String source
    ) {}

    @Data
    @Builder
    @NoArgsConstructor
    @AllArgsConstructor
    public static class LlmConfigView {
        private Long id;
        private String providerName;
        private String baseUrl;
        private String apiKeyMasked;
        private String modelName;
        private Integer timeoutSeconds;
        private boolean active;
        private String updatedAt;
    }
}
