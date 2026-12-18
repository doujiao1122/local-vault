//! vault-wasm — 离线密码库核心的 WebAssembly 绑定。
//!
//! 安全模型与桌面版 vault-core 完全一致：
//! - 主密码只在 wasm 内存中派生密钥，绝不回传给 JS，也不落盘。
//! - Argon2id + AES-256-GCM，随机盐 + 每次保存换 nonce。
//! - 加密后的 vault JSON 由 JS 侧存入 localStorage，wasm 只处理密文。
//! - 文件格式与桌面版 vault.json 兼容，可互相导入导出。
//! - 运行时零网络请求。

use std::cell::RefCell;

use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;
use zeroize::Zeroize;

// wasm32-unknown-unknown 下 SystemTime::now 不可用，改用 js_sys::Date::now()。
fn js_now_secs() -> u64 {
    (js_sys::Date::now() / 1000.0) as u64
}

const MEMORY_COST: u32 = 64 * 1024;
const TIME_COST: u32 = 3;
const PARALLELISM: u32 = 4;
const KEY_LEN: usize = 32;
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const FILE_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize)]
pub struct VaultEntry {
    pub id: String,
    pub title: String,
    pub username: String,
    pub password: String,
    pub url: String,
    pub notes: String,
    pub updated_at: u64,
}

#[derive(Serialize, Deserialize)]
struct VaultData {
    version: u32,
    entries: Vec<VaultEntry>,
}

#[derive(Serialize, Deserialize)]
struct VaultFile {
    version: u32,
    salt: Vec<u8>,
    nonce: Vec<u8>,
    ciphertext: Vec<u8>,
}

struct Session {
    salt: [u8; SALT_LEN],
    key: [u8; KEY_LEN],
    entries: Vec<VaultEntry>,
}

impl Session {
    fn clear(&mut self) {
        self.salt.zeroize();
        self.key.zeroize();
        self.entries.zeroize();
    }
}

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
}

fn err(msg: impl Into<String>) -> JsValue {
    JsValue::from_str(&msg.into())
}

fn derive_key(master: &str, salt: &[u8; SALT_LEN]) -> Result<[u8; KEY_LEN], JsValue> {
    let params = Params::new(MEMORY_COST, TIME_COST, PARALLELISM, Some(KEY_LEN))
        .map_err(|e| err(format!("argon2 参数错误: {e}")))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = [0u8; KEY_LEN];
    argon2
        .hash_password_into(master.as_bytes(), salt, &mut key)
        .map_err(|e| err(format!("密钥派生失败: {e}")))?;
    Ok(key)
}

fn encrypt(key: &[u8; KEY_LEN], salt: &[u8; SALT_LEN], entries: &[VaultEntry]) -> Result<String, JsValue> {
    let data = VaultData { version: FILE_VERSION, entries: entries.to_vec() };
    let plaintext = serde_json::to_vec(&data).map_err(|e| err(e.to_string()))?;
    let mut nonce_bytes = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce_bytes);
    let cipher = Aes256Gcm::new_from_slice(&key[..]).map_err(|e| err(e.to_string()))?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), plaintext.as_ref())
        .map_err(|e| err(format!("加密失败: {e}")))?;
    let file = VaultFile {
        version: FILE_VERSION,
        salt: salt.to_vec(),
        nonce: nonce_bytes.to_vec(),
        ciphertext,
    };
    serde_json::to_string(&file).map_err(|e| err(e.to_string()))
}

fn decrypt(master: &str, vault_json: &str) -> Result<([u8; SALT_LEN], [u8; KEY_LEN], Vec<VaultEntry>), JsValue> {
    let file: VaultFile = serde_json::from_str(vault_json).map_err(|_| err("密码库文件格式错误"))?;
    if file.version != FILE_VERSION {
        return Err(err("密码库版本不受支持"));
    }
    if file.salt.len() != SALT_LEN || file.nonce.len() != NONCE_LEN {
        return Err(err("密码库文件损坏"));
    }
    let mut salt = [0u8; SALT_LEN];
    salt.copy_from_slice(&file.salt);
    let key = derive_key(master, &salt)?;
    let cipher = Aes256Gcm::new_from_slice(&key[..]).map_err(|e| err(e.to_string()))?;
    let plaintext = cipher
        .decrypt(Nonce::from_slice(&file.nonce), file.ciphertext.as_ref())
        .map_err(|_| err("主密码错误或文件已损坏"))?;
    let data: VaultData =
        serde_json::from_slice(&plaintext).map_err(|_| err("主密码错误或文件已损坏"))?;
    Ok((salt, key, data.entries))
}

fn with_session<T>(f: impl FnOnce(&mut Session) -> Result<T, JsValue>) -> Result<T, JsValue> {
    SESSION.with(|s| {
        let mut borrow = s.borrow_mut();
        let session = borrow.as_mut().ok_or_else(|| err("密码库已锁定，请先解锁"))?;
        f(session)
    })
}

/// 是否已解锁（有活动会话）。
#[wasm_bindgen(js_name = isUnlocked)]
pub fn is_unlocked() -> bool {
    SESSION.with(|s| s.borrow().is_some())
}

/// 创建新密码库。返回加密后的 vault JSON 字符串（交给 JS 存 localStorage）。
#[wasm_bindgen(js_name = createVault)]
pub fn create_vault(master: &str) -> Result<String, JsValue> {
    if master.len() < 8 {
        return Err(err("主密码至少需要 8 个字符"));
    }
    let mut salt = [0u8; SALT_LEN];
    OsRng.fill_bytes(&mut salt);
    let key = derive_key(master, &salt)?;
    let entries: Vec<VaultEntry> = Vec::new();
    let json = encrypt(&key, &salt, &entries)?;

    SESSION.with(|s| {
        if let Some(old) = s.borrow_mut().as_mut() {
            old.clear();
        }
        *s.borrow_mut() = Some(Session { salt, key, entries });
    });
    Ok(json)
}

