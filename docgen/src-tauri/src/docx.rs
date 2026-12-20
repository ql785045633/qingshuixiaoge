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
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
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
fn data_table(rows: &[Vec<String>]) -> String {
    if rows.is_empty() {
        return String::new();
    }
    let cols = rows.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
    let total: i64 = 9638;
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
    let sum: f64 = weights.iter().sum();
    let widths: Vec<i64> = weights
        .iter()
        .map(|w| ((total as f64 * w / sum) as i64).max(560))
        .collect();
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
                paras.push_str(&para(None, &content, ""));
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

fn body_xml(model: &DocModel) -> (String, Vec<HeadingInfo>) {
    let mut out = String::new();
    let mut headings: Vec<HeadingInfo> = Vec::new();
    let mut counters = [0usize; 4];
    let mut appendix_idx: i64 = -1;
    let mut table_count = 0;
    let mut appendix_table_count = 0;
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
                headings.push(HeadingInfo {
                    num,
                    text: blk.text.clone(),
                    lvl,
                    bookmark: bookmark.clone(),
                });
                out.push_str(&format!(
                    "<w:p><w:pPr><w:pStyle w:val=\"{}\"/><w:rPr><w:rFonts w:hint=\"eastAsia\"/></w:rPr></w:pPr>\
<w:bookmarkStart w:id=\"{bookmark_seq}\" w:name=\"{bookmark}\"/>{}\
<w:bookmarkEnd w:id=\"{bookmark_seq}\"/></w:p>",
                    style_of(lvl),
                    runs(&blk.text)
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
                    let prefix = if blk.ordered.unwrap_or(false) {
                        format!("（{}）", i + 1)
                    } else {
                        "·　".to_string()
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
                out.push_str(&data_table(blk.rows.as_deref().unwrap_or(&[])));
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
        // TOC2 条目的制表位与缩进与母版条目一致（TOC1 已在样式中定义）
        let tabs = if style == "TOC2" {
            "<w:tabs><w:tab w:val=\"left\" w:pos=\"1260\"/>\
<w:tab w:val=\"right\" w:leader=\"dot\" w:pos=\"9628\"/></w:tabs><w:ind w:left=\"480\"/>"
        } else {
            ""
        };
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

    Ok(format!("{new_prefix}{body}{sect}"))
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

fn transform_core(xml: &str, model: &DocModel) -> String {
    xml.replace(TPL_TITLE, &esc(&model.meta.title))
        .replace(TPL_DOC_NO, &esc(&model.meta.doc_no))
}

/// 以母版包为底生成：所有部件原样保留，仅 document/header4/core 三处换内容
pub fn build_docx(model: &DocModel, _style: &StylePreset) -> Result<Vec<u8>, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(TEMPLATE_DOCX))
        .map_err(|e| format!("母版打开失败：{e}"))?;
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().to_string();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).map_err(|e| e.to_string())?;
        let data = match name.as_str() {
            "word/document.xml" => {
                transform_document(&String::from_utf8_lossy(&data), model)?.into_bytes()
            }
            "word/header4.xml" => {
                transform_header(&String::from_utf8_lossy(&data), model).into_bytes()
            }
            "docProps/core.xml" => {
                transform_core(&String::from_utf8_lossy(&data), model).into_bytes()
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
                            ordered: None,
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
                            ordered: None,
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
    })
}
