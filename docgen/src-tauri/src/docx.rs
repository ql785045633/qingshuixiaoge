//! DOCX 生成与导入（纯 Rust）。
//! 生成原则（用户定版）：以荃鼎母版 template.docx 为唯一模板，
//! 除表格美化外不改变模板的任何设置——styles/numbering/theme/settings、
//! 封面与目录结构、页眉页脚、页面设置全部原样保留，只替换内容：
//! 封面/页眉的文件名称、编号、版本、部门、生效日期，目录条目与正文块。
//! 正文块使用母版原有样式（标题 1/21/31/4、正文 a8），编号走母版 numId 14。
//! 导入：解析已有 DOCX 的标题层级、正文与表格，回到生成器继续编辑。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Cursor, Read, Write};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Block {
    pub id: String,
    pub kind: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub caption: Option<String>,
    #[serde(default)]
    pub rows: Option<Vec<Vec<String>>>,
    #[serde(default)]
    pub ordered: Option<bool>,
    #[serde(default)]
    pub list_style: Option<String>,
    #[serde(default)]
    pub flow: Option<Vec<FlowNode>>,
    #[serde(default)]
    pub col_widths: Option<Vec<f64>>,
    #[serde(default)]
    pub row_heights: Option<Vec<f64>>,
    #[serde(default)]
    pub table_width: Option<f64>,
    #[serde(default)]
    pub sheet_name: Option<String>,
    #[serde(default)]
    pub font_family: Option<String>,
    #[serde(default)]
    pub font_size: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowNode {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub shape: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub branch_target: Option<String>,
    #[serde(default)]
    pub w: Option<f64>,
    #[serde(default)]
    pub h: Option<f64>,
    #[serde(default)]
    pub x_off: Option<f64>,
    #[serde(default)]
    pub y_off: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageSettings {
    #[serde(default = "d2")]
    pub margin_top: f64,
    #[serde(default = "d2")]
    pub margin_right: f64,
    #[serde(default = "d2")]
    pub margin_bottom: f64,
    #[serde(default = "d2")]
    pub margin_left: f64,
    #[serde(default = "d15cm")]
    pub header_dist: f64,
    #[serde(default = "d15cm")]
    pub footer_dist: f64,
    #[serde(default = "d14")]
    pub header_size: f64,
    #[serde(default = "d12")]
    pub footer_size: f64,
}
fn d2() -> f64 { 2.0 }
fn d15cm() -> f64 { 1.5 }
impl Default for PageSettings {
    fn default() -> Self {
        PageSettings { margin_top: 2.0, margin_right: 2.0, margin_bottom: 2.0, margin_left: 2.0,
            header_dist: 1.5, footer_dist: 1.5, header_size: 14.0, footer_size: 12.0 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Revision {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub author: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meta {
    #[serde(default)]
    pub doc_no: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub doc_type: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub department: String,
    #[serde(default)]
    pub effective_date: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub reviewer: String,
    #[serde(default)]
    pub approver: String,
    #[serde(default)]
    pub company: String,
    #[serde(default)]
    pub company_en: String,
    #[serde(default)]
    pub revisions: Vec<Revision>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocModel {
    pub meta: Meta,
    #[serde(default)]
    pub style_id: String,
    #[serde(default)]
    pub blocks: Vec<Block>,
    #[serde(default)]
    pub settings: Option<PageSettings>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StylePreset {
    #[serde(default)]
    pub body_font: String,
    #[serde(default)]
    pub heading_font: String,
    #[serde(default = "d12")]
    pub body_size: f64,
    #[serde(default = "d14")]
    pub h1_size: f64,
    #[serde(default = "d12")]
    pub h2_size: f64,
    #[serde(default = "d12")]
    pub h3_size: f64,
    #[serde(default = "d15")]
    pub line_spacing: f64,
    #[serde(default)]
    pub first_line_indent: bool,
}
fn d12() -> f64 { 12.0 }
fn d14() -> f64 { 14.0 }
fn d15() -> f64 { 1.5 }


const TEMPLATE_DOCX: &[u8] = include_bytes!("../assets/template.docx");

// 母版原有内容（替换锚点）
const TPL_TITLE: &str = "医疗器械标签校正检验规范";
const TPL_HEADER_TITLE: &str = "医疗器械唯一标识管理规范";
const TPL_DOC_NO: &str = "QD-WI-010";
const TPL_DEPARTMENT: &str = "品质部";
const TPL_DATE: &str = "2026.11.10";

fn esc(s: &str) -> String {
    // 先剔除 XML 1.0 不允许的控制字符，避免粘贴内容让 Word 提示修复
    let cleaned: String = s
        .chars()
        .filter(|c| *c == '\t' || *c == '\n' || *c == '\r' || (*c as u32) >= 0x20)
        .collect();
    cleaned
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// 导出前必填校验：封面/页眉要用的字段缺一不可，缺了明确报出来，不生成半成品
pub fn validate_meta(model: &DocModel) -> Result<(), String> {
    let m = &model.meta;
    let mut missing: Vec<&str> = Vec::new();
    if m.title.trim().is_empty() { missing.push("文件名称"); }
    if m.doc_no.trim().is_empty() { missing.push("文件编号"); }
    if m.version.trim().is_empty() { missing.push("版本"); }
    if m.department.trim().is_empty() { missing.push("归口部门"); }
    if m.effective_date.trim().is_empty() { missing.push("生效日期"); }
    if !missing.is_empty() {
        return Err(format!("导出前请先填写：{}", missing.join("、")));
    }
    if m.doc_no.chars().any(|c| c.is_whitespace()) {
        return Err("文件编号不能带空格".to_string());
    }
    let d = m.effective_date.trim().replace('.', "-");
    let parts: Vec<&str> = d.split('-').collect();
    let ok_date = parts.len() == 3
        && parts[0].len() == 4
        && parts.iter().all(|x| x.chars().all(|c| c.is_ascii_digit()))
        && parts[1].parse::<u32>().map(|v| (1..=12).contains(&v)).unwrap_or(false)
        && parts[2].parse::<u32>().map(|v| (1..=31).contains(&v)).unwrap_or(false);
    if !ok_date {
        return Err(format!("生效日期格式不对：「{}」，应为 YYYY-MM-DD", m.effective_date));
    }
    Ok(())
}

fn now_iso_utc() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (hh, mm, ss) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // Howard Hinnant civil_from_days
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mo <= 2 { y + 1 } else { y };
    format!("{y:04}-{mo:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

/// 封面签名格：母版是签名图，界面填的姓名以印刷体补在签名图后，所见即所得
fn insert_sign_name(prefix: &mut String, label: &str, name: &str) {
    let name = name.trim();
    if name.is_empty() { return; }
    let Some(label_pos) = prefix.find(&format!(">{label}<")) else { return };
    // 标签格段落结束之后，下一个段落就是签名格
    let Some(first_end) = prefix[label_pos..].find("</w:p>") else { return };
    let after_label = label_pos + first_end + "</w:p>".len();
    let Some(rel) = prefix[after_label..].find("</w:p>") else { return };
    let insert_at = after_label + rel;
    let run = format!(
        "<w:r><w:rPr><w:rFonts w:ascii=\"MiSans Demibold\" w:eastAsia=\"MiSans Demibold\" \
w:hAnsi=\"MiSans Demibold\" w:hint=\"eastAsia\"/><w:sz w:val=\"24\"/><w:szCs w:val=\"24\"/></w:rPr>\
<w:t xml:space=\"preserve\"> {}</w:t></w:r>",
        esc(name)
    );
    prefix.insert_str(insert_at, &run);
}

/// 封面底部公司中英文名：占用目录前最后一个空段，与屏幕封面页脚一致
fn insert_company(prefix: &mut String, model: &DocModel) {
    let m = &model.meta;
    if m.company.trim().is_empty() && m.company_en.trim().is_empty() { return; }
    let Some(toc_pos) = prefix.find("<w:t>目录</w:t>") else { return };
    let Some(toc_para) = prefix[..toc_pos].rfind("<w:p ") else { return };
    // 目录段之前最后一个空段落
    let mut search_end = toc_para;
    let mut target: Option<(usize, usize)> = None;
    while let Some(start) = prefix[..search_end].rfind("<w:p ") {
        if let Some(end_rel) = prefix[start..toc_para].find("</w:p>") {
            let end = start + end_rel + "</w:p>".len();
            if !prefix[start..end].contains("<w:t") {
                target = Some((start, end));
                break;
            }
        }
        if start == 0 { break; }
        search_end = start;
    }
    let Some((start, end)) = target else { return };
    let mut lines = String::new();
    if !m.company.trim().is_empty() {
        lines.push_str(&format!(
            "<w:r><w:rPr><w:rFonts w:ascii=\"MiSans Demibold\" w:eastAsia=\"MiSans Demibold\" \
w:hAnsi=\"MiSans Demibold\" w:hint=\"eastAsia\"/><w:sz w:val=\"28\"/><w:szCs w:val=\"28\"/></w:rPr>\
<w:t xml:space=\"preserve\">{}</w:t></w:r>",
            esc(m.company.trim())
        ));
    }
    if !m.company_en.trim().is_empty() {
        lines.push_str(&format!(
            "<w:r><w:br/></w:r><w:r><w:rPr><w:rFonts w:ascii=\"MiSans\" w:eastAsia=\"MiSans\" \
w:hAnsi=\"MiSans\"/><w:sz w:val=\"21\"/><w:szCs w:val=\"21\"/></w:rPr>\
<w:t xml:space=\"preserve\">{}</w:t></w:r>",
            esc(m.company_en.trim())
        ));
    }
    let para = format!(
        "<w:p><w:pPr><w:jc w:val=\"center\"/><w:rPr><w:rFonts w:hint=\"eastAsia\"/></w:rPr></w:pPr>{lines}</w:p>"
    );
    prefix.replace_range(start..end, &para);
}

/// 修订记录页：插在目录之前，屏幕预览与导出一致；无修订记录则不生成此页
fn revision_xml(model: &DocModel) -> String {
    let revs: Vec<&Revision> = model
        .meta
        .revisions
        .iter()
        .filter(|r| !(r.version.trim().is_empty() && r.date.trim().is_empty()
            && r.content.trim().is_empty() && r.author.trim().is_empty()))
        .collect();
    if revs.is_empty() { return String::new(); }
    let st = model.settings.clone().unwrap_or_default();
    let mut rows: Vec<Vec<String>> = vec![vec![
        "版本".into(), "日期".into(), "修订内容".into(), "修订人".into(),
    ]];
    for r in revs {
        rows.push(vec![
            r.version.clone(),
            r.date.replace('-', "."),
            r.content.clone(),
            r.author.clone(),
        ]);
    }
    let blk = Block {
        id: "revisions".into(),
        kind: "table".into(),
        text: String::new(),
        caption: None,
        rows: Some(rows),
        ordered: None,
        list_style: None,
        flow: None,
        col_widths: Some(vec![0.14, 0.2, 0.46, 0.2]),
        row_heights: None,
        table_width: Some(100.0),
        sheet_name: None,
        font_family: None,
        font_size: None,
    };
    format!(
        "<w:p><w:pPr><w:pageBreakBefore/><w:jc w:val=\"center\"/><w:spacing w:after=\"240\"/>\
<w:rPr><w:rFonts w:ascii=\"MiSans Demibold\" w:eastAsia=\"MiSans Demibold\" w:hAnsi=\"MiSans Demibold\" \
w:hint=\"eastAsia\"/><w:sz w:val=\"28\"/><w:szCs w:val=\"28\"/></w:rPr></w:pPr>\
<w:r><w:rPr><w:rFonts w:ascii=\"MiSans Demibold\" w:eastAsia=\"MiSans Demibold\" \
w:hAnsi=\"MiSans Demibold\" w:hint=\"eastAsia\"/><w:sz w:val=\"28\"/><w:szCs w:val=\"28\"/></w:rPr>\
<w:t>修订记录</w:t></w:r></w:p>{}",
        data_table(&blk, blk.rows.as_deref().unwrap_or(&[]), &st)
    )
}

/// 只做 **加粗** 标记拆分，不写字体字号——全部由母版样式决定
fn runs(text: &str) -> String {
    let mut out = String::new();
    for (i, part) in text.split("**").enumerate() {
        if part.is_empty() {
            continue;
        }
        let bold = if i % 2 == 1 { "<w:b/>" } else { "" };
        out.push_str(&format!(
            "<w:r>{}<w:t xml:space=\"preserve\">{}</w:t></w:r>",
            if bold.is_empty() {
                String::new()
            } else {
                format!("<w:rPr>{bold}</w:rPr>")
            },
            esc(part)
        ));
    }
    out
}

fn para(style_id: Option<&str>, text: &str, extra_ppr: &str) -> String {
    let style = style_id
        .map(|s| format!("<w:pStyle w:val=\"{s}\"/>"))
        .unwrap_or_default();
    format!(
        "<w:p><w:pPr>{style}{extra_ppr}<w:rPr><w:rFonts w:hint=\"eastAsia\"/></w:rPr></w:pPr>{}</w:p>",
        runs(text)
    )
}

/// 表格美化（唯一允许偏离母版之处）：表头浅蓝底加粗、边框统一、
/// 表头跨页重复、列宽按内容权重分配；字体字号仍随母版正文。
fn data_table(blk: &Block, rows: &[Vec<String>], st: &PageSettings) -> String {
    if rows.is_empty() {
        return String::new();
    }
    let cols = rows.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
    let content_twips = ((21.0 - st.margin_left - st.margin_right) * 567.0) as i64;
    let total: i64 = (content_twips as f64 * blk.table_width.unwrap_or(100.0).clamp(40.0, 100.0) / 100.0) as i64;
    // 列宽权重：按该列最长文本估算，序号类窄列自动收窄
    let mut weights: Vec<f64> = vec![1.0; cols];
    for (ci, w) in weights.iter_mut().enumerate() {
        let max_len = rows
            .iter()
            .filter_map(|r| r.get(ci))
            .map(|c| c.chars().count())
            .max()
            .unwrap_or(1);
        *w = (max_len as f64).sqrt().clamp(1.0, 6.0);
    }
    let widths: Vec<i64> = match &blk.col_widths {
        Some(cw) if cw.len() == cols && cw.iter().sum::<f64>() > 0.0 => {
            let sum: f64 = cw.iter().sum();
            cw.iter().map(|w| ((total as f64 * w / sum) as i64).max(280)).collect()
        }
        _ => {
            let sum: f64 = weights.iter().sum();
            weights.iter().map(|w| ((total as f64 * w / sum) as i64).max(560)).collect()
        }
    };
    let grid: String = widths
        .iter()
        .map(|w| format!("<w:gridCol w:w=\"{w}\"/>"))
        .collect();
    let borders = "<w:tblBorders>\
<w:top w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"8FA5BB\"/>\
<w:left w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"8FA5BB\"/>\
<w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"8FA5BB\"/>\
<w:right w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"8FA5BB\"/>\
<w:insideH w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"B9C6D6\"/>\
<w:insideV w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"B9C6D6\"/></w:tblBorders>";
    let mut out = format!(
        "<w:tbl><w:tblPr><w:tblW w:w=\"{total}\" w:type=\"dxa\"/><w:jc w:val=\"center\"/>{borders}\
<w:tblLayout w:type=\"fixed\"/>\
<w:tblCellMar><w:top w:w=\"40\" w:type=\"dxa\"/><w:left w:w=\"90\" w:type=\"dxa\"/>\
<w:bottom w:w=\"40\" w:type=\"dxa\"/><w:right w:w=\"90\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr>\
<w:tblGrid>{grid}</w:tblGrid>"
    );
    for (ri, row) in rows.iter().enumerate() {
        let header = ri == 0;
        out.push_str("<w:tr><w:trPr><w:cantSplit/>");
        if let Some(h) = blk.row_heights.as_ref().and_then(|v| v.get(ri)) {
            if *h > 0.0 {
                out.push_str(&format!("<w:trHeight w:val=\"{}\" w:hRule=\"atLeast\"/>", (*h * 20.0) as i64));
            }
        }
        if header {
            out.push_str("<w:tblHeader/>");
        }
        out.push_str("</w:trPr>");
        for ci in 0..cols {
            let text = row.get(ci).cloned().unwrap_or_default();
            let shd = if header {
                "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"DCE9F5\"/>"
            } else if ri % 2 == 0 {
                "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F4F8FC\"/>"
            } else {
                ""
            };
            let mut paras = String::new();
            for line in text.split('\n') {
                let content = if header && !line.is_empty() {
                    format!("**{line}**")
                } else {
                    line.to_string()
                };
                if blk.font_family.is_some() || blk.font_size.is_some() {
                    let ff = blk.font_family.clone().unwrap_or_else(|| "MiSans".to_string());
                    let sz = (blk.font_size.unwrap_or(11.0) * 2.0) as i64;
                    let bold = if header { "<w:b/>" } else { "" };
                    paras.push_str(&format!(
                        "<w:p><w:r><w:rPr><w:rFonts w:ascii=\"{ff}\" w:eastAsia=\"{ff}\" w:hAnsi=\"{ff}\"/>{bold}<w:sz w:val=\"{sz}\"/><w:szCs w:val=\"{sz}\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                        esc(line)));
                } else {
                    paras.push_str(&para(None, &content, ""));
                }
            }
            if paras.is_empty() {
                paras = "<w:p/>".to_string();
            }
            out.push_str(&format!(
                "<w:tc><w:tcPr><w:tcW w:w=\"{}\" w:type=\"dxa\"/>{shd}<w:vAlign w:val=\"center\"/></w:tcPr>{paras}</w:tc>",
                widths[ci]
            ));
        }
        out.push_str("</w:tr>");
    }
    out.push_str("</w:tbl>");
    out
}

struct HeadingInfo {
    num: String,
    text: String,
    lvl: usize,
    bookmark: String,
}


/// 流程图生成：DrawingML 形状纵向链 + 判断分支，整图缩放进一页内容区，
/// 作为单个内联图形段落，Word 中不会被截断成两页。
fn flow_xml(nodes: &[FlowNode], st: &PageSettings) -> String {
    if nodes.is_empty() { return String::new(); }
    let emu = |pt: f64| (pt * 12700.0) as i64;
    let content_w = (21.0 - st.margin_left - st.margin_right) * 28.3465; // pt
    let content_h = (29.7 - st.margin_top - st.margin_bottom) * 28.3465 - 80.0;
    let node_h = |n: &FlowNode| n.h.map(|h| h * 0.75).unwrap_or(if n.shape == "decision" { 48.0 } else { 34.5 });
    let gap = 22.5;
    let total_h: f64 = nodes.iter().map(|n| node_h(n) + gap).sum::<f64>() - gap + 6.0;
    let scale = (content_h / total_h).min(1.0).max(0.3);
    let canvas_w = content_w;
    let canvas_h = total_h * scale;
    let mut shapes = String::new();
    let mut id = 5000usize;
    let text_box_sz = |text: &str, sz: i64| -> String {
        let paras: String = text.split('\n').map(|line| format!(
            "<w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr><w:r><w:rPr>\
<w:rFonts w:ascii=\"MiSans\" w:eastAsia=\"MiSans\" w:hAnsi=\"MiSans\"/>\
<w:sz w:val=\"{sz}\"/><w:szCs w:val=\"{sz}\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
            esc(line))).collect();
        format!("<wps:txbx><w:txbxContent>{paras}</w:txbxContent></wps:txbx>\
<wps:bodyPr rot=\"0\" vert=\"horz\"><a:bodyPr wrap=\"square\" anchor=\"ctr\" anchorCtr=\"1\"/>\
<a:lstStyle/></wps:bodyPr>")
    };
    let shape = |id: usize, prst: &str, x: f64, y: f64, w: f64, h: f64,
                 fill: &str, line: &str, text: &str| -> String {
        format!("<w:r><w:drawing><wp:anchor simplePos=\"0\" relativeHeight=\"{}\" \
behindDoc=\"0\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\">\
<wp:simplePos x=\"0\" y=\"0\"/>\
<wp:positionH relativeFrom=\"column\"><wp:posOffset>{}</wp:posOffset></wp:positionH>\
<wp:positionV relativeFrom=\"paragraph\"><wp:posOffset>{}</wp:posOffset></wp:positionV>\
<wp:extent cx=\"{}\" cy=\"{}\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/>\
<wp:wrapNone/><wp:docPr id=\"{}\" name=\"flow{}\"/>\
<a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">\
<a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\">\
<wps:wsp><wps:cNvSpPr><a:spLocks noChangeAspect=\"1\"/></wps:cNvSpPr>\
<wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm>\
<a:prstGeom prst=\"{prst}\"><a:avLst/></a:prstGeom>\
<a:solidFill><a:srgbClr val=\"{fill}\"/></a:solidFill>\
<a:ln w=\"19050\"><a:solidFill><a:srgbClr val=\"{line}\"/></a:solidFill></a:ln></wps:spPr>{}</wps:wsp>\
</a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>",
            251660000 + id, emu(x), emu(y), emu(w), emu(h), 6000 + id, id, emu(w), emu(h), text_box_sz(text, if fill == "FFFFFF" { 18 } else { 22 }))
    };
    let connector = |x1: f64, y1: f64, x2: f64, y2: f64, color: &str, show_arrow: bool| -> String {
        // 细矩形作线 + 三角作箭头，兼容 Word/WPS/LibreOffice
        let vertical = (x2 - x1).abs() < (y2 - y1).abs();
        let (lx, ly, lw, lh) = if vertical {
            (x1 - 0.8, y1.min(y2), 1.6, (y2 - y1).abs())
        } else {
            (x1.min(x2), y1 - 0.8, (x2 - x1).abs(), 1.6)
        };
        let line = format!("<w:r><w:drawing><wp:anchor simplePos=\"0\" relativeHeight=\"251659000\" \
behindDoc=\"0\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\"><wp:simplePos x=\"0\" y=\"0\"/>\
<wp:positionH relativeFrom=\"column\"><wp:posOffset>{}</wp:posOffset></wp:positionH>\
<wp:positionV relativeFrom=\"paragraph\"><wp:posOffset>{}</wp:posOffset></wp:positionV>\
<wp:extent cx=\"{}\" cy=\"{}\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/><wp:wrapNone/>\
<wp:docPr id=\"5901\" name=\"flowline\"/>\
<a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">\
<a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\">\
<wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm>\
<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
<a:solidFill><a:srgbClr val=\"{color}\"/></a:solidFill><a:ln><a:noFill/></a:ln></wps:spPr>\
<wps:txbx><w:txbxContent><w:p/></w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp>\
</a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>",
            emu(lx), emu(ly), emu(lw), emu(lh), emu(lw), emu(lh));
        let (ax, ay, rot) = if vertical {
            (x2 - 4.5, y2 - 7.0, 5400000) // 向下
        } else {
            (x2 - 7.0, y2 - 4.5, 5400000 * 3) // 向右（三角默认向上，旋270? 用90*3）
        };
        let arrow = format!("<w:r><w:drawing><wp:anchor simplePos=\"0\" relativeHeight=\"251659001\" \
behindDoc=\"0\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\"><wp:simplePos x=\"0\" y=\"0\"/>\
<wp:positionH relativeFrom=\"column\"><wp:posOffset>{}</wp:posOffset></wp:positionH>\
<wp:positionV relativeFrom=\"paragraph\"><wp:posOffset>{}</wp:posOffset></wp:positionV>\
<wp:extent cx=\"{}\" cy=\"{}\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/><wp:wrapNone/>\
<wp:docPr id=\"5902\" name=\"flowarrow\"/>\
<a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">\
<a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\">\
<wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm rot=\"{rot}\"><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm>\
<a:prstGeom prst=\"triangle\"><a:avLst/></a:prstGeom>\
<a:solidFill><a:srgbClr val=\"{color}\"/></a:solidFill><a:ln><a:noFill/></a:ln></wps:spPr>\
<wps:txbx><w:txbxContent><w:p/></w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp>\
</a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>",
            emu(ax), emu(ay), emu(9.0), emu(9.0), emu(9.0), emu(9.0));
        if show_arrow { format!("{line}{arrow}") } else { line }
    };
    // 预计算每个节点位置（大小/偏移自由调整，判断可关联到任意工序）
    let mut placed: Vec<(f64, f64, f64, f64)> = Vec::new(); // top,h,w,cx (pt,已缩放)
    {
        let mut yy = 3.0;
        for n in nodes {
            let h = node_h(n) * scale;
            let auto_w = nodes.iter().map(|x| {
                let tw: f64 = x.text.lines().map(|l| l.chars()
                    .map(|c| if (c as u32) > 255 { 16.0 } else { 9.0 }).sum::<f64>())
                    .fold(0.0, f64::max);
                (tw + if x.shape == "decision" { 110.0 } else { 56.0 }).clamp(200.0, 380.0)
            }).fold(0.0, f64::max);
            let w = n.w.unwrap_or(auto_w) * 0.75 * scale.max(0.7);
            let cx = canvas_w * 0.39 + n.x_off.unwrap_or(0.0) * 0.75;
            placed.push((yy + n.y_off.unwrap_or(0.0) * 0.75, h, w, cx));
            yy += h + gap * scale;
        }
    }
    for (i, n) in nodes.iter().enumerate() {
        let (top, h, nw, cx) = placed[i];
        if i > 0 {
            let (ptop, ph, _pw, pcx) = placed[i - 1];
            let mid_y = top - gap * scale / 2.0;
            shapes.push_str(&connector(pcx, ptop + ph, pcx, mid_y, "0B5FA5", false));
            if (pcx - cx).abs() > 1.0 {
                shapes.push_str(&connector(pcx, mid_y, cx, mid_y, "0B5FA5", false));
            }
            shapes.push_str(&connector(cx, mid_y, cx, top - 1.5, "0B5FA5", true));
            if nodes[i - 1].shape == "decision" {
                id += 1;
                shapes.push_str(&shape(id, "rect", cx + 6.0, mid_y - 7.0, 22.0, 14.0,
                    "FFFFFF", "FFFFFF", "是"));
            }
        }
        let (prst, fill) = match n.shape.as_str() {
            "start" | "end" => ("roundRect", "EEF4FB"),
            "decision" => ("diamond", "FFF7E6"),
            "document" => ("flowChartDocument", "EEF4FB"),
            _ => ("rect", "EEF4FB"),
        };
        id += 1;
        shapes.push_str(&shape(id, prst, cx - nw / 2.0, top, nw, h, fill, "0B5FA5", &n.text));
        if n.shape == "decision" {
            let target = n.branch_target.as_ref()
                .and_then(|tid| nodes.iter().position(|x| &x.id == tid))
                .map(|ti| placed[ti]);
            if let Some((ttop, th, tw, tcx)) = target {
                let lane_x = canvas_w - 28.0;
                let y1 = top + h / 2.0;
                let y2 = ttop + th / 2.0;
                shapes.push_str(&connector(cx + nw / 2.0, y1, lane_x, y1, "B3261E", false));
                shapes.push_str(&connector(lane_x, y1, lane_x, y2, "B3261E", false));
                shapes.push_str(&connector(lane_x, y2, tcx + tw / 2.0 + 2.0, y2, "B3261E", true));
                id += 1;
                shapes.push_str(&shape(id, "rect", cx + nw / 2.0 + 8.0, y1 - 16.0, 22.0, 14.0,
                    "FFFFFF", "FFFFFF", "否"));
            } else {
                let bx = cx + nw / 2.0 + 48.0;
                shapes.push_str(&connector(cx + nw / 2.0, top + h / 2.0, bx - 2.0, top + h / 2.0, "B3261E", true));
                id += 1;
                shapes.push_str(&shape(id, "rect", cx + nw / 2.0 + 8.0, top + h / 2.0 - 16.0, 22.0, 14.0,
                    "FFFFFF", "FFFFFF", "否"));
                id += 1;
                shapes.push_str(&shape(id, "rect", bx, top + h / 2.0 - h / 2.0, 112.0, h,
                    "FDF0EF", "B3261E", n.branch.as_deref().unwrap_or("")));
            }
        }
    }
    format!("<w:p><w:pPr><w:keepNext/><w:spacing w:line=\"{}\" w:lineRule=\"exact\"/></w:pPr>{shapes}<w:r><w:t> </w:t></w:r></w:p>",
        (canvas_h * 20.0) as i64)
}

/// 标题只取文字：去掉用户手写的「1 / 4.1 / 4.1.1 / 一、/ 第一章」等编号，
/// 编号由母版标题样式的多级列表自动生成，写进正文会让目录出现「1 1 目的」。
fn title_only(s: &str) -> String {
    let t = s.trim();
    let is_sep = |c: char| {
        c.is_ascii_digit()
            || c == '.'
            || c == '．'
            || c == '。'
            || c == '、'
            || c == ' '
            || c == '\u{3000}'
            || c == '('
            || c == ')'
            || c == '（'
            || c == '）'
            || c == '-'
            || c == '_'
    };
    let mut seen_digit = false;
    let mut cut = 0usize;
    for (i, c) in t.char_indices() {
        if is_sep(c) {
            if c.is_ascii_digit() {
                seen_digit = true;
            }
            cut = i + c.len_utf8();
        } else {
            break;
        }
    }
    let mut rest = if seen_digit { t[cut..].trim() } else { t };
    if rest.starts_with('第') {
        if let Some(pos) = rest.find(['章', '节']) {
            let head = &rest[..pos];
            if head.chars().any(|c| c.is_ascii_digit() || "一二三四五六七八九十".contains(c)) {
                rest = rest[pos + '章'.len_utf8()..]
                    .trim_start_matches([' ', '\u{3000}', '、', '.', '。']);
            }
        }
    }
    if rest.is_empty() { t.to_string() } else { rest.to_string() }
}

fn body_xml(model: &DocModel) -> (String, Vec<HeadingInfo>) {
    let st = model.settings.clone().unwrap_or_default();
    let mut out = String::new();
    let mut headings: Vec<HeadingInfo> = Vec::new();
    let mut counters = [0usize; 4];
    let mut appendix_idx: i64 = -1;
    let mut table_count = 0;
    let mut appendix_table_count = 0;
    let mut flow_count = 0;
    let mut bookmark_seq = 9000usize;
    // 母版标题样式 id：heading1=1, heading2=21, heading3=31, heading4=4
    let style_of = |lvl: usize| match lvl {
        1 => "1",
        2 => "21",
        3 => "31",
        _ => "4",
    };
    for blk in &model.blocks {
        match blk.kind.as_str() {
            "h1" | "h2" | "h3" | "h4" => {
                let lvl = blk.kind[1..].parse::<usize>().unwrap_or(1);
                counters[lvl - 1] += 1;
                for c in counters.iter_mut().skip(lvl) {
                    *c = 0;
                }
                let num = counters[..lvl]
                    .iter()
                    .map(|n| n.to_string())
                    .collect::<Vec<_>>()
                    .join(".");
                bookmark_seq += 1;
                let bookmark = format!("_TocGen{bookmark_seq}");
                let title = title_only(&blk.text);
                headings.push(HeadingInfo {
                    num,
                    text: title.clone(),
                    lvl,
                    bookmark: bookmark.clone(),
                });
                // 标题样式基于 TOC1，会继承「右对齐点线制表位 9628」。编号带后缀 tab，
                // 三级及以上编号比 420 宽，一下就跳到点线位，正文会出现「4.1.1……验收判定」。
                // 这里按级别补一个左侧制表位，并清掉继承来的点线制表位。
                let htab = match lvl {
                    1 | 2 => 420,
                    3 => 900,
                    _ => 1180,
                };
                let tabs = format!(
                    "<w:tabs><w:tab w:val=\"left\" w:pos=\"{htab}\"/>\
<w:tab w:val=\"clear\" w:pos=\"9628\"/></w:tabs>"
                );
                out.push_str(&format!(
                    "<w:p><w:pPr><w:pStyle w:val=\"{}\"/>{tabs}<w:rPr><w:rFonts w:hint=\"eastAsia\"/></w:rPr></w:pPr>\
<w:bookmarkStart w:id=\"{bookmark_seq}\" w:name=\"{bookmark}\"/>{}\
<w:bookmarkEnd w:id=\"{bookmark_seq}\"/></w:p>",
                    style_of(lvl),
                    runs(&title)
                ));
            }
            "appendix" => {
                appendix_idx += 1;
                appendix_table_count = 0;
                let letter = (b'A' + appendix_idx as u8) as char;
                bookmark_seq += 1;
                let bookmark = format!("_TocGen{bookmark_seq}");
                let title = format!("附录{letter}　{}", blk.text);
                headings.push(HeadingInfo {
                    num: String::new(),
                    text: title.clone(),
                    lvl: 1,
                    bookmark: bookmark.clone(),
                });
                // 与母版附录段完全相同的段落属性
                out.push_str(&format!(
                    "<w:p><w:pPr><w:pStyle w:val=\"1\"/><w:pageBreakBefore/>\
<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"0\"/></w:numPr>\
<w:ind w:left=\"284\" w:hanging=\"284\"/>\
<w:rPr><w:rFonts w:hint=\"eastAsia\"/></w:rPr></w:pPr>\
<w:bookmarkStart w:id=\"{bookmark_seq}\" w:name=\"{bookmark}\"/>{}\
<w:bookmarkEnd w:id=\"{bookmark_seq}\"/></w:p>",
                    runs(&title)
                ));
            }
            "list" => {
                // 母版列表为手工编号正文段（a8），保持一致，不新增编号定义
                for (i, item) in blk
                    .text
                    .split('\n')
                    .filter(|s| !s.trim().is_empty())
                    .enumerate()
                {
                    let style = blk.list_style.as_deref()
                        .unwrap_or(if blk.ordered.unwrap_or(false) { "paren" } else { "bullet" });
                    let cn = ["一", "二", "三", "四", "五", "六", "七", "八", "九", "十",
                        "十一", "十二", "十三", "十四", "十五", "十六", "十七", "十八", "十九", "二十"];
                    let roman = ["i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x",
                        "xi", "xii", "xiii", "xiv", "xv", "xvi", "xvii", "xviii", "xix", "xx"];
                    let alpha = ((b'a' + (i % 26) as u8) as char).to_string();
                    let prefix = match style {
                        "num" => format!("{}.　", i + 1),
                        "alpha" => format!("{alpha}.　"),
                        "alphaParen" => format!("{alpha})　"),
                        "cn" => format!("{}、", cn.get(i).unwrap_or(&"")),
                        "roman" => format!("{}.　", roman.get(i).unwrap_or(&"")),
                        "dash" => "—　".to_string(),
                        "arrow" => "→　".to_string(),
                        "dot" => "●　".to_string(),
                        "circle" => "○　".to_string(),
                        "star" => "★　".to_string(),
                        "starOutline" => "☆　".to_string(),
                        "check" => "✓　".to_string(),
                        "diamond" => "◆　".to_string(),
                        "square" => "■　".to_string(),
                        "bullet" => "·　".to_string(),
                        _ => format!("（{}）", i + 1),
                    };
                    out.push_str(&para(Some("a8"), &format!("{prefix}{}", item.trim()), ""));
                }
            }
            "table" => {
                let num = if appendix_idx >= 0 {
                    appendix_table_count += 1;
                    format!("表{}.{}", (b'A' + appendix_idx as u8) as char, appendix_table_count)
                } else {
                    table_count += 1;
                    format!("表{table_count}")
                };
                let caption = blk.caption.clone().unwrap_or_default();
                // 表题段与母版一致：居中、无样式
                out.push_str(&para(
                    None,
                    &format!("{num}　{caption}"),
                    "<w:jc w:val=\"center\"/>",
                ));
                out.push_str(&data_table(blk, blk.rows.as_deref().unwrap_or(&[]), &st));
                out.push_str(&para(Some("a8"), "", ""));
            }
            "sheet" => {
                let num = if appendix_idx >= 0 {
                    appendix_table_count += 1;
                    format!("表{}.{}", (b'A' + appendix_idx as u8) as char, appendix_table_count)
                } else {
                    table_count += 1;
                    format!("表{table_count}")
                };
                let caption = blk.caption.clone().unwrap_or_default();
                out.push_str(&para(None, &format!("{num}　{caption}"), "<w:jc w:val=\"center\"/>"));
                let raw_rows = blk.rows.clone().unwrap_or_default();
                let computed: Vec<Vec<String>> = raw_rows.iter().enumerate().map(|(r, row)|
                    row.iter().enumerate().map(|(c, _)|
                        crate::xlsx::eval_cell(&raw_rows, r, c, &mut std::collections::HashSet::new())
                    ).collect()).collect();
                out.push_str(&data_table(blk, &computed, &st));
                out.push_str(&para(Some("a8"), "", ""));
            }
            "flow" => {
                flow_count += 1;
                let caption = blk.caption.clone().unwrap_or_default();
                out.push_str(&para(None, &format!("图{flow_count}　{caption}"),
                    "<w:keepNext/><w:jc w:val=\"center\"/>"));
                out.push_str(&flow_xml(blk.flow.as_deref().unwrap_or(&[]), &st));
                out.push_str(&para(Some("a8"), "", ""));
            }
            "note" => {
                out.push_str(&para(None, &blk.text, ""));
            }
            _ => {
                for line in blk.text.split('\n') {
                    out.push_str(&para(Some("a8"), line, ""));
                }
            }
        }
    }
    (out, headings)
}

/// 目录条目：段落与文字格式逐项照母版原条目（字体、字号不变），
/// 沿用母版 TOC 域与 TOC1/TOC2 样式，页码走 PAGEREF 域，
/// 正文节页码从 1 起算（母版 sectPr pgNumType start=1，页脚 SECTIONPAGES），
/// 目录占几页都不影响正文页码。
fn toc_entries(headings: &[HeadingInfo]) -> String {
    // 母版条目段落 rPr：主题字体、11pt（sz 22）
    const P_RPR: &str = "<w:rPr><w:rFonts w:asciiTheme=\"minorHAnsi\" w:eastAsiaTheme=\"minorEastAsia\" \
w:hAnsiTheme=\"minorHAnsi\"/><w:noProof/><w:color w:val=\"auto\"/><w:kern w:val=\"2\"/>\
<w:sz w:val=\"22\"/><w:szCs w:val=\"24\"/><w:lang w:eastAsia=\"zh-CN\"/></w:rPr>";
    const HIDDEN_RPR: &str =
        "<w:rPr><w:rFonts w:hint=\"eastAsia\"/><w:noProof/><w:webHidden/></w:rPr>";
    let mut out = String::new();
    for (i, h) in headings.iter().enumerate() {
        let style = if h.lvl <= 1 { "TOC1" } else { "TOC2" };
        let field_open = if i == 0 {
            "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r>\
<w:r><w:instrText xml:space=\"preserve\"> TOC \\o \"1-3\" \\h \\z \\u </w:instrText></w:r>\
<w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>"
        } else {
            ""
        };
        let field_close = if i + 1 == headings.len() {
            "<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>"
        } else {
            ""
        };
        // 条目制表位：左制表位定正文起点，右点线制表位对页码；按级别递增缩进
        let ind = if h.lvl <= 1 { 0 } else { 480 + (h.lvl as i32 - 2) * 360 };
        let ltab = if h.lvl <= 1 { 420 } else { 960 + (h.lvl as i32 - 2) * 360 };
        let tabs = format!(
            "<w:tabs><w:tab w:val=\"left\" w:pos=\"{ltab}\"/>\
<w:tab w:val=\"right\" w:leader=\"dot\" w:pos=\"9628\"/></w:tabs><w:ind w:left=\"{ind}\"/>"
        );
        // 编号与标题的 run 格式照母版：rStyle aff，编号字体按级别区分
        let num_font = if style == "TOC2" {
            "<w:rFonts w:ascii=\"MiSans Demibold\" w:hAnsi=\"MiSans Demibold\"/>"
        } else {
            "<w:rFonts w:eastAsia=\"MiSans ExtraLight\"/>"
        };
        let label = if h.num.is_empty() {
            format!(
                "<w:r><w:rPr><w:rStyle w:val=\"aff\"/></w:rPr>\
<w:t xml:space=\"preserve\">{}</w:t></w:r>",
                esc(&h.text)
            )
        } else {
            format!(
                "<w:r><w:rPr><w:rStyle w:val=\"aff\"/>{num_font}</w:rPr><w:t>{}</w:t></w:r>\
<w:r>{P_RPR}<w:tab/></w:r>\
<w:r><w:rPr><w:rStyle w:val=\"aff\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>",
                esc(&h.num),
                esc(&h.text)
            )
        };
        out.push_str(&format!(
            "<w:p><w:pPr><w:pStyle w:val=\"{style}\"/>{tabs}{P_RPR}</w:pPr>{field_open}\
<w:hyperlink w:anchor=\"{bm}\" w:history=\"1\">{label}\
<w:r>{HIDDEN_RPR}<w:tab/></w:r>\
<w:r>{HIDDEN_RPR}<w:fldChar w:fldCharType=\"begin\"/></w:r>\
<w:r>{HIDDEN_RPR}<w:instrText xml:space=\"preserve\"> PAGEREF {bm} \\h </w:instrText></w:r>\
<w:r>{HIDDEN_RPR}<w:fldChar w:fldCharType=\"separate\"/></w:r>\
<w:r>{HIDDEN_RPR}<w:t>1</w:t></w:r>\
<w:r>{HIDDEN_RPR}<w:fldChar w:fldCharType=\"end\"/></w:r></w:hyperlink>{field_close}</w:p>",
            bm = h.bookmark
        ));
    }
    out
}

/// 定位母版 document.xml 中封面/目录 sdt 的结束位置与正文节 sectPr 起始位置
fn locate_parts(xml: &str) -> Result<(usize, usize), String> {
    let mut reader = quick_xml::Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut sdt_depth = 0i32;
    let mut sdt_end: Option<usize> = None;
    let mut sect_start: Option<usize> = None;
    loop {
        let pos = reader.buffer_position() as usize;
        match reader.read_event() {
            Ok(quick_xml::events::Event::Start(e)) => match e.name().as_ref() {
                b"w:sdt" => sdt_depth += 1,
                b"w:sectPr" if sdt_depth == 0 => sect_start = Some(pos),
                _ => {}
            },
            Ok(quick_xml::events::Event::End(e)) => {
                if e.name().as_ref() == b"w:sdt" {
                    sdt_depth -= 1;
                    if sdt_depth == 0 && sdt_end.is_none() {
                        sdt_end = Some(reader.buffer_position() as usize);
                    }
                }
            }
            Ok(quick_xml::events::Event::Eof) => break,
            Err(e) => return Err(format!("母版解析失败：{e}")),
            _ => {}
        }
    }
    match (sdt_end, sect_start) {
        (Some(a), Some(b)) => Ok((a, b)),
        _ => Err("母版结构异常：找不到封面 sdt 或正文 sectPr".to_string()),
    }
}

fn transform_document(xml: &str, model: &DocModel) -> Result<String, String> {
    let m = &model.meta;
    let (sdt_end, sect_start) = locate_parts(xml)?;
    let mut prefix = xml[..sdt_end].to_string();
    let sect = &xml[sect_start..];

    // 只替换封面内容，不动任何格式
    prefix = prefix.replace(TPL_TITLE, &esc(&m.title));
    prefix = prefix.replace(TPL_DOC_NO, &esc(&m.doc_no));
    prefix = prefix.replace(">1.0<", &format!(">{}<", esc(&m.version)));
    prefix = prefix.replace(TPL_DEPARTMENT, &esc(&m.department));
    prefix = prefix.replace(TPL_DATE, &esc(&m.effective_date.replace('-', ".")));
    // 界面填了的字段必须导出：制定/审核/批准姓名、公司中英文名、修订记录页
    insert_sign_name(&mut prefix, "制定", &m.author);
    insert_sign_name(&mut prefix, "审核", &m.reviewer);
    insert_sign_name(&mut prefix, "批准", &m.approver);
    insert_company(&mut prefix, model);
    let rev = revision_xml(model);
    if !rev.is_empty() {
        if let Some(toc_pos) = prefix.find("<w:t>目录</w:t>") {
            if let Some(toc_para) = prefix[..toc_pos].rfind("<w:p ") {
                prefix.insert_str(toc_para, &rev);
            }
        }
    }

    // 分页定版：第一页封面、第二页目录、后续正文。
    // 给「目录」段加分页前（只加分页，不动母版其它设置），
    // 正文与封面目录本就是两个节，节后自动另起一页。
    if let Some(toc_pos) = prefix.find("<w:t>目录</w:t>") {
        if let Some(ppr_rel) = prefix[..toc_pos].rfind("<w:pPr>") {
            let insert_at = ppr_rel + "<w:pPr>".len();
            prefix.insert_str(insert_at, "<w:pageBreakBefore/>");
        }
    }

    let (body, headings) = body_xml(model);

    // 目录条目：替换「目录」段之后、封面节 sectPr 之前的旧条目
    let toc_title_end = prefix
        .find("<w:t>目录</w:t>")
        .and_then(|i| prefix[i..].find("</w:p>").map(|j| i + j + "</w:p>".len()))
        .ok_or("母版目录段定位失败")?;
    // 封面节 sectPr 位于一个段落的 pPr 内，需连同段落起始一并保留
    let sect_pos = prefix.find("<w:sectPr").ok_or("母版封面节定位失败")?;
    let inner_sect = prefix[..sect_pos]
        .rfind("<w:p ")
        .or_else(|| prefix[..sect_pos].rfind("<w:p>"))
        .ok_or("母版封面节段落定位失败")?;
    let mut new_prefix = String::with_capacity(prefix.len());
    new_prefix.push_str(&prefix[..toc_title_end]);
    new_prefix.push_str(&toc_entries(&headings));
    new_prefix.push_str(&prefix[inner_sect..]);

    let st = model.settings.clone().unwrap_or_default();
    let tw = |cm: f64| (cm * 567.0) as i64;
    let pg_mar = format!("<w:pgMar w:top=\"{}\" w:right=\"{}\" w:bottom=\"{}\" w:left=\"{}\" w:header=\"{}\" w:footer=\"{}\" w:gutter=\"0\"/>",
        tw(st.margin_top), tw(st.margin_right), tw(st.margin_bottom), tw(st.margin_left),
        tw(st.header_dist), tw(st.footer_dist));
    let mut doc = format!("{new_prefix}{body}{sect}");
    // 两节（封面目录节、正文节）页边距/页眉页脚距离同步
    while let Some(start) = doc.find("<w:pgMar ") {
        if let Some(end_rel) = doc[start..].find("/>") {
            doc.replace_range(start..start + end_rel + 2, &pg_mar);
            // 替换后继续找下一处（pg_mar 本身也含 <w:pgMar ，从其后继续）
            let rest = doc[start + pg_mar.len()..].to_string();
            if let Some(s2) = rest.find("<w:pgMar ") {
                if let Some(e2) = rest[s2..].find("/>") {
                    let abs = start + pg_mar.len() + s2;
                    doc.replace_range(abs..abs + e2 + 2, &pg_mar);
                }
            }
            break;
        } else { break; }
    }
    Ok(doc)
}

fn transform_header(xml: &str, model: &DocModel) -> String {
    let m = &model.meta;
    let mut out = xml.replace(TPL_HEADER_TITLE, &esc(&m.title));
    out = out.replace(">1.0<", &format!(">{}<", esc(&m.version)));
    out = out.replace(TPL_DEPARTMENT, &esc(&m.department));
    // 文件编号格在母版中为空，填入编号（只填内容，不动格式）
    if let Some(label_pos) = out.find(">号</w:t>") {
        if let Some(rel) = out[label_pos..].find("</w:pPr></w:p>") {
            let insert_at = label_pos + rel + "</w:pPr>".len();
            let run = format!(
                "<w:r><w:rPr><w:rFonts w:ascii=\"MiSans Demibold\" w:eastAsia=\"MiSans Demibold\" \
w:hAnsi=\"MiSans Demibold\" w:hint=\"eastAsia\"/><w:sz w:val=\"16\"/><w:szCs w:val=\"16\"/></w:rPr>\
<w:t>{}</w:t></w:r>",
                esc(&m.doc_no)
            );
            out.insert_str(insert_at, &run);
        }
    }
    out
}

fn transform_core(_xml: &str, model: &DocModel) -> String {
    // 文档属性整份重写：不带母版的 creator/修改人/旧时间
    let m = &model.meta;
    let now = now_iso_utc();
    let creator = if m.author.trim().is_empty() { m.company.trim() } else { m.author.trim() };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" \
xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" \
xmlns:dcmitype=\"http://purl.org/dc/dcmitype/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\
<dc:title>{}</dc:title><dc:subject>{}</dc:subject><dc:creator>{}</dc:creator>\
<cp:keywords>{}</cp:keywords><dc:description>{} v{}</dc:description>\
<cp:lastModifiedBy>{}</cp:lastModifiedBy><cp:revision>1</cp:revision>\
<dcterms:created xsi:type=\"dcterms:W3CDTF\">{now}</dcterms:created>\
<dcterms:modified xsi:type=\"dcterms:W3CDTF\">{now}</dcterms:modified>\
<cp:category>{}</cp:category></cp:coreProperties>",
        esc(&m.title),
        esc(&m.doc_no),
        esc(creator),
        esc(&m.doc_no),
        esc(&m.doc_type),
        esc(&m.version),
        esc(creator),
        esc(&m.doc_type),
    )
}

fn transform_app(model: &DocModel) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\" \
xmlns:vt=\"http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes\">\
<Application>荃鼎程序文件生成器</Application><DocSecurity>0</DocSecurity>\
<Company>{}</Company><LinksUpToDate>false</LinksUpToDate><SharedDoc>false</SharedDoc>\
<HyperlinksChanged>false</HyperlinksChanged><AppVersion>{}</AppVersion></Properties>",
        esc(&model.meta.company),
        env!("CARGO_PKG_VERSION"),
    )
}

fn transform_settings(xml: &str) -> String {
    // 缩放恢复 100%；打开时自动更新目录/页码域，目录页码不再全是占位 1
    let mut out = xml.replace(
        "<w:zoom w:percent=\"230\"/>",
        "<w:zoom w:percent=\"100\"/>",
    );
    if !out.contains("updateFields") {
        if let Some(pos) = out.find("<w:hdrShapeDefaults") {
            out.insert_str(pos, "<w:updateFields w:val=\"true\"/>");
        } else if let Some(pos) = out.find("</w:settings>") {
            out.insert_str(pos, "<w:updateFields w:val=\"true\"/>");
        }
    }
    out
}

/// 删除自闭合元素中含 needle 的那些（清冗余部件时同步清 content-types 与 rels 引用）
fn remove_elements_containing(xml: &str, tag: &str, needle: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    let open = format!("<{tag} ");
    while let Some(start) = rest.find(&open) {
        let Some(end_rel) = rest[start..].find("/>") else { break };
        let elem = &rest[start..start + end_rel + 2];
        out.push_str(&rest[..start]);
        if !elem.contains(needle) {
            out.push_str(elem);
        }
        rest = &rest[start + end_rel + 2..];
    }
    out.push_str(rest);
    out
}

/// 以母版包为底生成：版式部件原样保留，内容/页眉/页脚/属性/设置换新，
/// 母版自带的追踪属性与空脚注部件剔除（customXml/glossary 是封面数据绑定依赖，保留）
pub fn build_docx(model: &DocModel, _style: &StylePreset) -> Result<Vec<u8>, String> {
    const DROP_PARTS: &[&str] = &["docProps/custom.xml", "word/footnotes.xml", "word/endnotes.xml"];
    let mut archive = zip::ZipArchive::new(Cursor::new(TEMPLATE_DOCX))
        .map_err(|e| format!("母版打开失败：{e}"))?;
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().to_string();
        if DROP_PARTS.contains(&name.as_str()) {
            continue;
        }
        let mut data = Vec::new();
        entry.read_to_end(&mut data).map_err(|e| e.to_string())?;
        let data = match name.as_str() {
            "word/document.xml" => {
                transform_document(&String::from_utf8_lossy(&data), model)?.into_bytes()
            }
            "word/header4.xml" => {
                let mut h = transform_header(&String::from_utf8_lossy(&data), model);
                let st = model.settings.clone().unwrap_or_default();
                if (st.header_size - 14.0).abs() > 0.01 {
                    // 页眉标题字号：标题段内的 sz 28 替换为设定值
                    if let Some(pos) = h.find(&esc(&model.meta.title)) {
                        let head = h[..pos].to_string();
                        let tail = h[pos..].to_string();
                        let sz = (st.header_size * 2.0) as i64;
                        let head = head.replacen("<w:sz w:val=\"28\"/>",
                            &format!("<w:sz w:val=\"{sz}\"/>"), 2);
                        h = format!("{head}{tail}");
                    }
                }
                h.into_bytes()
            }
            "word/footer4.xml" => {
                let mut f = String::from_utf8_lossy(&data).to_string();
                let st = model.settings.clone().unwrap_or_default();
                if (st.footer_size - 12.0).abs() > 0.01 {
                    let sz = (st.footer_size * 2.0) as i64;
                    f = f.replace("<w:sz w:val=\"24\"/>", &format!("<w:sz w:val=\"{sz}\"/>"));
                }
                f.into_bytes()
            }
            "docProps/core.xml" => {
                transform_core(&String::from_utf8_lossy(&data), model).into_bytes()
            }
            "docProps/app.xml" => transform_app(model).into_bytes(),
            "word/settings.xml" => {
                transform_settings(&String::from_utf8_lossy(&data)).into_bytes()
            }
            "[Content_Types].xml" => {
                let mut x = String::from_utf8_lossy(&data).to_string();
                for part in DROP_PARTS {
                    x = remove_elements_containing(&x, "Override", &format!("PartName=\"/{part}\""));
                }
                x.into_bytes()
            }
            "_rels/.rels" | "word/_rels/document.xml.rels" => {
                let mut x = String::from_utf8_lossy(&data).to_string();
                for target in ["docProps/custom.xml", "footnotes.xml", "endnotes.xml"] {
                    x = remove_elements_containing(
                        &x,
                        "Relationship",
                        &format!("Target=\"{target}\""),
                    );
                }
                x.into_bytes()
            }
            "customXml/item1.xml" => {
                // 封面属性数据绑定里的公司英文名与界面同步
                let x = String::from_utf8_lossy(&data).to_string();
                let en = model.meta.company_en.trim();
                if en.is_empty() {
                    data
                } else if let (Some(a), Some(b)) = (
                    x.find("<CompanyAddress>"),
                    x.find("</CompanyAddress>"),
                ) {
                    format!(
                        "{}<CompanyAddress>{}</CompanyAddress>{}",
                        &x[..a],
                        esc(en),
                        &x[b + "</CompanyAddress>".len()..]
                    )
                    .into_bytes()
                } else {
                    data
                }
            }
            _ => data,
        };
        zip.start_file(&name, opts).map_err(|e| e.to_string())?;
        zip.write_all(&data).map_err(|e| e.to_string())?;
    }
    let cursor = zip.finish().map_err(|e| e.to_string())?;
    Ok(cursor.into_inner())
}

// ---------------- 导入已有 DOCX ----------------

fn read_zip_entry(path: &std::path::Path, name: &str) -> Option<String> {
    let file = std::fs::File::open(path).ok()?;
    let mut zip = zip::ZipArchive::new(file).ok()?;
    let mut entry = zip.by_name(name).ok()?;
    let mut s = String::new();
    entry.read_to_string(&mut s).ok()?;
    Some(s)
}

fn attr_val(e: &quick_xml::events::BytesStart, key: &[u8]) -> Option<String> {
    for a in e.attributes().flatten() {
        if a.key.as_ref() == key {
            return a.unescape_value().ok().map(|v| v.into_owned());
        }
    }
    None
}

/// styleId -> 样式名
fn parse_style_names(xml: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut reader = quick_xml::Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut current_id: Option<String> = None;
    loop {
        match reader.read_event() {
            Ok(quick_xml::events::Event::Start(e)) => {
                if e.name().as_ref() == b"w:style" {
                    current_id = attr_val(&e, b"w:styleId");
                } else if e.name().as_ref() == b"w:name" {
                    if let (Some(id), Some(name)) = (&current_id, attr_val(&e, b"w:val")) {
                        map.insert(id.clone(), name);
                    }
                }
            }
            Ok(quick_xml::events::Event::Empty(e)) => {
                if e.name().as_ref() == b"w:name" {
                    if let (Some(id), Some(name)) = (&current_id, attr_val(&e, b"w:val")) {
                        map.insert(id.clone(), name);
                    }
                }
            }
            Ok(quick_xml::events::Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    map
}

fn heading_level_of(style_name: &str) -> Option<usize> {
    let n = style_name.to_lowercase();
    for lvl in 1..=4usize {
        if n == format!("heading {lvl}") || n == format!("标题 {lvl}") || n == format!("标题{lvl}") {
            return Some(lvl);
        }
    }
    None
}

pub fn import_docx(path: &std::path::Path) -> Result<DocModel, String> {
    let document = read_zip_entry(path, "word/document.xml")
        .ok_or_else(|| "不是有效的 DOCX 文件（缺 word/document.xml）".to_string())?;
    let style_names = read_zip_entry(path, "word/styles.xml")
        .map(|x| parse_style_names(&x))
        .unwrap_or_default();
    let core = read_zip_entry(path, "docProps/core.xml").unwrap_or_default();

    let mut blocks: Vec<Block> = Vec::new();
    let mut seq = 0usize;
    let mut next_id = move || {
        seq += 1;
        format!("imp{seq}")
    };

    let mut reader = quick_xml::Reader::from_str(&document);
    reader.config_mut().trim_text(false);
    let mut sdt_depth = 0i32; // 封面/目录常包在 sdt 里，跳过
    let mut tbl_depth = 0i32;
    let mut cur_style: Option<String> = None;
    let mut cur_text = String::new();
    let mut in_para = false;
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut cur_cell: Vec<String> = Vec::new();
    let mut in_cell = false;

    loop {
        match reader.read_event() {
            Ok(quick_xml::events::Event::Start(e)) => match e.name().as_ref() {
                b"w:sdt" => sdt_depth += 1,
                b"w:tbl" if sdt_depth == 0 => {
                    tbl_depth += 1;
                    if tbl_depth == 1 {
                        rows = Vec::new();
                    }
                }
                b"w:tr" if tbl_depth == 1 => cur_row = Vec::new(),
                b"w:tc" if tbl_depth == 1 => {
                    in_cell = true;
                    cur_cell = Vec::new();
                }
                b"w:p" if sdt_depth == 0 => {
                    in_para = true;
                    cur_style = None;
                    cur_text = String::new();
                }
                b"w:pStyle" if in_para => cur_style = attr_val(&e, b"w:val"),
                _ => {}
            },
            Ok(quick_xml::events::Event::Empty(e)) => match e.name().as_ref() {
                b"w:pStyle" if in_para => cur_style = attr_val(&e, b"w:val"),
                b"w:br" if in_para => cur_text.push('\n'),
                b"w:tab" if in_para => cur_text.push('　'),
                _ => {}
            },
            Ok(quick_xml::events::Event::Text(t)) => {
                if in_para && sdt_depth == 0 {
                    if let Ok(s) = t.unescape() {
                        cur_text.push_str(&s);
                    }
                }
            }
            Ok(quick_xml::events::Event::End(e)) => match e.name().as_ref() {
                b"w:sdt" => sdt_depth = (sdt_depth - 1).max(0),
                b"w:p" if in_para && sdt_depth == 0 => {
                    in_para = false;
                    let text = cur_text.trim().to_string();
                    if in_cell && tbl_depth == 1 {
                        if !text.is_empty() {
                            cur_cell.push(text);
                        }
                    } else if tbl_depth == 0 && !text.is_empty() {
                        let style_name = cur_style
                            .as_ref()
                            .and_then(|id| style_names.get(id))
                            .cloned()
                            .unwrap_or_default();
                        let kind = match heading_level_of(&style_name) {
                            Some(1) if text.starts_with("附录") => "appendix",
                            Some(lvl) => match lvl {
                                1 => "h1",
                                2 => "h2",
                                3 => "h3",
                                _ => "h4",
                            },
                            None if style_name.to_lowercase().contains("caption")
                                || style_name.contains("题注") =>
                            {
                                "caption"
                            }
                            None => "p",
                        };
                        let text = if kind == "appendix" {
                            // 去掉「附录A」前缀，生成时自动加回
                            let stripped = text.trim_start_matches("附录");
                            stripped
                                .trim_start_matches(|c: char| c.is_ascii_alphabetic())
                                .trim()
                                .to_string()
                        } else {
                            text
                        };
                        blocks.push(Block {
                            id: next_id(),
                            kind: kind.to_string(),
                            text,
                            caption: None,
                            rows: None,
                            ordered: None, list_style: None, flow: None, col_widths: None, row_heights: None, table_width: None, sheet_name: None, font_family: None, font_size: None,
                        });
                    }
                }
                b"w:tc" if tbl_depth == 1 => {
                    in_cell = false;
                    cur_row.push(cur_cell.join("\n"));
                }
                b"w:tr" if tbl_depth == 1 => rows.push(std::mem::take(&mut cur_row)),
                b"w:tbl" if sdt_depth == 0 => {
                    tbl_depth -= 1;
                    if tbl_depth == 0 && !rows.is_empty() {
                        // 前一段若是表题（表1 xxx / caption 样式），并入表格
                        let mut caption = String::new();
                        if let Some(last) = blocks.last() {
                            let is_caption = last.kind == "caption"
                                || (last.kind == "p"
                                    && last.text.starts_with('表')
                                    && last.text.len() < 80);
                            if is_caption {
                                let t = blocks.pop().unwrap().text;
                                caption = t
                                    .trim_start_matches('表')
                                    .trim_start_matches(|c: char| {
                                        c.is_ascii_alphanumeric() || c == '.'
                                    })
                                    .trim()
                                    .to_string();
                            }
                        }
                        blocks.push(Block {
                            id: next_id(),
                            kind: "table".to_string(),
                            text: String::new(),
                            caption: Some(caption),
                            rows: Some(std::mem::take(&mut rows)),
                            ordered: None, list_style: None, flow: None, col_widths: None, row_heights: None, table_width: None, sheet_name: None, font_family: None, font_size: None,
                        });
                    }
                }
                _ => {}
            },
            Ok(quick_xml::events::Event::Eof) => break,
            Err(e) => return Err(format!("解析 DOCX 失败：{e}")),
            _ => {}
        }
    }
    // 残留 caption 块转正文
    for blk in blocks.iter_mut() {
        if blk.kind == "caption" {
            blk.kind = "p".to_string();
        }
    }

    let pick = |tag: &str| -> String {
        let open = format!("<{tag}>");
        let close = format!("</{tag}>");
        core.split(&open)
            .nth(1)
            .and_then(|s| s.split(&close).next())
            .unwrap_or("")
            .trim()
            .to_string()
    };
    let title = pick("dc:title");
    let doc_no = pick("dc:subject");
    let doc_type = if doc_no.contains("WI") {
        "作业指导书"
    } else if doc_no.contains("QP") {
        "程序文件"
    } else {
        "程序文件"
    }
    .to_string();

    Ok(DocModel {
        meta: Meta {
            doc_no,
            title,
            doc_type,
            version: "1.0".to_string(),
            department: String::new(),
            effective_date: String::new(),
            author: String::new(),
            reviewer: String::new(),
            approver: String::new(),
            company: "东莞市荃鼎医疗用品有限公司".to_string(),
            company_en: "Dongguan Quanding Medical Supplies Co., Ltd".to_string(),
            revisions: Vec::new(),
        },
        style_id: "quanding".to_string(),
        blocks,
        settings: None,
    })
}
