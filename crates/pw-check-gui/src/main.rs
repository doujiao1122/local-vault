//! 图形界面主密码验证器：只读地尝试候选密码，绝不修改密码库。

use std::cell::RefCell;
use std::rc::Rc;

use slint::ComponentHandle;
use vault_core::{default_vault_path, Vault, VaultError};

slint::include_modules!();

fn main() {
    let path = default_vault_path();
    let win = CheckWindow::new().expect("failed to create window");
    win.set_vault_path(path.to_string_lossy().into_owned().into());
    win.set_result_text("输入一个候选密码，然后点击「验证密码」".into());
    win.set_result_color(slint::Color::from_argb_encoded(0xFF8B949E));

    let attempts = Rc::new(RefCell::new(0usize));
    let found = Rc::new(RefCell::new(false));

    // 验证按钮
    {
        let win_weak = win.as_weak();
        let path = path.clone();
        let attempts = attempts.clone();
        let found = found.clone();
        win.on_request_check(move || {
            let Some(win) = win_weak.upgrade() else { return };
            if *found.borrow() {
                return; // 已找到，忽略后续验证
            }
            let candidate = win.get_candidate().to_string();
            if candidate.is_empty() {
                win.set_result_text("请先输入候选密码".into());
                win.set_result_color(slint::Color::from_argb_encoded(0xFFD29922));
                return;
            }
            if candidate.len() < 8 {
                win.set_result_text("主密码至少 8 个字符".into());
                win.set_result_color(slint::Color::from_argb_encoded(0xFFD29922));
                return;
            }

            let mut n = attempts.borrow_mut();
            *n += 1;
            let try_no = *n;
            drop(n);

            match Vault::open(&path, &candidate) {
                Ok(vault) => {
                    let count = vault.entries().len();
                    *found.borrow_mut() = true;
                    win.set_result_text(
                        format!("✅ 找到了！第 {} 次尝试成功，库内有 {} 条密码记录。\n请回到 LocalVault 用这个密码解锁。", try_no, count).into(),
                    );
                    win.set_result_color(slint::Color::from_argb_encoded(0xFF3FB950));
                }
                Err(VaultError::WrongPassword) => {
                    win.set_result_text(format!("❌ 第 {} 次：密码不正确，再试一个。", try_no).into());
                    win.set_result_color(slint::Color::from_argb_encoded(0xFFF85149));
                }
                Err(e) => {
                    win.set_result_text(format!("⚠️ 第 {} 次：打开文件异常：{}", try_no, e).into());
                    win.set_result_color(slint::Color::from_argb_encoded(0xFFD29922));
                }
            }
            win.set_attempts(try_no as i32);
        });
    }

    // 关闭按钮
    {
        let win_weak = win.as_weak();
        win.on_request_quit(move || {
            if let Some(win) = win_weak.upgrade() {
                let _ = win.hide();
            }
        });
    }

    win.run().expect("window run failed");
}
