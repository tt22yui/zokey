fn main() {
    // 图标是编进 PE 资源的：不声明这个依赖，改了 icons/icon.ico 之后 cargo 不会重跑
    // 构建脚本，生成的 resource.lib 还是旧的，exe 里的图标就一直停在上一版
    println!("cargo:rerun-if-changed=icons/icon.ico");
    tauri_build::build()
}
