use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use rand::RngCore;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;

const VERSION_PREFIX: &str = "v1:";

#[derive(Clone)]
pub struct CryptoService {
    key_bytes: [u8; 32],
}

impl CryptoService {
    pub fn init(data_dir: &Path) -> Result<Self, String> {
        if let Ok(env_key) = std::env::var("APP_SECURITY_MASTER_KEY") {
            let trimmed = env_key.trim();
            if !trimmed.is_empty() {
                let hash = Sha256::digest(trimmed.as_bytes());
                let mut key_bytes = [0u8; 32];
                key_bytes.copy_from_slice(&hash);
                return Ok(Self { key_bytes });
            }
        }

        fs::create_dir_all(data_dir).map_err(|e| format!("创建数据目录失败: {e}"))?;
        let key_path = data_dir.join(".master.key");
        let key_bytes = if key_path.exists() {
            let raw = fs::read_to_string(&key_path).map_err(|e| format!("读取主密钥失败: {e}"))?;
            let decoded = B64
                .decode(raw.trim())
                .map_err(|e| format!("主密钥解码失败: {e}"))?;
            if decoded.len() != 32 {
                return Err(".master.key 长度无效".to_string());
            }
            let mut arr = [0u8; 32];
            arr.copy_from_slice(&decoded);
            arr
        } else {
            let mut arr = [0u8; 32];
            rand::thread_rng().fill_bytes(&mut arr);
            fs::write(&key_path, B64.encode(arr)).map_err(|e| format!("写入主密钥失败: {e}"))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&key_path, fs::Permissions::from_mode(0o600));
            }
            arr
        };

        Ok(Self { key_bytes })
    }

    pub fn encrypt(&self, plaintext: &str) -> Result<String, String> {
        if plaintext.is_empty() {
            return Ok(String::new());
        }
        let cipher = Aes256Gcm::new_from_slice(&self.key_bytes)
            .map_err(|e| format!("初始化 AES-256-GCM 失败: {e}"))?;
        let mut iv = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut iv);
        let nonce = Nonce::from_slice(&iv);
        let ciphertext = cipher
            .encrypt(nonce, plaintext.as_bytes())
            .map_err(|e| format!("敏感字段加密失败: {e}"))?;
        Ok(format!("{}{}:{}", VERSION_PREFIX, B64.encode(iv), B64.encode(ciphertext)))
    }

    pub fn decrypt(&self, encrypted: &str) -> Result<String, String> {
        if encrypted.is_empty() {
            return Ok(String::new());
        }
        let body = encrypted
            .strip_prefix(VERSION_PREFIX)
            .ok_or_else(|| "不支持的密文版本".to_string())?;
        let mut parts = body.splitn(2, ':');
        let iv_b64 = parts.next().ok_or_else(|| "密文 IV 缺失".to_string())?;
        let ct_b64 = parts.next().ok_or_else(|| "密文数据缺失".to_string())?;
        let iv = B64.decode(iv_b64).map_err(|e| format!("IV 解码失败: {e}"))?;
        let ct = B64.decode(ct_b64).map_err(|e| format!("密文解码失败: {e}"))?;
        let cipher = Aes256Gcm::new_from_slice(&self.key_bytes)
            .map_err(|e| format!("初始化解密器失败: {e}"))?;
        let plain = cipher
            .decrypt(Nonce::from_slice(&iv), ct.as_ref())
            .map_err(|_| "敏感数据解密失败，请确认 .master.key 未被替换".to_string())?;
        String::from_utf8(plain).map_err(|e| format!("明文 UTF-8 解析失败: {e}"))
    }

    pub fn mask_secret(secret: &str) -> String {
        let trimmed = secret.trim();
        if trimmed.is_empty() {
            return "未配置".to_string();
        }
        let chars: Vec<char> = trimmed.chars().collect();
        if chars.len() <= 8 {
            let tail: String = chars[chars.len().saturating_sub(2)..].iter().collect();
            return format!("****{tail}");
        }
        let head: String = chars[..6].iter().collect();
        let tail: String = chars[chars.len() - 4..].iter().collect();
        format!("{head}••••••••{tail}")
    }
}
