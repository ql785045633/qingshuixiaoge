// 发布版用 windows 子系统，双击不带黑色控制台窗口；
// --selftest 结果同时写入临时目录 qd_selftest.log，发布版也能查
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--selftest") {
        let result = quanding_docgen_lib::selftest();
        let log = std::env::temp_dir().join("qd_selftest.log");
        let text = match &result {
            Ok(()) => "selftest passed\n".to_string(),
            Err(e) => format!("selftest failed: {e}\n"),
        };
        let _ = std::fs::write(&log, text);
        if let Err(e) = result {
            eprintln!("selftest failed: {e}");
            std::process::exit(1);
        }
        return;
    }
    quanding_docgen_lib::run()
}
