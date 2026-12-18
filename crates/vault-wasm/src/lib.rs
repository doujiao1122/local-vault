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

/// 从浏览器导出的 CSV 文本导入条目。
/// 返回 JSON：{ added: number, skipped: number, errors: string[] }，并持久化到 session。
#[wasm_bindgen(js_name = importCsv)]
pub fn import_csv(csv_text: &str) -> Result<String, JsValue> {
    let rows = parse_browser_csv(csv_text);
    let mut added = 0usize;
    let mut skipped = 0usize;
    with_session(|s| {
        let mut seen: std::collections::HashSet<(String, String)> = std::collections::HashSet::new();
        for e in &s.entries {
            seen.insert((e.username.clone(), e.password.clone()));
        }
        for (title, url, username, password) in rows {
            let key = (username.clone(), password.clone());
            if seen.contains(&key) || password.is_empty() {
                skipped += 1;
                continue;
            }
            let mut id = [0u8; 16];
            OsRng.fill_bytes(&mut id);
            s.entries.push(VaultEntry {
                id: id.iter().map(|b| format!("{b:02x}")).collect(),
                title, username, password, url,
                notes: String::new(),
                updated_at: now_secs(),
            });
            seen.insert(key);
            added += 1;
        }
        let json = encrypt(&s.key, &s.salt, &s.entries)?;
        // 把 vault json 和统计一起返回，JS 侧据此更新 localStorage
        let summary = serde_json::json!({ "added": added, "skipped": skipped, "errors": [] });
        Ok(format!("{}\u{1}{}", json, summary))
    })
}

/// CSV 解析（与 vault-core importer 同算法）。
fn parse_browser_csv(text: &str) -> Vec<(String, String, String, String)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let chars: Vec<char> = text.chars().collect();
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut record: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if in_quotes {
            if c == '"' {
                if i + 1 < chars.len() && chars[i + 1] == '"' { field.push('"'); i += 2; continue; }
                in_quotes = false; i += 1; continue;
            }
            field.push(c); i += 1; continue;
        }
        match c {
            '"' => { in_quotes = true; i += 1; }
            ',' => { record.push(std::mem::take(&mut field)); i += 1; }
            '\r' => {
                if i + 1 < chars.len() && chars[i + 1] == '\n' { i += 1; }
                record.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut record)); i += 1;
            }
            '\n' => { record.push(std::mem::take(&mut field)); records.push(std::mem::take(&mut record)); i += 1; }
            _ => { field.push(c); i += 1; }
        }
    }
    if !field.is_empty() || !record.is_empty() { record.push(field); records.push(record); }
    if records.is_empty() { return Vec::new(); }

    let header = &records[0];
    let has_header = {
        let j = header.join(",").to_ascii_lowercase();
        j.contains("password") || j.contains("密码")
    };
    let mut col = [None::<usize>; 4]; // title, url, username, password
    if has_header {
        for (idx, h) in header.iter().enumerate() {
            match h.trim().to_ascii_lowercase().as_str() {
                "name" | "title" | "名称" => col[0] = Some(idx),
                "url" | "uri" | "网址" | "网站" => col[1] = Some(idx),
                "username" | "user" | "email" | "e-mail" | "用户名" | "邮箱" => col[2] = Some(idx),
                "password" | "密码" => col[3] = Some(idx),
                _ => {}
            }
        }
    } else {
        col = [Some(0), Some(1), Some(2), Some(3)];
    }
    let Some(pass_i) = col[3] else { return Vec::new(); };

    let mut out = Vec::new();
    for (idx, rec) in records.iter().enumerate().skip(if has_header { 1 } else { 0 }) {
        if rec.is_empty() || rec.iter().all(|c| c.trim().is_empty()) { continue; }
        let get = |c: Option<usize>| c.and_then(|k| rec.get(k)).map(|s| s.trim().to_string()).unwrap_or_default();
        let password = get(Some(pass_i));
        if password.is_empty() { continue; }
        let title = {
            let t = get(col[0]);
            if t.is_empty() {
                let u = get(col[1]);
                if u.is_empty() { format!("导入条目 {}", idx + 1) }
                else { u.split("//").last().unwrap_or(&u).split('/').next().unwrap_or(&u).to_string() }
            } else { t }
        };
        out.push((title, get(col[1]), get(col[2]), password));
    }
    out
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

/// 导出当前加密库文件（密文），交给 JS 存成文件，用主密码可在另一台设备打开。
#[wasm_bindgen(js_name = exportVault)]
pub fn export_vault() -> Result<String, JsValue> {
    with_session(|s| encrypt(&s.key, &s.salt, &s.entries))
}

/// 用主密码解密另一台设备导出的加密库，把条目合并进当前会话。
/// 返回 "新的加密库 JSON\u{1}{ added, updated, skipped }"。
/// 合并规则：同 id 取 updated_at 更新的一方；同「用户名+密码」视为同一条，避免重复。
#[wasm_bindgen(js_name = mergeVault)]
pub fn merge_vault(master: &str, vault_json: &str) -> Result<String, JsValue> {
    let (mut incoming_salt, mut incoming_key, incoming) = decrypt(master, vault_json)?;
    incoming_salt.zeroize();
    incoming_key.zeroize();
    with_session(|s| {
        let mut added = 0usize;
        let mut updated = 0usize;
        let mut skipped = 0usize;
        for entry in incoming {
            if let Some(pos) = s.entries.iter().position(|e| e.id == entry.id) {
                if entry.updated_at > s.entries[pos].updated_at {
                    s.entries[pos] = entry;
                    updated += 1;
                } else {
                    skipped += 1;
                }
            } else if !entry.username.is_empty()
                && s.entries.iter().any(|e| {
                    e.username == entry.username && e.password == entry.password
                })
            {
                skipped += 1;
            } else {
                s.entries.push(entry);
                added += 1;
            }
        }
        let json = encrypt(&s.key, &s.salt, &s.entries)?;
        let summary = serde_json::json!({
            "added": added, "updated": updated, "skipped": skipped
        });
        Ok(format!("{}\u{1}{}", json, summary))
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
