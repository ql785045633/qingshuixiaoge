mod docx;
mod xlsx;

use docx::{Block, DocModel, StylePreset};
use tauri_plugin_dialog::DialogExt;

#[tauri::command]
fn backend_info() -> String {
    format!(
        "quanding-docgen v{} / {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS
    )
}

fn sanitize_file_name(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => c,
        })
        .collect()
}

/// 生成 DOCX：Rust 手写 OOXML，封面/目录/页眉/页脚与文件信息自动同步。
/// 返回保存路径；用户取消时返回 None。
#[tauri::command]
async fn export_docx(
    app: tauri::AppHandle,
    model: DocModel,
    style: StylePreset,
) -> Result<Option<String>, String> {
    let bytes = docx::build_docx(&model, &style)?;
    let file_name = sanitize_file_name(&format!(
        "{} {} v{}.docx",
        model.meta.doc_no.trim(),
        model.meta.title.trim(),
        model.meta.version.trim()
    ));
    let Some(path) = app
        .dialog()
        .file()
        .add_filter("Word 文档", &["docx"])
        .set_file_name(&file_name)
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = path.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, &bytes).map_err(|e| format!("写入文件失败：{e}"))?;
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
async fn save_project(
    app: tauri::AppHandle,
    content: String,
    file_name: String,
) -> Result<Option<String>, String> {
    let Some(path) = app
        .dialog()
        .file()
        .add_filter("荃鼎程序文件项目", &["json"])
        .set_file_name(&sanitize_file_name(&file_name))
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = path.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, content).map_err(|e| format!("写入文件失败：{e}"))?;
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
async fn open_project(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let Some(path) = app
        .dialog()
        .file()
        .add_filter("荃鼎程序文件项目", &["json"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = path.into_path().map_err(|e| e.to_string())?;
    let content = std::fs::read_to_string(&path).map_err(|e| format!("读取文件失败：{e}"))?;
    Ok(Some(content))
}

/// 导入已有 DOCX：解析标题层级/正文/表格，回到生成器继续编辑再重新生成。
#[tauri::command]
async fn import_docx(app: tauri::AppHandle) -> Result<Option<DocModel>, String> {
    let Some(path) = app
        .dialog()
        .file()
        .add_filter("Word 文档", &["docx"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = path.into_path().map_err(|e| e.to_string())?;
    Ok(Some(docx::import_docx(&path)?))
}

/// 导出 Excel：纯 Rust 生成 xlsx，不依赖 Office/WPS
#[tauri::command]
async fn export_xlsx(app: tauri::AppHandle, block: Block) -> Result<Option<String>, String> {
    let bytes = xlsx::build_xlsx(&block)?;
    let name = sanitize_file_name(&format!("{}.xlsx",
        block.caption.clone().filter(|c| !c.trim().is_empty())
            .unwrap_or_else(|| block.sheet_name.clone().unwrap_or_else(|| "数据表".into()))));
    let Some(path) = app.dialog().file().add_filter("Excel 工作簿", &["xlsx"])
        .set_file_name(&name).blocking_save_file() else { return Ok(None); };
    let path = path.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, &bytes).map_err(|e| format!("写入文件失败：{e}"))?;
    Ok(Some(path.display().to_string()))
}

/// 导入 Excel：纯 Rust 解析 xlsx，不依赖 Office/WPS
#[tauri::command]
async fn import_xlsx(app: tauri::AppHandle) -> Result<Option<Block>, String> {
    let Some(path) = app.dialog().file().add_filter("Excel 工作簿", &["xlsx"])
        .blocking_pick_file() else { return Ok(None); };
    let path = path.into_path().map_err(|e| e.to_string())?;
    Ok(Some(xlsx::import_xlsx(&path)?))
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            backend_info,
            export_docx,
            save_project,
            open_project,
            import_docx,
            export_xlsx,
            import_xlsx
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
