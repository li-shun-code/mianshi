package com.mianshi.web;

import com.mianshi.auth.SessionKeys;
import com.mianshi.service.LlmConfigService;
import jakarta.servlet.http.HttpSession;
import lombok.RequiredArgsConstructor;
import org.springframework.stereotype.Controller;
import org.springframework.ui.Model;
import org.springframework.web.bind.annotation.*;

import java.util.List;
import java.util.Map;

@Controller
@RequiredArgsConstructor
public class LlmConfigController {

    private final LlmConfigService llmConfigService;

    @GetMapping("/settings/llm")
    public String llmSettingsPage(HttpSession session, Model model) {
        model.addAttribute("activeNav", "llm");
        model.addAttribute("nickname", session.getAttribute(SessionKeys.NICKNAME));
        model.addAttribute("username", session.getAttribute(SessionKeys.USERNAME));
        return "settings-llm";
    }

    @GetMapping("/api/llm-configs")
    @ResponseBody
    public Map<String, Object> listConfigs() {
        List<LlmConfigService.LlmConfigView> items = llmConfigService.listAllViews();
        LlmConfigService.RuntimeLlmConfig active = llmConfigService.resolveRuntimeConfig();
        return Map.of(
                "success", true,
                "items", items,
                "activeSummary", Map.of(
                        "providerName", active.providerName(),
                        "model", active.model(),
                        "baseUrl", active.baseUrl(),
                        "source", active.source()
                )
        );
    }

    @PostMapping("/api/llm-configs")
    @ResponseBody
    public Map<String, Object> saveConfig(@RequestBody SaveLlmConfigRequest req) {
        try {
            LlmConfigService.LlmConfigView saved = llmConfigService.save(
                    req.id,
                    req.providerName,
                    req.baseUrl,
                    req.apiKey,
                    req.modelName,
                    req.timeoutSeconds,
                    Boolean.TRUE.equals(req.active)
            );
            return Map.of("success", true, "item", saved);
        } catch (Exception e) {
            return Map.of("success", false, "message", e.getMessage());
        }
    }

    @PostMapping("/api/llm-configs/{id}/activate")
    @ResponseBody
    public Map<String, Object> activateConfig(@PathVariable Long id) {
        try {
            llmConfigService.activate(id);
            return Map.of("success", true);
        } catch (Exception e) {
            return Map.of("success", false, "message", e.getMessage());
        }
    }

    @DeleteMapping("/api/llm-configs/{id}")
    @ResponseBody
    public Map<String, Object> deleteConfig(@PathVariable Long id) {
        llmConfigService.delete(id);
        return Map.of("success", true);
    }

    @PostMapping("/api/llm-configs/test")
    @ResponseBody
    public Map<String, Object> testConnection(@RequestBody TestLlmConfigRequest req) {
        return llmConfigService.testConnection(
                req.id, req.baseUrl, req.apiKey, req.modelName, req.timeoutSeconds);
    }

    public static class SaveLlmConfigRequest {
        public Long id;
        public String providerName;
        public String baseUrl;
        public String apiKey;
        public String modelName;
        public Integer timeoutSeconds;
        public Boolean active;
    }

    public static class TestLlmConfigRequest {
        public Long id;
        public String baseUrl;
        public String apiKey;
        public String modelName;
        public Integer timeoutSeconds;
    }
}
