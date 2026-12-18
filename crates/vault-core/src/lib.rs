//! vault-core — 完全离线的加密密码库核心。
//!
//! 设计原则：
//! - 主密码永不落盘，只用 Argon2id 派生出 32 字节密钥，用完即清零。
//! - 数据用 AES-256-GCM 加密，随机盐 + 随机 nonce，每次保存都换 nonce。
//! - 写入采用「临时文件 + 原子重命名」，避免中途崩溃损坏密码库。
//! - 整个 crate 不引用任何网络相关代码，运行时零联网。

use std::fmt;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

pub mod importer;

/// Argon2id 参数：64 MiB 内存、3 轮、4 并行、32 字节输出。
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

impl VaultEntry {
    pub fn new(title: impl Into<String>, username: impl Into<String>, password: impl Into<String>) -> Self {
        Self {
            id: random_id(),
            title: title.into(),
            username: username.into(),
            password: password.into(),
            url: String::new(),
            notes: String::new(),
            updated_at: now_secs(),
        }
    }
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VaultError {
    AlreadyExists,
    NotFound,
    WrongPassword,
    Corrupted,
    UnsupportedVersion,
    Io(String),
    Crypto(String),
}

impl fmt::Display for VaultError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let msg = match self {
            VaultError::AlreadyExists => "密码库已存在".into(),
            VaultError::NotFound => "密码库不存在".into(),
            VaultError::WrongPassword => "主密码错误或文件已损坏".into(),
            VaultError::Corrupted => "密码库文件格式错误".into(),
            VaultError::UnsupportedVersion => "密码库版本不受支持".into(),
            VaultError::Io(s) => format!("文件操作失败: {s}"),
            VaultError::Crypto(s) => format!("加密失败: {s}"),
        };
        write!(f, "{msg}")
    }
}

impl std::error::Error for VaultError {}

/// 已解锁的密码库。主密码不保存在结构体里，只有派生密钥。
pub struct Vault {
    path: PathBuf,
    salt: [u8; SALT_LEN],
    key: Zeroizing<[u8; KEY_LEN]>,
    entries: Vec<VaultEntry>,
}

impl Vault {
    /// 判断路径上是否已有密码库文件。
    pub fn exists(path: &Path) -> bool {
        path.is_file()
    }

    /// 新建一个密码库；若文件已存在则拒绝覆盖。
    pub fn create(path: &Path, master: &str) -> Result<Self, VaultError> {
        if Self::exists(path) {
            return Err(VaultError::AlreadyExists);
        }
        if master.len() < 8 {
            return Err(VaultError::Crypto("主密码至少需要 8 个字符".into()));
        }

        let mut salt = [0u8; SALT_LEN];
        OsRng.fill_bytes(&mut salt);
        let key = derive_key(master, &salt)?;

        let vault = Self {
            path: path.to_path_buf(),
            salt,
            key,
            entries: Vec::new(),
        };
        vault.save_to_disk()?;
        Ok(vault)
    }

    /// 用主密码打开已有密码库。密码错误返回 WrongPassword。
    pub fn open(path: &Path, master: &str) -> Result<Self, VaultError> {
        let bytes = fs::read(path).map_err(|e| VaultError::Io(e.to_string()))?;
        let file: VaultFile = serde_json::from_slice(&bytes).map_err(|_| VaultError::Corrupted)?;

        if file.version != FILE_VERSION {
            return Err(VaultError::UnsupportedVersion);
        }
        if file.salt.len() != SALT_LEN || file.nonce.len() != NONCE_LEN {
            return Err(VaultError::Corrupted);
        }

        let mut salt = [0u8; SALT_LEN];
        salt.copy_from_slice(&file.salt);
        let key = derive_key(master, &salt)?;

        let cipher = Aes256Gcm::new_from_slice(&key[..])
            .map_err(|e| VaultError::Crypto(e.to_string()))?;
        let plaintext = cipher
            .decrypt(Nonce::from_slice(&file.nonce), file.ciphertext.as_ref())
            .map_err(|_| VaultError::WrongPassword)?;
        let data: VaultData =
            serde_json::from_slice(&plaintext).map_err(|_| VaultError::WrongPassword)?;

        Ok(Self {
            path: path.to_path_buf(),
            salt,
            key,
            entries: data.entries,
        })
    }

