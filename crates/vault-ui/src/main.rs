slint::include_modules!();

#[cfg(windows)]
mod file_dialog;

mod site_brands;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::Model;
use vault_core::{generate_password, default_vault_path, PasswordOptions, Vault, VaultEntry};

fn as_model(list: Vec<UiEntry>) -> slint::ModelRc<UiEntry> {
    slint::ModelRc::new(slint::VecModel::from(list))
}

const AUTO_LOCK: Duration = Duration::from_secs(300);

const AVATAR_COLORS: [u32; 6] = [
    0x5B7CFA, 0xA371F7, 0x2DD4BF, 0xF59E0B, 0xEF4444, 0x8B5CF6,
];

fn parse_hex_color(hex: &str) -> slint::Color {
    let h = hex.trim_start_matches('#');
    let r = u8::from_str_radix(&h[0..2], 16).unwrap_or(0x5B);
    let g = u8::from_str_radix(&h[2..4], 16).unwrap_or(0x7C);
    let b = u8::from_str_radix(&h[4..6], 16).unwrap_or(0xFA);
    slint::Color::from_argb_encoded(0xFF000000 | ((r as u32) << 16) | ((g as u32) << 8) | b as u32)
}

fn avatar_for(title: &str, url: &str) -> (String, slint::Color) {
    // 优先识别主流网站：命中则用品牌色 + 品牌标识
    if let Some((mark, color_hex)) = site_brands::detect_site(url, title) {
        let mark = if mark.is_empty() {
            title.chars().next().unwrap_or('?').to_uppercase().to_string()
        } else {
            mark.to_string()
        };
        return (mark, parse_hex_color(color_hex));
    }
    // 未命中：首字母 + 稳定哈希色
    let letter = title.chars().next().unwrap_or('?').to_uppercase().to_string();
    let hash: usize = title.bytes().map(|b| b as usize).sum();
    let color = slint::Color::from_argb_encoded(0xFF000000 |AVATAR_COLORS[hash % AVATAR_COLORS.len()]);
    (letter, color)
}

fn password_strength(pw: &str) -> i32 {
    if pw.is_empty() { return 0; }
    let mut score = 0;
    if pw.len() >= 8 { score += 1; }
    if pw.len() >= 12 { score += 1; }
    if pw.chars().any(|c| c.is_ascii_uppercase()) && pw.chars().any(|c| c.is_ascii_lowercase()) { score += 1; }
    if pw.chars().any(|c| c.is_ascii_digit()) && pw.chars().any(|c| !c.is_ascii_alphanumeric()) { score += 1; }
    score.min(4)
}

fn to_ui(e: &VaultEntry) -> UiEntry {
    let (avatar, avatar_color) = avatar_for(&e.title, &e.url);
    UiEntry {
        id: e.id.clone().into(),
        title: e.title.clone().into(),
        username: e.username.clone().into(),
        password: e.password.clone().into(),
        url: e.url.clone().into(),
        notes: e.notes.clone().into(),
        avatar: avatar.into(),
        avatar_color,
        strength: password_strength(&e.password),
        sort_key: e.updated_at.min(i32::MAX as u64) as i32,
    }
}

fn empty_entry() -> UiEntry {
    UiEntry {
        id: "".into(), title: "".into(), username: "".into(), password: "".into(),
        url: "".into(), notes: "".into(), avatar: "".into(),
        avatar_color: slint::Color::from_argb_encoded(0xFF000000 |0x5B7CFA), strength: 0, sort_key: 0,
    }
}

fn from_ui(e: UiEntry) -> VaultEntry {
    VaultEntry {
        id: e.id.to_string(),
        title: e.title.to_string(),
        username: e.username.to_string(),
        password: e.password.to_string(),
        url: e.url.to_string(),
        notes: e.notes.to_string(),
        updated_at: 0,
    }
}

fn refresh(ui: &AppWindow, vault: &Vault) {
    let mut list: Vec<UiEntry> = vault.entries().iter().map(to_ui).collect();
    list.sort_by_key(|e| std::cmp::Reverse(e.sort_key));
    ui.set_total_count(list.len() as i32);
    ui.set_entries(as_model(list.clone()));
    ui.set_filtered_entries(as_model(list));
}

