// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // 找码子进程（M22 规则 13）：Windows 的 rqrr 在本程序的子进程里跑。必须最先判断，
    // 不初始化单实例、托盘、热键、日志与数据库，解完就退出
    #[cfg(windows)]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|a| a == xpaste_platform::QR_CHILD_ARG)
    {
        std::process::exit(xpaste_platform::qr_child_main());
    }
    // 文字识别子进程（M22 规则 16）：系统清理缓存后本进程的 Vision 识别失效时，改由本程序的子进程识别。
    // 同样必须最先判断，不初始化单实例、托盘、热键、日志与数据库，识别完就退出
    #[cfg(target_os = "macos")]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|a| a == xpaste_platform::OCR_CHILD_ARG)
    {
        std::process::exit(xpaste_platform::ocr_child_main());
    }
    xpaste_lib::run()
}
