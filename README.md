# Local Vault — 纯本地离线密码库

一个**运行时零网络请求**的密码管理器：Rust 核心负责加密与存储，Slint 负责界面，一套代码可跨 Windows / macOS / Linux / Android / iOS。

## 特性

- 主密码解锁，主密码本身**永不写入磁盘**
- Argon2id（64 MiB / 3 轮 / 4 并行）派生 32 字节密钥
- AES-256-GCM 加密整个密码库，随机盐 + 每次保存随机 nonce
- 原子写入（临时文件 + 重命名），避免崩溃导致文件损坏
- 5 分钟无操作自动锁定，锁定后清除内存中的密钥和明文条目
- 本地 CSPRNG 生成强密码（保证每类字符至少一个）
- 一键复制密码到剪贴板
- **一键导入**：支持 Edge / Chrome 导出的 CSV 密码文件（桌面端、手机端），以及加密的 Excel 密码簿（桌面端一键工具）
- 标题/用户名搜索，侧栏「最近添加」排序
- 密码强度实时指示器（4 段）
- **网站 logo 自动识别**：导入密码后按网址自动匹配 51 个主流网站（139邮箱、QQ、微信、GitHub、淘宝、京东、Gmail、网易等），头像显示品牌官方图标/品牌色，未命中回退首字母；图标数据来自开源库 Simple Icons（CC0），**全部离线内置、运行时零联网**
- 三栏式现代深色界面：蓝紫渐变品牌、统一搜索栏、卡片式条目、语义化密码强度条、分区标签、本地加密状态胶囊；设计语言参考 Bitwarden（2025 改版）、KeePassXC、Padloc、Keyguard 等 GitHub 高星同类项目
- **窗口可自由缩放**：三栏采用弹性布局，随窗口宽度按比例自动分配；最小尺寸 900×620，可任意放大到全屏。原生控件使用 Slint 官方 Fluent Dark 样式
- **统一 Design Token**：颜色/圆角/间距集中在 `Theme` 全局单例管理（借鉴 slintcn / shadcn 的 token 体系），按钮、输入框、卡片、导航项风格一致，交互带 hover 反馈
- 全部数据只存本地文件，代码中没有任何网络调用
- 附赠主密码找回工具（命令行版 + 图形版），只读验证候选密码，不破解、不联网

## 目录结构

```
local-vault/
├── crates/
│   ├── vault-core/     # 纯逻辑：加密、存储、密码生成（无 UI、无网络依赖）
│   ├── vault-ui/       # Slint 界面 + 桌面入口
│   ├── vault-wasm/     # WASM 绑定，供手机端 WebView 调用
│   └── pw-check-gui/   # 图形版主密码验证器（只读）
├── mobile/             # Android 手机端（Capacitor + Rust/WASM 核心）
│   ├── www/            # 响应式手机界面
│   └── android/        # Android 工程
├── branding/           # 品牌图标（蓝紫渐变盾牌）
│   ├── LocalVault图标.png
│   └── LocalVault.ico
# 说明：桌面/安卓启动图标为原创生成；手机网页内的 logo 采用 Lucide 开源图标库
# （https://lucide.dev，ISC 协议）的 shield 盾牌 + 钥匙孔，内联 SVG 离线可用
├── LocalVault.exe      # 主程序（Windows 桌面版）
├── LocalVault-手机.apk # Android 手机端安装包
├── 一键导入密码簿.bat  # 加密 Excel 密码簿一键导入（双击运行）
├── 一键导入密码簿.pyw  # 导入工具主程序
├── CheckMasterPassword.exe  # 命令行版密码验证器
├── 找回密码-图形版.exe      # 图形版密码验证器
├── 手机端说明.md
├── 找回密码说明.md
├── .cargo/config.toml  # 离线构建配置（vendor 源）
├── BUILD.md            # 构建与跨端说明
└── README.md
```

> 依赖未随仓库分发（含 2.7 万个文件）。想从源码离线构建，先联网执行一次
> `cargo vendor`，详情见 [BUILD.md](BUILD.md)。仓库已附带可直接运行的成品。

## 默认存储位置

| 平台 | 路径 |
|---|---|
| Windows | `%LOCALAPPDATA%\local-vault\vault.json` |
| macOS | `~/Library/Application Support/local-vault/vault.json` |
| Linux | `$XDG_DATA_HOME/local-vault/vault.json`（默认 `~/.local/share`） |

## 一键导入密码

### 从浏览器导出（Edge / Chrome）
1. 在浏览器设置里导出密码，得到 `passwords.csv`
2. **桌面版**：打开密码库 → 左侧「导入 CSV」→ 选择该文件
3. **手机版**：打开密码库 → 顶栏 ⇩ 图标 → 选择该文件
4. 自动跳过重复项（按 用户名+密码 判定），导入后立即加密保存

### 从加密的 Excel 密码簿（桌面版）
双击 `一键导入密码簿.bat`，填入：
- 密码簿文件（默认指向桌面的 `密码簿.xlsx`，也支持 CSV）
- Excel 打开密码
- 密码库主密码（你解锁 LocalVault 用的那个）

点「一键导入」即可。全程本地处理，零联网。
> 依赖：需要 Python 及 `msoffcrypto-tool / openpyxl / argon2-cffi / cryptography`。

## 手机 ↔ 电脑离线同步（不联网）

两端使用完全相同的加密格式，可以用文件互相同步：

1. **电脑导出**：打开密码库 → 左侧「离线同步」→「导出文件」→ 保存 `vault.json`，传到手机（数据线 / 文件传输助手都行）
2. **手机导入**：打开 App → 顶栏 ↻ 同步 → 输入**那份库的主密码** →「导入并合并」→ 选择 `vault.json`
3. **手机导出**：顶栏 ↻ 同步 →「导出加密库文件」（网络不方便时可用「复制密文」），传回电脑
4. **电脑导入**：左侧「离线同步」→「导入并合并」→ 输入手机库的主密码 → 选择文件

合并规则：按条目 ID 匹配；同 ID 取 `updated_at` 更新的一方；同「用户名+密码」视为同一条，避免重复。导入不会删除本地已有条目。整个流程零网络请求，APK 也没有 INTERNET 权限。

## 安全边界（请务必理解）

1. **主密码忘了无法找回**。没有后门、没有重置接口。
2. 密码库文件是加密的，但**文件本身不隐藏**。任何能读到你用户目录的程序都能拿到密文，破解难度取决于主密码强度。
3. 自动锁定只清除进程内存，无法防御键盘记录器或系统级恶意软件。
4. 复制到剪贴板后，剪贴板内容由操作系统管理，其他程序可能读取。
5. 建议定期手动备份 `vault.json` 到加密U盘或可信位置。同步只通过用户手动传递文件完成，本 App 不会自动上传到任何云端。

## 构建

见 [BUILD.md](BUILD.md)。
