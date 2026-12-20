use std::path::Path;
use tauri::ipc::Response;

/// 后端自检：前端状态栏显示，确认 Rust 后端已连接。
#[tauri::command]
fn backend_info() -> String {
    format!(
        "quanding-cad-preview v{} / {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS
    )
}

/// 按真实路径读取 CAD 文件字节。
/// 用 ipc::Response 返回原始字节，避免 Vec<u8> 走 JSON 数组导致大文件膨胀。
#[tauri::command]
fn read_file_bytes(path: String) -> Result<Response, String> {
    let ext = Path::new(&path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !matches!(ext.as_str(), "stp" | "step" | "igs" | "iges" | "dwg" | "dxf") {
        return Err(format!("不支持的格式：.{ext}（支持 STP / STEP / IGES / DWG / DXF）"));
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("读取文件失败：{e}"))?;
    Ok(Response::new(bytes))
}

/// 保存 DWG 转换得到的 DXF 到用户选择的位置。
#[tauri::command]
fn save_file_bytes(path: String, contents: Vec<u8>) -> Result<(), String> {
    std::fs::write(&path, contents).map_err(|e| format!("保存文件失败：{e}"))
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            backend_info,
            read_file_bytes,
            save_file_bytes
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
