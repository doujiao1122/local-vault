//! importer — 从浏览器导出的密码文件导入条目。
//!
//! 支持格式：
//! - Chrome / Edge 导出 CSV：`name,url,username,password`
//! - 常见于第一列带 BOM、字段含引号/逗号/换行、CRLF 行尾。
//! - 也兼容 Firefox 列名（url 在 username 之前 / 之后自动识别）。
//!
//! 本模块纯字符串处理，不联网、不写盘。

use crate::VaultEntry;

/// 一行解析结果。
#[derive(Debug, Clone)]
pub struct ImportRow {
    pub title: String,
    pub url: String,
    pub username: String,
    pub password: String,
}

/// 解析浏览器导出的 CSV 文本。
///
/// 返回 (成功行, 跳过的表头/空行数, 错误描述列表)。
pub fn parse_browser_csv(text: &str) -> (Vec<ImportRow>, usize, Vec<String>) {
    let records = parse_csv_records(text);
    let mut rows = Vec::new();
    let mut skipped = 0usize;
    let mut errors = Vec::new();

    if records.is_empty() {
        return (rows, skipped, errors);
    }

    // 识别表头：把第一行按列名建立映射。
    let header = &records[0];
    let mut col = HeaderMap::default();
    let has_header = looks_like_header(header);
    if has_header {
        for (i, h) in header.iter().enumerate() {
            let key = h.trim().to_ascii_lowercase();
            match key.as_str() {
                "name" | "title" | "名称" => col.title = Some(i),
                "url" | "uri" | "网址" | "网站" => col.url = Some(i),
                "username" | "user" | "email" | "e-mail" | "用户名" | "邮箱" => col.username = Some(i),
                "password" | "密码" => col.password = Some(i),
                _ => {}
            }
        }
        skipped += 1;
    } else {
        // 无表头，按 Chrome/Edge 默认顺序 name,url,username,password
        col = HeaderMap { title: Some(0), url: Some(1), username: Some(2), password: Some(3) };
    }

    if col.password.is_none() {
        errors.push("未找到密码列（需要 password 列）".into());
        return (rows, skipped, errors);
    }
    let title_i = col.title;
    let url_i = col.url;
    let user_i = col.username;
    let pass_i = col.password.unwrap();

    for (idx, rec) in records.iter().enumerate().skip(if has_header { 1 } else { 0 }) {
        if rec.is_empty() || rec.iter().all(|c| c.trim().is_empty()) {
            skipped += 1;
            continue;
        }
        let get = |i: Option<usize>| -> String {
            i.and_then(|k| rec.get(k)).map(|s| s.trim().to_string()).unwrap_or_default()
        };
        let password = get(Some(pass_i));
        if password.is_empty() {
            skipped += 1;
            continue;
        }
        let title = {
            let t = get(title_i);
            if t.is_empty() {
                let u = get(url_i);
                if u.is_empty() { format!("导入条目 {}", idx + 1) } else { domain_of(&u).to_string() }
            } else {
                t
            }
        };
        rows.push(ImportRow {
            title,
            url: get(url_i),
            username: get(user_i),
            password,
        });
    }

    (rows, skipped, errors)
}

#[derive(Default)]
struct HeaderMap {
    title: Option<usize>,
    url: Option<usize>,
    username: Option<usize>,
    password: Option<usize>,
}

fn looks_like_header(first: &[String]) -> bool {
    if first.is_empty() { return false; }
    let joined = first.join(",").to_ascii_lowercase();
    joined.contains("password") || joined.contains("密码")
}

/// 极简但健壮的 CSV 记录解析器，支持：
/// - 双引号包裹字段，字段内 "" 表示转义的引号
/// - 字段内逗号与换行
/// - CRLF / LF 行尾
/// - UTF-8 BOM
fn parse_csv_records(text: &str) -> Vec<Vec<String>> {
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
                if i + 1 < chars.len() && chars[i + 1] == '"' {
                    field.push('"');
                    i += 2;
                    continue;
                }
                in_quotes = false;
                i += 1;
                continue;
            }
            field.push(c);
            i += 1;
            continue;
        }
        match c {
            '"' => { in_quotes = true; i += 1; }
            ',' => { record.push(std::mem::take(&mut field)); i += 1; }
            '\r' => {
                if i + 1 < chars.len() && chars[i + 1] == '\n' { i += 1; }
                record.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut record));
                i += 1;
            }
            '\n' => {
                record.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut record));
                i += 1;
            }
            _ => { field.push(c); i += 1; }
        }
    }
    if !field.is_empty() || !record.is_empty() {
        record.push(field);
        records.push(record);
    }
    records
}

fn domain_of(url: &str) -> &str {
    let s = url.split("//").last().unwrap_or(url);
    let host = s.split('/').next().unwrap_or(s);
    host.split('@').last().unwrap_or(host)
}

/// 把解析行转成 VaultEntry（不覆盖 id、设置时间戳由调用方完成）。
pub fn rows_to_entries(rows: Vec<ImportRow>) -> Vec<VaultEntry> {
    rows.into_iter().map(|r| VaultEntry {
        id: String::new(),
        title: r.title,
        username: r.username,
        password: r.password,
        url: r.url,
        notes: String::new(),
        updated_at: 0,
    }).collect()
}

/// 批量追加条目到密码库，跳过重复（相同 username+password 视为已存在）。
/// 返回 (新增数, 跳过数)。
pub fn append_unique(vault: &mut crate::Vault, entries: Vec<VaultEntry>) -> (usize, usize) {
    let mut added = 0usize;
    let mut skipped = 0usize;
    // 先建立已有条目指纹集合
    let mut seen: std::collections::HashSet<(String, String)> = std::collections::HashSet::new();
    for e in vault.entries() {
        seen.insert((e.username.clone(), e.password.clone()));
    }
    for e in entries {
        let key = (e.username.clone(), e.password.clone());
        if seen.contains(&key) {
            skipped += 1;
            continue;
        }
        if vault.add(e).is_ok() {
            seen.insert(key);
            added += 1;
        } else {
            skipped += 1;
        }
    }
    (added, skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_edge_standard() {
        let csv = "name,url,username,password\r\nGitHub,https://github.com,me@x.com,p@ss\r\n";
        let (rows, skipped, errors) = parse_browser_csv(csv);
        assert!(errors.is_empty());
        assert_eq!(skipped, 1);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "GitHub");
        assert_eq!(rows[0].username, "me@x.com");
        assert_eq!(rows[0].password, "p@ss");
    }

    #[test]
    fn parse_quoted_comma_and_bom() {
        let csv = "\u{feff}name,url,username,password\n\"Bank, Inc\",https://bank.com,user,\"a,b\"\"c\"\n";
        let (rows, _, errors) = parse_browser_csv(csv);
        assert!(errors.is_empty());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "Bank, Inc");
        assert_eq!(rows[0].password, "a,b\"c");
    }

    #[test]
    fn parse_no_header() {
        let csv = "Site,https://site.com,bob,secret\n";
        let (rows, _, errors) = parse_browser_csv(csv);
        assert!(errors.is_empty());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "Site");
    }
}
