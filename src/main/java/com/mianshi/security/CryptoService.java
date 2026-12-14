package com.mianshi.security;

import com.mianshi.config.AppProperties;
import lombok.extern.slf4j.Slf4j;
import org.springframework.beans.factory.annotation.Value;
import org.springframework.stereotype.Component;

import javax.crypto.Cipher;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;
import javax.crypto.spec.SecretKeySpec;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.attribute.PosixFilePermission;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.util.Base64;
import java.util.Set;

/**
 * 纯 JDK 21 AES-256-GCM 认证加密服务，用于数据库敏感字段（大模型 API Key）落盘加密。
 * 优先使用环境变量 APP_SECURITY_MASTER_KEY；若未配置，则在数据目录自动生成并持久化 256-bit 主密钥。
 */
@Slf4j
@Component
public class CryptoService {

    private static final String ALGORITHM = "AES/GCM/NoPadding";
    private static final String VERSION_PREFIX = "v1:";
    private static final int GCM_IV_LENGTH = 12;
    private static final int GCM_TAG_BITS = 128;

    private final SecretKey secretKey;
    private final SecureRandom secureRandom = new SecureRandom();

    public CryptoService(
            AppProperties appProperties,
            @Value("${app.security.master-key:}") String configuredMasterKey
    ) {
        this.secretKey = initMasterKey(appProperties, configuredMasterKey);
    }

    public String encrypt(String plaintext) {
        if (plaintext == null || plaintext.isEmpty()) {
            return "";
        }
        try {
            byte[] iv = new byte[GCM_IV_LENGTH];
            secureRandom.nextBytes(iv);
            Cipher cipher = Cipher.getInstance(ALGORITHM);
            cipher.init(Cipher.ENCRYPT_MODE, secretKey, new GCMParameterSpec(GCM_TAG_BITS, iv));
            byte[] ciphertext = cipher.doFinal(plaintext.getBytes(StandardCharsets.UTF_8));
            return VERSION_PREFIX
                    + Base64.getEncoder().encodeToString(iv)
                    + ":"
                    + Base64.getEncoder().encodeToString(ciphertext);
        } catch (Exception e) {
            throw new IllegalStateException("敏感数据加密失败: " + e.getMessage(), e);
        }
    }

    public String decrypt(String encrypted) {
        if (encrypted == null || encrypted.isEmpty()) {
            return "";
        }
        if (!encrypted.startsWith(VERSION_PREFIX)) {
            throw new IllegalArgumentException("不支持的密文格式");
        }
        try {
            String[] parts = encrypted.substring(VERSION_PREFIX.length()).split(":", 2);
            if (parts.length != 2) {
                throw new IllegalArgumentException("密文结构损坏");
            }
            byte[] iv = Base64.getDecoder().decode(parts[0]);
            byte[] ciphertext = Base64.getDecoder().decode(parts[1]);
            Cipher cipher = Cipher.getInstance(ALGORITHM);
            cipher.init(Cipher.DECRYPT_MODE, secretKey, new GCMParameterSpec(GCM_TAG_BITS, iv));
            byte[] plain = cipher.doFinal(ciphertext);
            return new String(plain, StandardCharsets.UTF_8);
        } catch (Exception e) {
            throw new IllegalStateException("敏感数据解密失败，请确认主密钥未被替换", e);
        }
    }

    public String maskSecret(String secret) {
        if (secret == null || secret.isBlank()) {
            return "未配置";
        }
        String trimmed = secret.trim();
        if (trimmed.length() <= 8) {
            return "****" + trimmed.substring(Math.max(0, trimmed.length() - 2));
        }
        return trimmed.substring(0, 6) + "••••••••" + trimmed.substring(trimmed.length() - 4);
    }

    private SecretKey initMasterKey(AppProperties appProperties, String configuredMasterKey) {
        try {
            if (configuredMasterKey != null && !configuredMasterKey.isBlank()) {
                byte[] keyBytes = MessageDigest.getInstance("SHA-256")
                        .digest(configuredMasterKey.trim().getBytes(StandardCharsets.UTF_8));
                log.info("Loaded AES-256-GCM master key from configuration/environment.");
                return new SecretKeySpec(keyBytes, "AES");
            }

            Path dataDir = Path.of(appProperties.getStorage().getDataDir()).toAbsolutePath().normalize();
            Files.createDirectories(dataDir);
            Path keyFile = dataDir.resolve(".master.key");

            byte[] keyBytes;
            if (Files.exists(keyFile)) {
                String b64 = Files.readString(keyFile, StandardCharsets.UTF_8).trim();
                keyBytes = Base64.getDecoder().decode(b64);
                if (keyBytes.length != 32) {
                    throw new IllegalStateException(".master.key 长度无效");
                }
            } else {
                keyBytes = new byte[32];
                secureRandom.nextBytes(keyBytes);
                Files.writeString(keyFile, Base64.getEncoder().encodeToString(keyBytes), StandardCharsets.UTF_8);
                try {
                    Files.setPosixFilePermissions(keyFile, Set.of(
                            PosixFilePermission.OWNER_READ,
                            PosixFilePermission.OWNER_WRITE
                    ));
                } catch (UnsupportedOperationException ignored) {
                    // Non-POSIX filesystem
                }
                log.info("Generated new AES-256-GCM master key at {}", keyFile);
            }
            return new SecretKeySpec(keyBytes, "AES");
        } catch (Exception e) {
            throw new IllegalStateException("初始化加密主密钥失败: " + e.getMessage(), e);
        }
    }
}
