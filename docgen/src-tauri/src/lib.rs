mod clauses;
mod docx;
mod library;
mod pdf;
mod rules;
mod xlsx;

use docx::{Block, DocModel, StylePreset};
use rules::Report;
use tauri_plugin_dialog::DialogExt;

#[tauri::command]
fn backend_info() -> String {
    format!(
        "quanding-docgen v{} / {} / 规则引擎 R01~R09",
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
    docx::validate_meta(&model)?;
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
    library::atomic_write(&path, &bytes)?;
    Ok(Some(path.display().to_string()))
}

/// 规则体检：层级不跳级、七章体例、参考文件覆盖正文引用、表单一号一名等
#[tauri::command]
fn check_rules(model: DocModel) -> Report {
    rules::check(&model)
}

/// 一键修复：level / demote / space / forms / refs，返回「修复后的模型 + 修掉的条目数」
#[tauri::command]
fn autofix_doc(model: DocModel, fixes: Vec<String>) -> (DocModel, usize) {
    let mut m = model;
    let n = rules::autofix(&mut m, &fixes);
    (m, n)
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
    library::atomic_write(&path, content.as_bytes())?;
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
    library::atomic_write(&path, &bytes)?;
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

/// 无界面自检：跑一遍规则体检 → 一键修复 → 再体检 → 生成 DOCX，用于打包前验证引擎。
pub fn selftest() -> Result<(), String> {
    let sample = r#"{
      "meta": {"docNo":"QP-028","title":"检测设备与检验仪器管理程序","docType":"程序文件","version":"A0",
               "department":"品质部","effectiveDate":"2026-12-21","author":"张三","reviewer":"李四","approver":"王五",
               "company":"东莞市荃鼎医疗用品有限公司","companyEn":"Dongguan Quanding Medical Supplies Co., Ltd",
               "revisions":[{"version":"A0","date":"2026-12-21","content":"首次发布","author":"张三"}]},
      "styleId":"standard",
      "blocks":[
        {"id":"b1","kind":"h1","text":"1 目的"},
        {"id":"b2","kind":"p","text":"规范检测设备与检验仪器的采购、验收、校准、使用与维护，确保检测数据准确可靠。"},
        {"id":"b3","kind":"h1","text":"2 适用范围"},
        {"id":"b4","kind":"p","text":"适用于本公司所有检测设备与检验仪器的全过程管理。"},
        {"id":"b5","kind":"h1","text":"3 职责"},
        {"id":"b6","kind":"p","text":"品质部负责台账建立与校准计划；使用部门负责日常点检与保养；采购部负责设备采购。"},
        {"id":"b7","kind":"h1","text":"4 工作程序"},
        {"id":"b8","kind":"h2","text":"4.1 设备采购与验收"},
        {"id":"b9","kind":"p","text":"使用部门填写《设备申购单》报采购部；到货后由品质部按《设备验收规范》验收，验收合格登记入《检测仪器一览表》。"},
        {"id":"b10","kind":"h3","text":"4.1.1 验收判定"},
        {"id":"b11","kind":"p","text":"验收不合格的设备退回供应商，并记录于《设备验收异常记录表》。"},
        {"id":"b12","kind":"h3","text":"4.2.1 校准周期"},
        {"id":"b13","kind":"p","text":"校准周期一般不超过一年，关键设备不超过半年。"},
        {"id":"b14","kind":"h2","text":"4.3 期间核查"},
        {"id":"b15","kind":"p","text":"按《期间核查作业指导书》执行，核查记录按 QP-028FM001 表单填写。"},
        {"id":"b16","kind":"h1","text":"5 相关文件"},
        {"id":"b17","kind":"p","text":"《检测设备管理程序》（QP-030）"},
        {"id":"b18","kind":"h1","text":"6 使用表单"},
        {"id":"b19","kind":"table","caption":"QP-028FM001 设备一览表",
          "rows":[["序号","名称","编号","校准日期"],["1","卡尺","JC-001","2026-01-10"]]}
      ]
    }"#;
    let model: DocModel = serde_json::from_str(sample).map_err(|e| format!("样例外模型解析失败：{e}"))?;
    let r1 = rules::check(&model);
    println!("【体检·修复前】错误 {} / 警告 {} / 提示 {} / 评分 {}", r1.errors, r1.warns, r1.infos, r1.score);
    for i in &r1.issues {
        println!("  [{}] {} {}", i.rule, i.level, i.msg);
    }
    let mut fixed = model.clone();
    let fixes: Vec<String> = ["level", "renumber", "demote", "space", "forms", "refs"].iter().map(|s| s.to_string()).collect();
    let n = rules::autofix(&mut fixed, &fixes);
    let r2 = rules::check(&fixed);
    println!("【一键修复】处理 {} 条；修复后 错误 {} / 警告 {} / 提示 {} / 评分 {}", n, r2.errors, r2.warns, r2.infos, r2.score);
    for i in &r2.issues {
        println!("  剩余 [{}] {} {}", i.rule, i.level, i.msg);
    }
    for i in &fixed.blocks.iter().filter(|b| b.kind.starts_with('h')).map(|b| format!("{} {}", b.kind, b.text)).collect::<Vec<_>>() {
        println!("  大纲 {i}");
    }
    docx::validate_meta(&fixed)?;
    let style: StylePreset = serde_json::from_str("{}").map_err(|e| e.to_string())?;
    let bytes = docx::build_docx(&fixed, &style)?;
    // 断言式自检：关键字段必须真的进 DOCX，母版元数据必须清掉，退化就报错退出
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes.clone()))
        .map_err(|e| format!("自检 DOCX 打开失败：{e}"))?;
    let read_part = |archive: &mut zip::ZipArchive<std::io::Cursor<Vec<u8>>>, name: &str| -> String {
        use std::io::Read;
        let mut buf = String::new();
        if let Ok(mut e) = archive.by_name(name) {
            let _ = e.read_to_string(&mut buf);
        }
        buf
    };
    let document = read_part(&mut archive, "word/document.xml");
    let core = read_part(&mut archive, "docProps/core.xml");
    let settings = read_part(&mut archive, "word/settings.xml");
    let names: Vec<String> = (0..archive.len())
        .filter_map(|i| archive.by_index(i).ok().map(|e| e.name().to_string()))
        .collect();
    let checks: Vec<(&str, bool)> = vec![
        ("制定姓名进封面", document.contains("张三")),
        ("审核姓名进封面", document.contains("李四")),
        ("批准姓名进封面", document.contains("王五")),
        ("公司名进封面", document.contains("东莞市荃鼎医疗用品有限公司")),
        ("修订记录页生成", document.contains("修订记录")),
        ("目录域自动更新", settings.contains("updateFields")),
        ("缩放恢复100%", !settings.contains("percent=\"230\"")),
        ("文档属性无母版作者", !core.contains("python-docx")),
        ("追踪属性部件已剔除", !names.iter().any(|n| n == "docProps/custom.xml")),
        ("修复后错误减少", r2.errors < r1.errors),
    ];
    let failed: Vec<&str> = checks.iter().filter(|(_, ok)| !ok).map(|(n, _)| *n).collect();
    for (name, ok) in &checks {
        println!("  自检[{}] {}", if *ok { "通过" } else { "失败" }, name);
    }
    let out = std::env::temp_dir().join("qd_selftest.docx");
    library::atomic_write(&out, &bytes)?;
    println!("【DOCX】{} （{} 字节）", out.display(), bytes.len());
    println!("【条款库】{} 字节", clauses::clause_library().len());
    println!("【文档库】{}", library::library_dir_path());
    if failed.is_empty() {
        println!("【自检】全部通过");
        Ok(())
    } else {
        Err(format!("自检失败：{}", failed.join("、")))
    }
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            backend_info,
            export_docx,
            pdf::export_pdf,
            check_rules,
            autofix_doc,
            clauses::clause_library,
            library::library_list,
            library::library_save,
            library::library_load,
            library::library_delete,
            library::library_dir_path,
            library::library_open_dir,
            library::draft_save,
            library::draft_load,
            library::backup_snapshot,
            save_project,
            open_project,
            import_docx,
            export_xlsx,
            import_xlsx
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
