use std::path::Path;

fn main() {
    println!("cargo::rustc-check-cfg=cfg(pro)");
    // 商店沙盒实验只编译免费实现，避免带入官网授权和试用逻辑。
    if cfg!(all(feature = "mas", not(feature = "mas-store"))) {
        return;
    }
    // 只监听存在的路径：监听不存在的路径会让 cargo 每次都重跑本脚本、重编下游
    if Path::new("../../pro/rust/mod.rs").exists() {
        println!("cargo::rustc-cfg=pro");
        println!("cargo::rerun-if-changed=../../pro/rust");
    } else if cfg!(feature = "mas-store") {
        panic!("mas-store 需要私有实现 pro/rust/mod.rs");
    } else if Path::new("../../pro").exists() {
        println!("cargo::rerun-if-changed=../../pro");
    } else {
        println!("cargo::rerun-if-changed=build.rs");
    }
}
