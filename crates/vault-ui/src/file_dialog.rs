//! Windows 原生「打开文件」对话框，零网络、无第三方 UI 依赖。
//! 使用 comdlg32 的 GetOpenFileNameW。

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, GetSaveFileNameW, OPENFILENAMEW, OFN_EXPLORER, OFN_FILEMUSTEXIST,
    OFN_HIDEREADONLY, OFN_OVERWRITEPROMPT,
};

/// 打开文件选择对话框，返回选中的路径（UTF-16 → OsString）。
/// 用户取消返回 Ok(None)。
pub fn open_csv_file() -> Result<Option<OsString>, String> {
    // 宽字符过滤器与标题
    let mut filter: Vec<u16> = "CSV 文件 (*.csv)\0*.csv\0所有文件 (*.*)\0*.*\0\0"
        .encode_utf16().collect();
    let mut title: Vec<u16> = "选择浏览器导出的密码 CSV\0".encode_utf16().collect();
    let mut file: Vec<u16> = vec![0u16; 4096];

    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = 0 as HWND;
    ofn.lpstrFilter = filter.as_mut_ptr();
    ofn.lpstrFile = file.as_mut_ptr();
    ofn.nMaxFile = file.len() as u32;
    ofn.lpstrTitle = title.as_mut_ptr();
    ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_HIDEREADONLY;

    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return Ok(None);
    }
    let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    Ok(Some(OsString::from_wide(&file[..len])))
}

/// 选择手机导出的加密库文件（.json）。
pub fn open_vault_file() -> Result<Option<OsString>, String> {
    let mut filter: Vec<u16> = "JSON 密码库 (*.json)\0*.json\0所有文件 (*.*)\0*.*\0\0"
        .encode_utf16().collect();
    let mut title: Vec<u16> = "选择手机导出的加密库\0".encode_utf16().collect();
    let mut file: Vec<u16> = vec![0u16; 4096];

    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = 0 as HWND;
    ofn.lpstrFilter = filter.as_mut_ptr();
    ofn.lpstrFile = file.as_mut_ptr();
    ofn.nMaxFile = file.len() as u32;
    ofn.lpstrTitle = title.as_mut_ptr();
    ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_HIDEREADONLY;

    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return Ok(None);
    }
    let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    Ok(Some(OsString::from_wide(&file[..len])))
}

/// 另存加密库文件对话框（默认文件名 vault.json，覆盖前确认）。
/// 用户取消返回 Ok(None)。
pub fn save_vault_file() -> Result<Option<OsString>, String> {
    let mut filter: Vec<u16> = "JSON 密码库 (*.json)\0*.json\0所有文件 (*.*)\0*.*\0\0"
        .encode_utf16().collect();
    let mut title: Vec<u16> = "导出加密密码库\0".encode_utf16().collect();
    let mut file: Vec<u16> = "vault.json\0".encode_utf16().collect();
    file.resize(4096, 0u16);

    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = 0 as HWND;
    ofn.lpstrFilter = filter.as_mut_ptr();
    ofn.lpstrFile = file.as_mut_ptr();
    ofn.nMaxFile = file.len() as u32;
    ofn.lpstrTitle = title.as_mut_ptr();
    ofn.Flags = OFN_EXPLORER | OFN_HIDEREADONLY | OFN_OVERWRITEPROMPT;

    let ok = unsafe { GetSaveFileNameW(&mut ofn) };
    if ok == 0 {
        return Ok(None);
    }
    let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    Ok(Some(OsString::from_wide(&file[..len])))
}
