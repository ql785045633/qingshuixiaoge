//! 导出 PDF：先用 Rust 生成 DOCX，再调本机 Word（COM）更新目录域并导出带书签 PDF。
//! Word 没装时给出明确提示，不静默失败。

use crate::docx::{DocModel, StylePreset};
use tauri_plugin_dialog::DialogExt;

const PS_SCRIPT: &str = r#"param([string]$Src,[string]$Dst)
$ErrorActionPreference = 'Stop'
$w = New-Object -ComObject Word.Application
$w.Visible = $false
$w.DisplayAlerts = 0
try {
    $doc = $w.Documents.Open($Src, $false, $true)
    $doc.Fields.Update() | Out-Null
    foreach ($toc in $doc.TablesOfContents) { $toc.Update() }
    $doc.Repaginate()
    $doc.ExportAsFixedFormat($Dst, 17, $false, 0, 0, 1, 1, 0, $true, $true, 1, $true, $false, $false)
    $doc.Close(0)
} finally {
    $w.Quit()
}
"#;

fn sanitize(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => c,
        })
        .collect()
}

#[tauri::command]
pub async fn export_pdf(
    app: tauri::AppHandle,
    model: DocModel,
    style: StylePreset,
) -> Result<Option<String>, String> {
    crate::docx::validate_meta(&model)?;
    let bytes = crate::docx::build_docx(&model, &style)?;
    let stem = sanitize(&format!(
        "{} {} v{}",
        model.meta.doc_no.trim(),
        model.meta.title.trim(),
        model.meta.version.trim()
    ));
    let Some(pdf_path) = app
        .dialog()
        .file()
        .add_filter("PDF 文档", &["pdf"])
        .set_file_name(&format!("{stem}.pdf"))
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let pdf_path = pdf_path.into_path().map_err(|e| e.to_string())?;

    // 每次导出用独立临时目录，用完即删，受控文件内容不留在临时目录
    let uniq = format!(
        "quanding_docgen_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    );
    let tmp = std::env::temp_dir().join(uniq);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let cleanup = |tmp: &std::path::Path| {
        let _ = std::fs::remove_dir_all(tmp);
    };
    let src = tmp.join(format!("{stem}.docx"));
    let script = tmp.join("topdf.ps1");
    if let Err(e) = crate::library::atomic_write(&src, &bytes) {
        cleanup(&tmp);
        return Err(format!("写入临时 DOCX 失败：{e}"));
    }
    if let Err(e) = crate::library::atomic_write(&script, PS_SCRIPT.as_bytes()) {
        cleanup(&tmp);
        return Err(format!("写入导出脚本失败：{e}"));
    }

    let out = run_powershell(&script, &src, &pdf_path);
    cleanup(&tmp);
    let out = out?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let msg = if err.contains("ComObject") || err.contains("Word.Application") {
            "本机没有可用的 Microsoft Word，无法导出 PDF；可以先「生成 DOCX」再用 WPS/Word 另存 PDF".to_string()
        } else {
            format!("Word 导出失败：{}", err.chars().take(600).collect::<String>())
        };
        return Err(msg);
    }
    if std::fs::metadata(&pdf_path).map(|m| m.len()).unwrap_or(0) == 0 {
        return Err("Word 已返回，但没有生成 PDF 文件".to_string());
    }
    Ok(Some(pdf_path.display().to_string()))
}


/// 调 PowerShell + Word COM，120 秒超时强杀，避免 Word 卡住时界面跟着卡死
fn run_powershell(
    script: &std::path::Path,
    src: &std::path::Path,
    dst: &std::path::Path,
) -> Result<std::process::Output, String> {
    let mut child = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            &script.display().to_string(),
            "-Src",
            &src.display().to_string(),
            "-Dst",
            &dst.display().to_string(),
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("调用 Word 失败：{e}（导出 PDF 需要本机安装 Microsoft Word）"))?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                return child
                    .wait_with_output()
                    .map_err(|e| format!("Word 导出失败：{e}"));
            }
            Ok(None) => {
                if std::time::Instant::now() > deadline {
                    let _ = child.kill();
                    return Err("Word 导出超时（120 秒），请确认 Word 没有弹出对话框后重试".to_string());
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            Err(e) => return Err(format!("Word 导出失败：{e}")),
        }
    }
}
