fn main() {
    // 使用官方 Fluent Dark 组件样式，让 LineEdit/SpinBox/TextEdit/ScrollView
    // 等原生控件与应用的深色主题保持统一的现代风格。
    let config = slint_build::CompilerConfiguration::new()
        .with_style("fluent-dark".into());
    slint_build::compile_with_config("src/appwindow.slint", config)
        .expect("failed to compile Slint UI");
}
