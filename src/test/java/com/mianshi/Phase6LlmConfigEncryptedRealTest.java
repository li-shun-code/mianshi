package com.mianshi;

import com.mianshi.entity.LlmConfig;
import com.mianshi.llm.LlmMessage;
import com.mianshi.llm.LlmResponse;
import com.mianshi.llm.OpenAiCompatibleClient;
import com.mianshi.mapper.LlmConfigMapper;
import com.mianshi.security.CryptoService;
import com.mianshi.service.LlmConfigService;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.test.context.SpringBootTest;
import org.springframework.test.context.ActiveProfiles;

import java.util.List;
import java.util.Map;

import static org.junit.jupiter.api.Assertions.*;

@SpringBootTest
@ActiveProfiles("local")
class Phase6LlmConfigEncryptedRealTest {

    @Autowired
    private CryptoService cryptoService;

    @Autowired
    private LlmConfigService llmConfigService;

    @Autowired
    private LlmConfigMapper llmConfigMapper;

    @Autowired
    private OpenAiCompatibleClient llmClient;

    @Test
    void testAesGcmEncryptionAndDbCrudAndRealConnectivity() {
        // 1. 验证 AES-256-GCM 加解密、随机 IV 与篡改检测
        String sampleSecret = "sk-test-phase6-secret-value-9876543210";
        String enc1 = cryptoService.encrypt(sampleSecret);
        String enc2 = cryptoService.encrypt(sampleSecret);
        assertTrue(enc1.startsWith("v1:"), "密文必须带版本前缀 v1:");
        assertNotEquals(enc1, enc2, "相同明文每次加密必须使用独立随机 IV");
        assertFalse(enc1.contains(sampleSecret), "密文中不得包含明文");
        assertEquals(sampleSecret, cryptoService.decrypt(enc1));
        assertEquals(sampleSecret, cryptoService.decrypt(enc2));

        String tampered = enc1.substring(0, enc1.length() - 2) + (enc1.endsWith("AA") ? "BB" : "AA");
        assertThrows(IllegalStateException.class, () -> cryptoService.decrypt(tampered), "篡改密文必须校验失败");

        // 2. 验证启动自动导入的真实配置已在库中加密存储
        LlmConfigService.RuntimeLlmConfig originalActive = llmConfigService.resolveRuntimeConfig();
        assertEquals("DATABASE", originalActive.source(), "应从数据库读取已启用的大模型配置");
        assertNotNull(originalActive.id());
        assertNotNull(originalActive.apiKey());
        assertFalse(originalActive.apiKey().isBlank());

        LlmConfig rawDbRow = llmConfigMapper.selectById(originalActive.id());
        assertNotNull(rawDbRow);
        assertTrue(rawDbRow.getApiKeyEncrypted().startsWith("v1:"));
        assertFalse(rawDbRow.getApiKeyEncrypted().contains(originalActive.apiKey()), "数据库字段绝不能明文落盘");
        assertTrue(rawDbRow.getApiKeyMasked().contains("••••"), "脱敏展示必须隐藏中间字符");

        // 3. 验证新增配置、留空 Key 更新保留原密文、切换启用及删除恢复
        LlmConfigService.LlmConfigView created = llmConfigService.save(
                null,
                "测试备用模型",
                "https://example.invalid/v1",
                sampleSecret,
                "test-model-alpha",
                60,
                false
        );
        try {
            assertNotNull(created.getId());
            assertFalse(created.isActive());
            assertTrue(created.getApiKeyMasked().startsWith("sk-tes"));
            assertTrue(created.getApiKeyMasked().endsWith("3210"));

            // 留空 API Key 更新其他字段，原密文必须完整保留
            LlmConfigService.LlmConfigView updated = llmConfigService.save(
                    created.getId(),
                    "测试备用模型-已改名",
                    "https://example.invalid/v1/",
                    "",
                    "test-model-beta",
                    90,
                    false
            );
            assertEquals("测试备用模型-已改名", updated.getProviderName());
            assertEquals("https://example.invalid/v1", updated.getBaseUrl());
            LlmConfig afterUpdate = llmConfigMapper.selectById(created.getId());
            assertEquals(sampleSecret, cryptoService.decrypt(afterUpdate.getApiKeyEncrypted()));

            // 切换启用测试配置 -> 再切回原真实配置
            llmConfigService.activate(created.getId());
            assertEquals(created.getId(), llmConfigService.resolveRuntimeConfig().id());
            llmConfigService.activate(originalActive.id());
            assertEquals(originalActive.id(), llmConfigService.resolveRuntimeConfig().id());
        } finally {
            llmConfigService.delete(created.getId());
        }

        // 4. 验证已保存真实配置的连通性测试（使用数据库解密的真实 Key）
        Map<String, Object> connResult = llmConfigService.testConnection(
                originalActive.id(), null, null, null, 30);
        assertEquals(Boolean.TRUE, connResult.get("success"), "真实大模型连通性测试应成功: " + connResult);
        assertTrue(((Number) connResult.get("elapsedMs")).longValue() > 0);

        // 5. 验证 OpenAiCompatibleClient 热加载数据库加密配置完成真实对话
        LlmResponse resp = llmClient.chat(
                List.of(LlmMessage.user("请只回复OK")),
                0.0,
                false
        );
        assertNotNull(resp);
        assertNotNull(resp.content());
        assertFalse(resp.content().isBlank(), "通过数据库动态配置调用真实大模型应返回有效内容");
    }
}
