# 构建说明

运行仓库里附带的成品**完全不需要联网**。从源码重新构建时，依赖通过 `cargo vendor` 落地到本地，**首次准备完成后，构建也不再需要联网**。

## 一次性准备（需联网一次）

1. 安装 rustup + Rust stable（Windows 上建议同时装 MSVC 与 GNU 两个 target）
2. 准备 mingw-w64，提供 `gcc` / `ld`（Windows GNU target 需要；MSVC target 用 Visual Studio 生成工具即可）
3. 在项目根目录执行 `cargo vendor`，把依赖源码复制到 `vendor/`
4. 按 `cargo vendor` 输出，把源配置写入 `.cargo/config.toml`（仓库已附带一份，指向 `vendor/`）
5. 手机端还需要 Android SDK / JDK 21 / Node.js + Capacitor

> 说明：仓库未随附 `vendor/`（2.7 万个文件）。使用成品无需此步；只有从源码重编译才需要执行上面的第 3–4 步。

## Windows 桌面版（离线构建）

```bash
# 先将 rustup 的 cargo 与 mingw-w64 的 bin 加入 PATH
export PATH="$HOME/.cargo/bin:$PATH"
# Windows GNU 工具链需要 gcc/ld；安装后把其 bin 目录加入 PATH

cd local-vault
cargo +stable-x86_64-pc-windows-gnu build --release --offline -p vault-ui
```

产物：`target/release/vault-ui.exe`（已实测生成，32 MB）

运行测试：

```bash
cargo +stable-x86_64-pc-windows-gnu test --offline -p vault-core
```

## Android

需要：Android SDK + NDK + `cargo-ndk`，以及 Java JDK。

1. 在 `crates/vault-ui/Cargo.toml` 把 slint 的 `backend-winit` 换成移动端 backend（保留 `compat-1-18`）：
   ```toml
   slint = { version = "1", default-features = false, features = ["compat-1-18", "backend-android-activity-06", "renderer-software"] }
   ```
2. 安装 cargo-ndk（需联网一次）：`cargo install cargo-ndk`
3. 编译 JNI 库：
   ```bash
   cargo ndk -t arm64-v8a -o android/app/src/main/jniLibs \
     build --release -p vault-ui --features slint/backend-android-activity-06
   ```
4. 用 Slint 官方 Android 模板作为 `android/` 外壳，把生成的 `.so` 放进去，用 Android Studio 打包。
5. `arboard` 剪贴板代码在 Android 上不可用，需要替换为 Android 剪贴板 API 的 JNI 桥接（目前桌面端可用）。

## iOS

需要 macOS + Xcode。Slint 提供 `backend-ios` feature，通过 `cargo build --target aarch64-apple-ios` 编译静态库，再在 Xcode 项目中桥接。此步骤无法在 Windows 上完成。

## 离线验证

断网后执行：

```bash
cargo +stable-x86_64-pc-windows-gnu build --release --offline -p vault-ui
```

若成功，说明 vendor 配置完整，构建过程零网络请求。本机已用此命令完成 release 构建验证。
