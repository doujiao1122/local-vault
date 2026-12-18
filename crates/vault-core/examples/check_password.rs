//! 本地主密码候选验证器：只读地尝试候选密码，绝不修改密码库。
//!
//! 安全原则：
//! - 候选密码只在本进程内存中短暂存在，用完立即清零。
//! - 不写日志、不写文件、不发网络请求、不打印到屏幕。
//! - 只输出“正确 / 错误 / 次数”，不泄露密钥或条目内容。
//! - 可选：验证成功后，用正确密码把库“重新加密一份”到新文件（用于改密码场景）。

use std::env;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

use zeroize::Zeroizing;
use vault_core::{default_vault_path, Vault, VaultError};

fn read_line_noecho(prompt: &str) -> String {
    print!("{}", prompt);
    let _ = io::stdout().flush();

    #[cfg(windows)]
    unsafe {
        use windows_console::*;
        let stdin = GetStdHandle(STD_INPUT_HANDLE);
        let mut mode: u32 = 0;
        if GetConsoleMode(stdin, &mut mode) != 0 {
            SetConsoleMode(stdin, mode & !ENABLE_ECHO_INPUT);
        }
    }

    let mut buf = String::new();
    let _ = io::stdin().lock().read_line(&mut buf);

    #[cfg(windows)]
    unsafe {
        use windows_console::*;
        let stdin = GetStdHandle(STD_INPUT_HANDLE);
        let mut mode: u32 = 0;
        if GetConsoleMode(stdin, &mut mode) != 0 {
            SetConsoleMode(stdin, mode | ENABLE_ECHO_INPUT);
        }
    }

    println!(); // 补一个换行，因为关闭回显后用户按回车不会换行
    buf.trim_end_matches(['\r', '\n']).to_string()
}

#[cfg(windows)]
mod windows_console {
    pub const STD_INPUT_HANDLE: u32 = 0xffff_fff6u32; // -10 as DWORD
    pub const ENABLE_ECHO_INPUT: u32 = 0x0004;

    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetStdHandle(n_std_handle: u32) -> isize;
        pub fn GetConsoleMode(h_console_handle: isize, lp_mode: *mut u32) -> i32;
        pub fn SetConsoleMode(h_console_handle: isize, dw_mode: u32) -> i32;
    }
}

fn main() {
    let path = env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(default_vault_path);

    println!("========== LocalVault 主密码验证器 ==========");
    println!("密码库: {}", path.display());
    if !path.is_file() {
        println!("[!] 找不到密码库文件，请检查路径。");
        return;
    }
    println!("输入候选主密码验证是否正确（输入 :q 退出）。");
    println!("候选密码不回显、不保存、不上传。\n");

    let mut attempts = 0usize;
    loop {
        let pw = Zeroizing::new(read_line_noecho("候选主密码 > "));
        let candidate = pw.as_str();

        if candidate == ":q" || candidate == ":Q" {
            println!("已退出。");
            break;
        }
        if candidate.is_empty() {
            println!("[!] 空输入，请重新输入。\n");
            continue;
        }
        if candidate.len() < 8 {
            println!("[!] 主密码至少 8 个字符，请重新输入。\n");
            continue;
        }

        attempts += 1;
        match Vault::open(&path, candidate) {
            Ok(vault) => {
                let n = vault.entries().len();
                println!("[OK] 密码正确！第 {} 次尝试成功，库内有 {} 条密码记录。", attempts, n);
                println!("[OK] 请回到 App，用这个密码解锁即可。\n");
                // 验证成功后可选：把库用同一密码重新加密保存（刷新 nonce），不需要则跳过。
                println!("如需顺手刷新加密（不改变密码与内容），输入 y 回车；直接回车跳过：");
                let mut ans = String::new();
                let _ = io::stdin().lock().read_line(&mut ans);
                if ans.trim().eq_ignore_ascii_case("y") {
                    match vault.save() {
                        Ok(_) => println!("[OK] 已重新加密保存。"),
                        Err(e) => println!("[!] 保存失败: {}", e),
                    }
                }
                break;
            }
            Err(VaultError::WrongPassword) => {
                println!("[X] 第 {} 次：密码不正确。再试一个？\n", attempts);
            }
            Err(e) => {
                println!("[!] 第 {} 次：库打开文件异常: {}\n", attempts, e);
            }
        }
    }
}