fn apply_filters(ui: &AppWindow, cached: &RefCell<Vec<UiEntry>>, query: &str, nav: &str) {
    let q = query.to_lowercase();
    let mut list = cached.borrow().clone();
    if !q.is_empty() {
        list.retain(|e| e.title.to_lowercase().contains(&q) || e.username.to_lowercase().contains(&q));
    }
    if nav == "recent" {
        list.sort_by_key(|e| std::cmp::Reverse(e.sort_key));
    }
    ui.set_filtered_entries(as_model(list));
}

fn copy_to_clipboard(text: &str) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    cb.set_text(text.to_string()).map_err(|e| e.to_string())
}

fn main() -> Result<(), slint::PlatformError> {
    let ui = AppWindow::new()?;
    let path = default_vault_path();
    ui.set_vault_exists(Vault::exists(&path));
    ui.set_status_message(format!("密码库位置: {}", path.display()).into());

    let vault: Rc<RefCell<Option<Vault>>> = Rc::new(RefCell::new(None));
    let last_active = Rc::new(Cell::new(Instant::now()));
    let cached: Rc<RefCell<Vec<UiEntry>>> = Rc::new(RefCell::new(Vec::new()));

    // 解锁
    {
        let ui_weak = ui.as_weak();
        let vault = vault.clone();
        let last_active = last_active.clone();
        let path = path.clone();
        ui.on_request_unlock(move |master| {
            last_active.set(Instant::now());
            let Some(ui) = ui_weak.upgrade() else { return };
            let master = master.to_string();
            match Vault::open(&path, &master) {
                Ok(v) => {
                    refresh(&ui, &v);
                    *vault.borrow_mut() = Some(v);
                    ui.set_error_text("".into());
                    ui.set_screen(1);
                }
                Err(e) => ui.set_error_text(format!("{e}").into()),
            }
        });
    }

    // 创建
    {
        let ui_weak = ui.as_weak();
        let vault = vault.clone();
        let last_active = last_active.clone();
        let path = path.clone();
        ui.on_request_create(move |master| {
            last_active.set(Instant::now());
            let Some(ui) = ui_weak.upgrade() else { return };
            let master = master.to_string();
            if master != ui.get_confirm_input().to_string() {
                ui.set_error_text("两次输入的主密码不一致".into());
                return;
            }
            match Vault::create(&path, &master) {
                Ok(v) => {
                    refresh(&ui, &v);
                    *vault.borrow_mut() = Some(v);
                    ui.set_error_text("".into());
                    ui.set_vault_exists(true);
                    ui.set_screen(1);
                }
                Err(e) => ui.set_error_text(format!("{e}").into()),
            }
        });
    }

    // 选中条目
    {
        let ui_weak = ui.as_weak();
        let vault = vault.clone();
        let last_active = last_active.clone();
        ui.on_request_select(move |id| {
            last_active.set(Instant::now());
            let Some(ui) = ui_weak.upgrade() else { return };
            let guard = vault.borrow();
            if let Some(v) = guard.as_ref() {
                if let Some(e) = v.find(&id.to_string()) {
                    ui.set_editing(to_ui(e));
                    ui.set_show_password(false);
                    ui.set_error_text("".into());
                }
            }
        });
    }

    // 保存
    {
        let ui_weak = ui.as_weak();
        let vault = vault.clone();
        let last_active = last_active.clone();
        ui.on_request_save(move |entry| {
            last_active.set(Instant::now());
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut e = from_ui(entry);
            if e.title.trim().is_empty() {
                ui.set_error_text("标题不能为空".into());
                return;
            }
            let mut guard = vault.borrow_mut();
            let Some(v) = guard.as_mut() else { return };
            let is_new = e.id.is_empty();
            let result = if is_new {
                v.add(vault_core::VaultEntry::new(
                    e.title.clone(), e.username.clone(), e.password.clone(),
                ))
            } else {
                // 保留原始 id 与创建时间语义；updated_at 由 core 更新。
                e.updated_at = v.find(&e.id).map(|x| x.updated_at).unwrap_or(0);
                v.update(e)
            };
            match result {
                Ok(()) => {
                    refresh(&ui, v);
                    if is_new {
                        if let Some(last) = v.entries().last() {
                            ui.set_editing(to_ui(last));
                        }
                    }
                    ui.set_error_text("".into());
                    ui.set_status_message("已保存到本地加密文件".into());
                }
                Err(err) => ui.set_error_text(format!("{err}").into()),
            }
        });
    }

    // 删除
    {
        let ui_weak = ui.as_weak();
        let vault = vault.clone();
        let last_active = last_active.clone();
        ui.on_request_delete(move |id| {
            last_active.set(Instant::now());
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut guard = vault.borrow_mut();
            let Some(v) = guard.as_mut() else { return };
            match v.remove(&id.to_string()) {
                Ok(()) => {
                    refresh(&ui, v);
                    ui.set_editing(empty_entry());
                    ui.set_error_text("".into());
                    ui.set_status_message("已删除".into());
                }
                Err(err) => ui.set_error_text(format!("{err}").into()),
            }
        });
    }

    // 生成密码
    {
        let ui_weak = ui.as_weak();
        let last_active = last_active.clone();
        ui.on_request_generate(move || {
            last_active.set(Instant::now());
            let Some(ui) = ui_weak.upgrade() else { return };
            let len = ui.get_generated_length().max(4) as usize;
            let pw = generate_password(PasswordOptions { length: len, ..Default::default() });
            let mut e = ui.get_editing();
            e.password = pw.clone().into();
            e.strength = password_strength(&pw);
            ui.set_editing(e);
            ui.set_show_password(true);
            ui.set_status_message("已生成新密码，记得点击保存".into());
        });
    }

    // 复制密码
    {
        let ui_weak = ui.as_weak();
        let last_active = last_active.clone();
        ui.on_request_copy(move |text| {
            last_active.set(Instant::now());
            let Some(ui) = ui_weak.upgrade() else { return };
            match copy_to_clipboard(&text.to_string()) {
                Ok(()) => ui.set_status_message("已复制到剪贴板".into()),
                Err(e) => ui.set_error_text(format!("复制失败: {e}").into()),
            }
        });
    }

    // 搜索过滤
    {
        let ui_weak = ui.as_weak();
        let last_active = last_active.clone();
        let cached = cached.clone();
        ui.on_request_search(move |query| {
            last_active.set(Instant::now());
            let Some(ui) = ui_weak.upgrade() else { return };
            let query = query.to_string();
            let nav = ui.get_nav_mode().to_string();
            apply_filters(&ui, &cached, &query, &nav);
        });
    }

    // 侧栏导航过滤
    {
        let ui_weak = ui.as_weak();
        let last_active = last_active.clone();
        let cached = cached.clone();
        ui.on_request_nav(move |nav| {
            last_active.set(Instant::now());
            let Some(ui) = ui_weak.upgrade() else { return };
            let query = ui.get_search_query().to_string();
            apply_filters(&ui, &cached, &query, &nav.to_string());
        });
    }

    // 导入 CSV（浏览器导出）
    {
        let ui_weak = ui.as_weak();
        let vault = vault.clone();
        let last_active = last_active.clone();
        ui.on_request_import(move || {
            last_active.set(Instant::now());
            let Some(ui) = ui_weak.upgrade() else { return };
            #[cfg(windows)]
            {
                let chosen = match file_dialog::open_csv_file() {
                    Ok(p) => p,
                    Err(e) => { ui.set_error_text(format!("无法打开文件对话框: {e}").into()); return; }
                };
                let Some(path) = chosen else { return }; // 用户取消
                let text = match std::fs::read_to_string(&path) {
                    Ok(t) => t,
                    Err(e) => { ui.set_error_text(format!("读取文件失败: {e}").into()); return; }
                };
                let mut guard = vault.borrow_mut();
                let Some(v) = guard.as_mut() else { return };
                let (added, dup, errors) = v.import_csv(&text);
                refresh(&ui, v);
                ui.set_error_text("".into());
                let mut msg = format!("已导入 {added} 条，跳过重复 {dup} 条");
                if !errors.is_empty() { msg.push_str(&format!("；提示: {}", errors.join("; "))); }
                ui.set_status_message(msg.into());
            }
            #[cfg(not(windows))]
            {
                ui.set_error_text("CSV 导入目前仅支持 Windows 桌面版".into());
            }
        });
    }

    // 导出加密库：把本机 vault.json 复制到用户指定位置，给手机导入
    {
        let ui_weak = ui.as_weak();
        let vault_path = path.clone();
        let last_active = last_active.clone();
        ui.on_request_export_vault(move || {
            last_active.set(Instant::now());
            let Some(ui) = ui_weak.upgrade() else { return };
            #[cfg(windows)]
            {
                let chosen = match file_dialog::save_vault_file() {
                    Ok(p) => p,
                    Err(e) => { ui.set_error_text(format!("无法打开文件对话框: {e}").into()); return; }
                };
                let Some(target) = chosen else { return };
                match std::fs::copy(&vault_path, &target) {
                    Ok(_) => ui.set_status_message(format!("已导出到 {}", target.to_string_lossy()).into()),
                    Err(e) => ui.set_error_text(format!("导出失败: {e}").into()),
                }
            }
            #[cfg(not(windows))]
            {
                ui.set_error_text("导出加密库目前仅支持 Windows 桌面版".into());
            }
        });
    }

    // 导入手机导出的加密库：输入那份库的主密码，按更新时间合并
    {
        let ui_weak = ui.as_weak();
        let vault = vault.clone();
        let last_active = last_active.clone();
        ui.on_request_import_vault(move |master| {
            last_active.set(Instant::now());
            let Some(ui) = ui_weak.upgrade() else { return };
            #[cfg(windows)]
            {
                let chosen = match file_dialog::open_vault_file() {
                    Ok(p) => p,
                    Err(e) => { ui.set_error_text(format!("无法打开文件对话框: {e}").into()); return; }
                };
                let Some(path) = chosen else { return };
                let text = match std::fs::read_to_string(&path) {
                    Ok(t) => t,
                    Err(e) => { ui.set_error_text(format!("读取文件失败: {e}").into()); return; }
                };
                let master = master.to_string();
                let mut guard = vault.borrow_mut();
                let Some(v) = guard.as_mut() else { return };
                match v.merge_vault_json(&master, &text) {
                    Ok((added, updated, skipped)) => {
                        refresh(&ui, v);
                        ui.set_error_text("".into());
                        ui.set_status_message(
                            format!("同步完成：新增 {added}，更新 {updated}，跳过 {skipped}").into()
                        );
                    }
                    Err(e) => ui.set_error_text(format!("导入失败: {e}").into()),
                }
            }
            #[cfg(not(windows))]
            {
                ui.set_error_text("导入加密库目前仅支持 Windows 桌面版".into());
            }
        });
    }

    // 手动锁定：清内存、清界面
    {
        let ui_weak = ui.as_weak();
        let vault = vault.clone();
        let cached = cached.clone();
        ui.on_request_lock(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            if let Some(v) = vault.borrow_mut().as_mut() {
                v.lock();
            }
            *vault.borrow_mut() = None;
            cached.borrow_mut().clear();
            ui.set_entries(as_model(Vec::new()));
            ui.set_filtered_entries(as_model(Vec::new()));
            ui.set_editing(empty_entry());
            ui.set_master_input("".into());
            ui.set_confirm_input("".into());
            ui.set_error_text("".into());
            ui.set_status_message("已锁定，密钥已从内存清除".into());
            ui.set_screen(0);
        });
    }

    // 同步缓存（每次刷新后需要，简单起见在 save/unlock 处手写一次）
    // 用一个定时器定期把 entries 同步到 cached，同时实现自动锁定。
    {
        let ui_weak = ui.as_weak();
        let last_active = last_active.clone();
        let cached = cached.clone();
        let timer = slint::Timer::default();
        timer.start(
            slint::TimerMode::Repeated,
            Duration::from_secs(5),
            move || {
                let Some(ui) = ui_weak.upgrade() else { return };
                if ui.get_screen() == 1 {
                    *cached.borrow_mut() = ui.get_entries().iter().collect();
                }
                if last_active.get().elapsed() >= AUTO_LOCK && ui.get_screen() == 1 {
                    ui.invoke_request_lock();
                }
            },
        );
        // timer 必须存活到程序结束
        std::mem::forget(timer);
    }

    ui.run()
}
