# -*- coding: utf-8 -*-
"""
一键导入密码簿 → LocalVault
- 读取加密的 Excel 密码簿（默认 密码簿.xlsx，密码 112218）
- 也支持 Edge/Chrome 导出的 CSV
- 用主密码加密写入 LocalVault 的 vault.json
- 全程本地处理，零联网
"""
import io
import os
import csv
import json
import time
import secrets
import tkinter as tk
from tkinter import filedialog, messagebox

try:
    import msoffcrypto
    import openpyxl
    import argon2
    from argon2.low_level import hash_secret_raw, Type
    from cryptography.hazmat.primitives.ciphers.aead import AESGCM
except ImportError as e:
    tk.Tk().withdraw()
    messagebox.showerror("缺少依赖", f"缺少库: {e}\n请先安装 msoffcrypto-tool openpyxl argon2-cffi cryptography")
    raise SystemExit(1)

# 与 Rust vault-core 完全一致的参数
MEMORY_COST = 64 * 1024  # KiB
TIME_COST = 3
PARALLELISM = 4
KEY_LEN = 32
SALT_LEN = 16
NONCE_LEN = 12
FILE_VERSION = 1

DEFAULT_XLSX = ""       # 留空则运行时用文件浏览选择；可填你的密码簿路径
DEFAULT_XLSX_PW = ""    # Excel 打开密码，运行时填写（不要提交到公开仓库）
DEFAULT_VAULT = os.path.join(os.environ.get("LOCALAPPDATA", "."), "local-vault", "vault.json")


def derive_key(master: str, salt: bytes) -> bytes:
    return hash_secret_raw(
        secret=master.encode("utf-8"),
        salt=salt,
        time_cost=TIME_COST,
        memory_cost=MEMORY_COST,
        parallelism=PARALLELISM,
        hash_len=KEY_LEN,
        type=Type.ID,
    )


def now_secs() -> int:
    return int(time.time())


def random_id() -> str:
    return secrets.token_hex(16)


def load_vault(path: str, master: str):
    """返回 (entries, salt)。主密码错误抛异常；文件不存在返回空库。"""
    if not os.path.isfile(path):
        return [], secrets.token_bytes(SALT_LEN)
    with open(path, "rb") as f:
        file = json.load(f)
    if file.get("version") != FILE_VERSION:
        raise ValueError("密码库版本不受支持")
    salt = bytes(file["salt"])
    nonce = bytes(file["nonce"])
    ciphertext = bytes(file["ciphertext"])
    if len(salt) != SALT_LEN or len(nonce) != NONCE_LEN:
        raise ValueError("密码库文件损坏")
    key = derive_key(master, salt)
    plaintext = AESGCM(key).decrypt(nonce, ciphertext, None)
    data = json.loads(plaintext)
    return data["entries"], salt


def save_vault(path: str, master: str, entries: list, salt: bytes):
    key = derive_key(master, salt)
    nonce = secrets.token_bytes(NONCE_LEN)
    plaintext = json.dumps(
        {"version": FILE_VERSION, "entries": entries}, ensure_ascii=False
    ).encode("utf-8")
    ciphertext = AESGCM(key).encrypt(nonce, plaintext, None)
    file = {
        "version": FILE_VERSION,
        "salt": list(salt),
        "nonce": list(nonce),
        "ciphertext": list(ciphertext),
    }
    os.makedirs(os.path.dirname(path) or ".", exist_ok=True)
    tmp = path + ".vault.tmp"
    with open(tmp, "wb") as f:
        f.write(json.dumps(file).encode("utf-8"))
        f.flush()
        os.fsync(f.fileno())
    os.replace(tmp, path)


def read_excel(path: str, password: str):
    """读取加密 Excel，返回 [(title, url, username, password)]。"""
    with open(path, "rb") as f:
        of = msoffcrypto.OfficeFile(f)
        of.load_key(password=password)
        buf = io.BytesIO()
        of.decrypt(buf)
    buf.seek(0)
    ws = openpyxl.load_workbook(buf, data_only=True).active
    rows = list(ws.iter_rows(values_only=True))
    out = []
    for r in rows[2:]:  # 跳过标题行与列名行
        vals = [("" if v is None else str(v).strip()) for v in r] + [""] * 6
        seq, site, urlname, url, user, pw = vals[0], vals[1], vals[2], vals[3], vals[4], vals[5]
        if not pw:
            continue
        title = site if site and site != "/" else (urlname if urlname and urlname != "/" else "账号" + seq)
        out.append((title, url, user, pw))
    return out