/// 用主密码解锁。返回条目列表的 JSON 字符串。
#[wasm_bindgen(js_name = unlockVault)]
pub fn unlock_vault(master: &str, vault_json: &str) -> Result<String, JsValue> {
    let (salt, key, entries) = decrypt(master, vault_json)?;
    let list = serde_json::to_string(&entries).map_err(|e| err(e.to_string()))?;
    SESSION.with(|s| {
        if let Some(old) = s.borrow_mut().as_mut() {
            old.clear();
        }
        *s.borrow_mut() = Some(Session { salt, key, entries });
    });
    Ok(list)
}

/// 锁定：清除 wasm 内存中的密钥与明文。
#[wasm_bindgen(js_name = lockVault)]
pub fn lock_vault() {
    SESSION.with(|s| {
        if let Some(session) = s.borrow_mut().as_mut() {
            session.clear();
        }
        *s.borrow_mut() = None;
    });
}

/// 返回当前条目列表 JSON。
#[wasm_bindgen(js_name = listEntries)]
pub fn list_entries() -> Result<String, JsValue> {
    with_session(|s| serde_json::to_string(&s.entries).map_err(|e| err(e.to_string())))
}

/// 新增条目（传入条目 JSON），返回新的加密 vault JSON 供 JS 持久化。
#[wasm_bindgen(js_name = addEntry)]
pub fn add_entry(entry_json: &str) -> Result<String, JsValue> {
    let mut entry: VaultEntry = serde_json::from_str(entry_json).map_err(|e| err(format!("条目格式错误: {e}")))?;
    with_session(|s| {
        if entry.id.is_empty() {
            let mut id = [0u8; 16];
            OsRng.fill_bytes(&mut id);
            entry.id = id.iter().map(|b| format!("{b:02x}")).collect();
        }
        entry.updated_at = now_secs();
        s.entries.push(entry);
        encrypt(&s.key, &s.salt, &s.entries)
    })
}

/// 更新条目，返回新的加密 vault JSON。
#[wasm_bindgen(js_name = updateEntry)]
pub fn update_entry(entry_json: &str) -> Result<String, JsValue> {
    let mut entry: VaultEntry = serde_json::from_str(entry_json).map_err(|e| err(format!("条目格式错误: {e}")))?;
    with_session(|s| {
        let pos = s.entries.iter().position(|e| e.id == entry.id).ok_or_else(|| err("未找到该条目"))?;
        entry.updated_at = now_secs();
        s.entries[pos] = entry;
        encrypt(&s.key, &s.salt, &s.entries)
    })
}

/// 删除条目，返回新的加密 vault JSON。
#[wasm_bindgen(js_name = removeEntry)]
pub fn remove_entry(id: &str) -> Result<String, JsValue> {
    with_session(|s| {
        let pos = s.entries.iter().position(|e| e.id == id).ok_or_else(|| err("未找到该条目"))?;
        s.entries.remove(pos);
        encrypt(&s.key, &s.salt, &s.entries)
    })
}

/// 修改主密码：换盐重新派生密钥，返回新的加密 vault JSON。
#[wasm_bindgen(js_name = changeMaster)]
pub fn change_master(old_master: &str, new_master: &str) -> Result<String, JsValue> {
    if new_master.len() < 8 {
        return Err(err("新主密码至少需要 8 个字符"));
    }
    with_session(|s| {
        let mut old_key = derive_key(old_master, &s.salt)?;
        if old_key != s.key {
            old_key.zeroize();
            return Err(err("旧主密码错误"));
        }
        let mut new_salt = [0u8; SALT_LEN];
        OsRng.fill_bytes(&mut new_salt);
        let new_key = derive_key(new_master, &new_salt)?;
        s.salt = new_salt;
        s.key = new_key;
        encrypt(&s.key, &s.salt, &s.entries)
    })
}

/// 生成强密码。
#[wasm_bindgen(js_name = generatePassword)]
pub fn generate_password(length: usize, upper: bool, lower: bool, digits: bool, symbols: bool) -> Result<String, JsValue> {
    if length < 4 || length > 128 {
        return Err(err("密码长度需在 4 到 128 之间"));
    }
    let mut charset = String::new();
    if upper { charset.push_str("ABCDEFGHJKLMNPQRSTUVWXYZ"); }
    if lower { charset.push_str("abcdefghijkmnopqrstuvwxyz"); }
    if digits { charset.push_str("23456789"); }
    if symbols { charset.push_str("!@#$%^&*-_=+?"); }
    if charset.is_empty() {
        return Err(err("至少选择一种字符类型"));
    }
    let bytes = charset.as_bytes();
    let mut out = String::with_capacity(length);
    let mut buf = [0u8; 1];
    for _ in 0..length {
        OsRng.fill_bytes(&mut buf);
        out.push(bytes[buf[0] as usize % bytes.len()] as char);
    }
    Ok(out)
}

/// 估算密码强度（0-4）。
#[wasm_bindgen(js_name = passwordStrength)]
pub fn password_strength(pw: &str) -> u32 {
    if pw.is_empty() { return 0; }
    let mut score = 0u32;
    if pw.len() >= 8 { score += 1; }
    if pw.len() >= 12 { score += 1; }
    if pw.chars().any(|c| c.is_ascii_uppercase()) && pw.chars().any(|c| c.is_ascii_lowercase()) { score += 1; }
    if pw.chars().any(|c| c.is_ascii_digit()) && pw.chars().any(|c| !c.is_ascii_alphanumeric()) { score += 1; }
    score.min(4)
}

fn now_secs() -> u64 {
    js_now_secs()
}