    /// 把当前内容加密写回磁盘（原子写入）。
    pub fn save(&self) -> Result<(), VaultError> {
        self.save_to_disk()
    }

    fn save_to_disk(&self) -> Result<(), VaultError> {
        let data = VaultData {
            version: FILE_VERSION,
            entries: self.entries.clone(),
        };
        let plaintext = serde_json::to_vec(&data).map_err(|e| VaultError::Crypto(e.to_string()))?;

        let mut nonce_bytes = [0u8; NONCE_LEN];
        OsRng.fill_bytes(&mut nonce_bytes);
        let cipher = Aes256Gcm::new_from_slice(&self.key[..])
            .map_err(|e| VaultError::Crypto(e.to_string()))?;
        let ciphertext = cipher
            .encrypt(Nonce::from_slice(&nonce_bytes), plaintext.as_ref())
            .map_err(|e| VaultError::Crypto(e.to_string()))?;

        let file = VaultFile {
            version: FILE_VERSION,
            salt: self.salt.to_vec(),
            nonce: nonce_bytes.to_vec(),
            ciphertext,
        };
        let bytes = serde_json::to_vec(&file).map_err(|e| VaultError::Crypto(e.to_string()))?;

        // 原子写入：写同目录临时文件，再 rename 覆盖目标。
        let parent = self.path.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent).map_err(|e| VaultError::Io(e.to_string()))?;
        let tmp = self.path.with_extension("vault.tmp");
        {
            let mut f = fs::File::create(&tmp).map_err(|e| VaultError::Io(e.to_string()))?;
            f.write_all(&bytes).map_err(|e| VaultError::Io(e.to_string()))?;
            f.sync_all().map_err(|e| VaultError::Io(e.to_string()))?;
        }
        fs::rename(&tmp, &self.path).map_err(|e| VaultError::Io(e.to_string()))?;
        Ok(())
    }

    pub fn entries(&self) -> &[VaultEntry] {
        &self.entries
    }

    pub fn find(&self, id: &str) -> Option<&VaultEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    pub fn add(&mut self, mut entry: VaultEntry) -> Result<(), VaultError> {
        if entry.id.is_empty() {
            entry.id = random_id();
        }
        entry.updated_at = now_secs();
        self.entries.push(entry);
        self.save()
    }

    pub fn update(&mut self, entry: VaultEntry) -> Result<(), VaultError> {
        let pos = self.entries.iter().position(|e| e.id == entry.id)
            .ok_or(VaultError::NotFound)?;
        let mut entry = entry;
        entry.updated_at = now_secs();
        self.entries[pos] = entry;
        self.save()
    }

    pub fn remove(&mut self, id: &str) -> Result<(), VaultError> {
        let pos = self.entries.iter().position(|e| e.id == id)
            .ok_or(VaultError::NotFound)?;
        self.entries.remove(pos);
        self.save()
    }

    /// 从浏览器导出的 CSV 文本导入条目。
    /// 返回 (新增数, 跳过数, 解析错误列表)。去重按 username+password。
    pub fn import_csv(&mut self, csv_text: &str) -> (usize, usize, Vec<String>) {
        let (rows, _skipped, errors) = importer::parse_browser_csv(csv_text);
        let entries = importer::rows_to_entries(rows);
        let (added, dup) = importer::append_unique(self, entries);
        (added, dup, errors)
    }

    /// 修改主密码：换盐重新派生密钥，并用新密钥重写文件。
    pub fn change_master(&mut self, old_master: &str, new_master: &str) -> Result<(), VaultError> {
        let old_key = derive_key(old_master, &self.salt)?;
        if old_key != self.key {
            return Err(VaultError::WrongPassword);
        }
        if new_master.len() < 8 {
            return Err(VaultError::Crypto("主密码至少需要 8 个字符".into()));
        }
        let mut new_salt = [0u8; SALT_LEN];
        OsRng.fill_bytes(&mut new_salt);
        let new_key = derive_key(new_master, &new_salt)?;
        self.salt = new_salt;
        *self.key = *new_key;
        self.save()
    }

    /// 用主密码解密另一台设备导出的加密库，并把条目合并进当前库。
    /// 返回 (新增数, 更新数, 跳过数)。合并后立刻原子写回本地文件。
    pub fn merge_vault_json(&mut self, master: &str, vault_json: &str) -> Result<(usize, usize, usize), VaultError> {
        let file: VaultFile = serde_json::from_str(vault_json).map_err(|_| VaultError::Corrupted)?;
        if file.version != FILE_VERSION {
            return Err(VaultError::UnsupportedVersion);
        }
        if file.salt.len() != SALT_LEN || file.nonce.len() != NONCE_LEN {
            return Err(VaultError::Corrupted);
        }
        let mut salt = [0u8; SALT_LEN];
        salt.copy_from_slice(&file.salt);
        let key = derive_key(master, &salt)?;
        let cipher = Aes256Gcm::new_from_slice(&key[..])
            .map_err(|e| VaultError::Crypto(e.to_string()))?;
        let plaintext = cipher
            .decrypt(Nonce::from_slice(&file.nonce), file.ciphertext.as_ref())
            .map_err(|_| VaultError::WrongPassword)?;
        let data: VaultData =
            serde_json::from_slice(&plaintext).map_err(|_| VaultError::WrongPassword)?;

        let mut added = 0usize;
        let mut updated = 0usize;
        let mut skipped = 0usize;
        for entry in data.entries {
            if let Some(pos) = self.entries.iter().position(|e| e.id == entry.id) {
                if entry.updated_at > self.entries[pos].updated_at {
                    self.entries[pos] = entry;
                    updated += 1;
                } else {
                    skipped += 1;
                }
            } else if !entry.username.is_empty()
                && self.entries.iter().any(|e| {
                    e.username == entry.username && e.password == entry.password
                })
            {
                skipped += 1;
            } else {
                self.entries.push(entry);
                added += 1;
            }
        }
        self.save()?;
        Ok((added, updated, skipped))
    }

    /// 锁定：清除内存中的派生密钥和条目副本。
    pub fn lock(&mut self) {
        self.key.zeroize();
        self.entries.zeroize();
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

fn derive_key(master: &str, salt: &[u8; SALT_LEN]) -> Result<Zeroizing<[u8; KEY_LEN]>, VaultError> {
    let params = Params::new(MEMORY_COST, TIME_COST, PARALLELISM, Some(KEY_LEN))
        .map_err(|e| VaultError::Crypto(e.to_string()))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    argon2
        .hash_password_into(master.as_bytes(), salt, &mut *key)
        .map_err(|e| VaultError::Crypto(e.to_string()))?;
    Ok(key)
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

fn random_id() -> String {
    let mut bytes = [0u8; 16];
    OsRng.fill_bytes(&mut bytes);
    hex_encode(&bytes)
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

#[derive(Debug, Clone, Copy)]
pub struct PasswordOptions {
    pub length: usize,
    pub upper: bool,
    pub lower: bool,
    pub digits: bool,
    pub symbols: bool,
}

impl Default for PasswordOptions {
    fn default() -> Self {
        Self { length: 20, upper: true, lower: true, digits: true, symbols: true }
    }
}

/// 使用操作系统 CSPRNG 生成密码，保证每类被选中的字符至少出现一个。
pub fn generate_password(opts: PasswordOptions) -> String {
    const UPPER: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
    const LOWER: &[u8] = b"abcdefghijkmnopqrstuvwxyz";
    const DIGITS: &[u8] = b"23456789";
    const SYMBOLS: &[u8] = b"!@#$%^&*()-_=+[]{}:,.?";

    let mut groups: Vec<&[u8]> = Vec::new();
    if opts.upper { groups.push(UPPER); }
    if opts.lower { groups.push(LOWER); }
    if opts.digits { groups.push(DIGITS); }
    if opts.symbols { groups.push(SYMBOLS); }
    if groups.is_empty() { groups.push(LOWER); }

    let mut all: Vec<u8> = groups.iter().flat_map(|g| g.iter().copied()).collect();
    if all.is_empty() { all.extend_from_slice(LOWER); }

    let len = opts.length.max(4);
    let mut out: Vec<u8> = Vec::with_capacity(len);
    for g in &groups {
        out.push(g[(OsRng.next_u32() as usize) % g.len()]);
    }
    for _ in out.len()..len {
        out.push(all[(OsRng.next_u32() as usize) % all.len()]);
    }
    // Fisher-Yates 洗牌，避免必选字符总在开头。
    for i in (1..out.len()).rev() {
        let j = (OsRng.next_u32() as usize) % (i + 1);
        out.swap(i, j);
    }
    String::from_utf8(out).unwrap_or_default()
}

/// 默认密码库路径：优先 DATA_LOCAL_DIR，否则当前目录。
pub fn default_vault_path() -> PathBuf {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"));
    #[cfg(target_os = "linux")]
    let base = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    let base: Option<PathBuf> = None;

    base.unwrap_or_else(|| PathBuf::from(".")).join("local-vault").join("vault.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("lv_test_{}_{}.json", name, std::process::id()))
    }

    #[test]
    fn create_unlock_save_roundtrip() {
        let p = temp_path("roundtrip");
        let _ = fs::remove_file(&p);
        let mut v = Vault::create(&p, "correct-horse-battery").unwrap();
        v.add(VaultEntry::new("Email", "me@example.com", "s3cr3t")).unwrap();
        drop(v);

        let mut v = Vault::open(&p, "correct-horse-battery").unwrap();
        assert_eq!(v.entries().len(), 1);
        assert_eq!(v.entries()[0].password, "s3cr3t");
        v.remove(&v.entries()[0].id.clone()).unwrap();
        drop(v);

        let v = Vault::open(&p, "correct-horse-battery").unwrap();
        assert!(v.entries().is_empty());
        let _ = fs::remove_file(&p);
    }

    #[test]
    fn wrong_password_rejected() {
        let p = temp_path("wrongpw");
        let _ = fs::remove_file(&p);
        let v = Vault::create(&p, "right-password").unwrap();
        drop(v);
        assert!(matches!(Vault::open(&p, "wrong-password"), Err(VaultError::WrongPassword)));
        let _ = fs::remove_file(&p);
    }

    #[test]
    fn merge_foreign_vault_roundtrip() {
        let p1 = temp_path("merge_a");
        let p2 = temp_path("merge_b");
        let _ = fs::remove_file(&p1);
        let _ = fs::remove_file(&p2);
        let mut a = Vault::create(&p1, "master-aaaa").unwrap();
        a.add(VaultEntry::new("A", "a@example.com", "pw-a")).unwrap();
        let mut b = Vault::create(&p2, "master-bbbb").unwrap();
        b.add(VaultEntry::new("B", "b@example.com", "pw-b")).unwrap();
        drop(a);
        drop(b);
        let foreign = fs::read_to_string(&p2).unwrap();

        let mut a = Vault::open(&p1, "master-aaaa").unwrap();
        assert!(matches!(a.merge_vault_json("wrong", &foreign), Err(VaultError::WrongPassword)));
        let (added, updated, skipped) = a.merge_vault_json("master-bbbb", &foreign).unwrap();
        assert_eq!((added, updated, skipped), (1, 0, 0));
        drop(a);
        let a = Vault::open(&p1, "master-aaaa").unwrap();
        assert_eq!(a.entries().len(), 2);
        assert!(a.entries().iter().any(|e| e.title == "B"));
        let _ = fs::remove_file(&p1);
        let _ = fs::remove_file(&p2);
    }

    #[test]
    fn generated_password_has_all_selected_groups() {
        let pw = generate_password(PasswordOptions::default());
        assert_eq!(pw.len(), 20);
        assert!(pw.chars().any(|c| c.is_ascii_uppercase()));
        assert!(pw.chars().any(|c| c.is_ascii_lowercase()));
        assert!(pw.chars().any(|c| c.is_ascii_digit()));
    }
}