def read_csv(path: str):
    out = []
    with open(path, "r", encoding="utf-8-sig", newline="") as f:
        for row in csv.reader(f):
            if len(row) < 4 or not row[3].strip():
                continue
            out.append((row[0].strip(), row[1].strip(), row[2].strip(), row[3].strip()))
    return out


def do_import():
    xlsx_path = entry_xlsx.get().strip() or DEFAULT_XLSX
    xlsx_pw = entry_pw.get()
    vault_path = entry_vault.get().strip() or DEFAULT_VAULT
    master = entry_master.get()

    if not master:
        messagebox.showerror("错误", "请输入密码库主密码")
        return
    if len(master) < 8:
        messagebox.showerror("错误", "主密码至少需要 8 个字符")
        return

    btn_import.config(state=tk.DISABLED, text="正在导入…")
    root.update()

    try:
        # 1. 读取数据
        if xlsx_path.lower().endswith(".csv"):
            rows = read_csv(xlsx_path)
        else:
            rows = read_excel(xlsx_path, xlsx_pw)
        if not rows:
            messagebox.showwarning("提示", "没有读取到任何密码条目")
            return

        # 2. 打开/新建密码库
        entries, salt = load_vault(vault_path, master)

        # 3. 去重导入（按 username+password）
        seen = {(e.get("username", ""), e.get("password", "")) for e in entries}
        added = 0
        for title, url, user, pw in rows:
            key = (user, pw)
            if key in seen:
                continue
            entries.append({
                "id": random_id(),
                "title": title,
                "username": user,
                "password": pw,
                "url": url,
                "notes": "",
                "updated_at": now_secs(),
            })
            seen.add(key)
            added += 1

        # 4. 加密写回
        save_vault(vault_path, master, entries, salt)

        # 5. 清空主密码输入框
        entry_master.delete(0, tk.END)
        messagebox.showinfo(
            "导入完成",
            f"成功导入 {added} 条密码（跳过重复 {len(rows) - added} 条）\n\n"
            f"密码库: {vault_path}\n当前共 {len(entries)} 条，已加密保存。",
        )
    except Exception as e:
        messagebox.showerror("导入失败", str(e))
    finally:
        btn_import.config(state=tk.NORMAL, text="一键导入")


def pick_xlsx():
    p = filedialog.askopenfilename(
        title="选择密码簿（Excel 或 CSV）",
        filetypes=[("密码文件", "*.xlsx *.xls *.csv"), ("所有文件", "*.*")],
    )
    if p:
        entry_xlsx.delete(0, tk.END)
        entry_xlsx.insert(0, p)


def pick_vault():
    p = filedialog.askopenfilename(title="选择密码库 vault.json", filetypes=[("JSON", "*.json")])
    if p:
        entry_vault.delete(0, tk.END)
        entry_vault.insert(0, p)


root = tk.Tk()
root.title("一键导入密码簿 → LocalVault")
root.geometry("560x400")
root.resizable(False, False)

tk.Label(root, text="一键导入密码簿", font=("Microsoft YaHei", 16, "bold")).pack(pady=(18, 4))
tk.Label(root, text="本地处理 · 零联网 · 数据仅写入你的密码库", fg="#666").pack()

frm = tk.Frame(root, padx=24, pady=12)
frm.pack(fill=tk.BOTH, expand=True)


def row(label, widget_factory, default=""):
    f = tk.Frame(frm)
    f.pack(fill=tk.X, pady=6)
    tk.Label(f, text=label, width=12, anchor="w").pack(side=tk.LEFT)
    w = widget_factory(f)
    w.pack(side=tk.LEFT, fill=tk.X, expand=True)
    if default:
        w.insert(0, default)
    return w


entry_xlsx = row("密码簿文件:", lambda p: tk.Entry(p, width=42), DEFAULT_XLSX)
tk.Button(frm, text="浏览…", command=pick_xlsx).pack(anchor="e", pady=(0, 4))
entry_pw = row("Excel 密码:", lambda p: tk.Entry(p, show="*", width=42), DEFAULT_XLSX_PW)
entry_vault = row("密码库文件:", lambda p: tk.Entry(p, width=42), DEFAULT_VAULT)
tk.Button(frm, text="浏览…", command=pick_vault).pack(anchor="e", pady=(0, 4))
entry_master = row("主密码:", lambda p: tk.Entry(p, show="*", width=42))

btn_import = tk.Button(root, text="一键导入", command=do_import, bg="#5B6EF5", fg="white",
                       font=("Microsoft YaHei", 11, "bold"), height=2)
btn_import.pack(fill=tk.X, padx=24, pady=8)
tk.Label(root, text="提示: 主密码是你解锁 LocalVault 的密码，不是 Excel 密码", fg="#999",
         font=("Microsoft YaHei", 9)).pack()

root.mainloop()
