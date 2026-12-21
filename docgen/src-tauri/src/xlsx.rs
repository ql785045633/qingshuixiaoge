//! Excel 模块（纯 Rust 自包含，不调用 Office/WPS/任何系统组件）：
//! 生成真 xlsx（公式、列宽、行高、表头样式）、导入 xlsx 回到生成器、公式计算。

use crate::docx::Block;
use std::collections::HashSet;
use std::io::{Cursor, Read, Write};

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn col_name(mut c: usize) -> String {
    let mut out = String::new();
    c += 1;
    while c > 0 {
        let m = (c - 1) % 26;
        out.insert(0, (b'A' + m as u8) as char);
        c = (c - 1) / 26;
    }
    out
}

fn cell_ref(s: &str) -> Option<(usize, usize)> {
    let s = s.trim().replace('$', "");
    let split = s.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = s.split_at(split);
    if letters.is_empty() || digits.is_empty() { return None; }
    let mut c = 0usize;
    for ch in letters.chars() {
        if !ch.is_ascii_alphabetic() { return None; }
        c = c * 26 + (ch.to_ascii_uppercase() as usize - 64);
    }
    Some((digits.parse::<usize>().ok()? - 1, c - 1))
}

pub fn eval_cell(rows: &[Vec<String>], r: usize, c: usize, seen: &mut HashSet<(usize, usize)>) -> String {
    let raw = rows.get(r).and_then(|row| row.get(c)).cloned().unwrap_or_default();
    if !raw.starts_with('=') { return raw; }
    if !seen.insert((r, c)) { return "#循环引用".to_string(); }
    match eval_formula(&raw[1..], rows, seen) {
        Some(v) => {
            if v.fract() == 0.0 { format!("{}", v as i64) }
            else { format!("{}", (v * 10000.0).round() / 10000.0) }
        }
        None => "#公式错误".to_string(),
    }
}

fn num_at(rows: &[Vec<String>], r: usize, c: usize, seen: &HashSet<(usize, usize)>) -> f64 {
    eval_cell(rows, r, c, &mut seen.clone()).parse().unwrap_or(0.0)
}

fn eval_formula(expr: &str, rows: &[Vec<String>], seen: &HashSet<(usize, usize)>) -> Option<f64> {
    let chars: Vec<char> = expr.chars().collect();
    let mut i = 0usize;
    fn parse_expr(chars: &[char], i: &mut usize, rows: &[Vec<String>], seen: &HashSet<(usize, usize)>) -> Option<f64> {
        let mut v = parse_term(chars, i, rows, seen)?;
        while *i < chars.len() && (chars[*i] == '+' || chars[*i] == '-') {
            let op = chars[*i]; *i += 1;
            let t = parse_term(chars, i, rows, seen)?;
            v = if op == '+' { v + t } else { v - t };
        }
        Some(v)
    }
    fn parse_term(chars: &[char], i: &mut usize, rows: &[Vec<String>], seen: &HashSet<(usize, usize)>) -> Option<f64> {
        let mut v = parse_factor(chars, i, rows, seen)?;
        while *i < chars.len() && (chars[*i] == '*' || chars[*i] == '/') {
            let op = chars[*i]; *i += 1;
            let t = parse_factor(chars, i, rows, seen)?;
            v = if op == '*' { v * t } else { v / t };
        }
        Some(v)
    }
    fn parse_factor(chars: &[char], i: &mut usize, rows: &[Vec<String>], seen: &HashSet<(usize, usize)>) -> Option<f64> {
        while *i < chars.len() && chars[*i] == ' ' { *i += 1; }
        if *i >= chars.len() { return None; }
        if chars[*i] == '(' {
            *i += 1;
            let v = parse_expr(chars, i, rows, seen)?;
            if *i < chars.len() && chars[*i] == ')' { *i += 1; }
            return Some(v);
        }
        if chars[*i] == '-' { *i += 1; return Some(-parse_factor(chars, i, rows, seen)?); }
        let rest: String = chars[*i..].iter().collect();
        for fname in ["SUM", "AVERAGE", "MAX", "MIN", "COUNT"] {
            if rest.to_uppercase().starts_with(fname) {
                let after = rest[fname.len()..].trim_start();
                if after.starts_with('(') {
                    *i += fname.len() + (rest[fname.len()..].len() - after.len()) + 1;
                    let mut vals: Vec<f64> = Vec::new();
                    loop {
                        while *i < chars.len() && chars[*i] == ' ' { *i += 1; }
                        // 区域 A1:B3
                        let save = *i;
                        let mut j = *i;
                        while j < chars.len() && (chars[j].is_ascii_alphanumeric() || chars[j] == '$') { j += 1; }
                        let first: String = chars[*i..j].iter().collect();
                        let mut k = j;
                        while k < chars.len() && chars[k] == ' ' { k += 1; }
                        if k < chars.len() && chars[k] == ':' {
                            let mut m = k + 1;
                            while m < chars.len() && chars[m] == ' ' { m += 1; }
                            let start2 = m;
                            while m < chars.len() && (chars[m].is_ascii_alphanumeric() || chars[m] == '$') { m += 1; }
                            let second: String = chars[start2..m].iter().collect();
                            if let (Some(a), Some(b)) = (cell_ref(&first), cell_ref(&second)) {
                                for r in a.0.min(b.0)..=a.0.max(b.0) {
                                    for c in a.1.min(b.1)..=a.1.max(b.1) {
                                        vals.push(num_at(rows, r, c, seen));
                                    }
                                }
                                *i = m;
                            } else { return None; }
                        } else {
                            *i = save;
                            vals.push(parse_expr(chars, i, rows, seen)?);
                        }
                        while *i < chars.len() && chars[*i] == ' ' { *i += 1; }
                        if *i < chars.len() && chars[*i] == ',' { *i += 1; continue; }
                        if *i < chars.len() && chars[*i] == ')' { *i += 1; }
                        break;
                    }
                    return Some(match fname {
                        "SUM" => vals.iter().sum(),
                        "COUNT" => vals.len() as f64,
                        "MAX" => vals.iter().cloned().fold(f64::MIN, f64::max),
                        "MIN" => vals.iter().cloned().fold(f64::MAX, f64::min),
                        _ => vals.iter().sum::<f64>() / vals.len().max(1) as f64,
                    });
                }
            }
        }
        // 单元格引用
        let mut j = *i;
        while j < chars.len() && (chars[j].is_ascii_alphanumeric() || chars[j] == '$') { j += 1; }
        let token: String = chars[*i..j].iter().collect();
        if let Some((r, c)) = cell_ref(&token) {
            *i = j;
            return Some(num_at(rows, r, c, seen));
        }
        // 数字
        let mut j = *i;
        while j < chars.len() && (chars[j].is_ascii_digit() || chars[j] == '.') { j += 1; }
        if j > *i {
            let token: String = chars[*i..j].iter().collect();
            *i = j;
            return token.parse().ok();
        }
        None
    }
    parse_expr(&chars, &mut i, rows, seen)
}

/// 生成 xlsx：公式保留为 Excel 公式并带缓存计算值，列宽/行高/表头样式同步
pub fn build_xlsx(blk: &Block) -> Result<Vec<u8>, String> {
    let rows = blk.rows.clone().unwrap_or_default();
    let cols = rows.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
    let sheet_name = blk.sheet_name.clone().unwrap_or_else(|| "Sheet1".to_string());
    let widths: Vec<f64> = match &blk.col_widths {
        Some(w) if w.len() == cols => w.clone(),
        _ => vec![1.0 / cols as f64; cols],
    };
    let mut cols_xml = String::new();
    for (i, w) in widths.iter().enumerate() {
        let width = (w * 110.0).max(6.0); // 比例换算为 Excel 列宽单位
        cols_xml.push_str(&format!("<col min=\"{}\" max=\"{}\" width=\"{:.1}\" customWidth=\"1\"/>", i + 1, i + 1, width));
    }
    let mut rows_xml = String::new();
    for (r, row) in rows.iter().enumerate() {
        let ht = blk.row_heights.as_ref().and_then(|v| v.get(r))
            .map(|h| format!(" ht=\"{h}\" customHeight=\"1\"")).unwrap_or_default();
        rows_xml.push_str(&format!("<row r=\"{}\"{}>", r + 1, ht));
        for c in 0..cols {
            let raw = row.get(c).cloned().unwrap_or_default();
            let addr = format!("{}{}", col_name(c), r + 1);
            let style = if r == 0 { 1 } else { 2 };
            if raw.starts_with('=') {
                let cached = eval_cell(&rows, r, c, &mut HashSet::new());
                rows_xml.push_str(&format!(
                    "<c r=\"{addr}\" s=\"{style}\"><f>{}</f><v>{}</v></c>",
                    esc(&raw[1..]), esc(&cached)));
            } else if let Ok(n) = raw.parse::<f64>() {
                if !raw.trim().is_empty() {
                    rows_xml.push_str(&format!("<c r=\"{addr}\" s=\"{style}\"><v>{n}</v></c>"));
                } else {
                    rows_xml.push_str(&format!("<c r=\"{addr}\" s=\"{style}\"/>"));
                }
            } else if raw.is_empty() {
                rows_xml.push_str(&format!("<c r=\"{addr}\" s=\"{style}\"/>"));
            } else {
                rows_xml.push_str(&format!(
                    "<c r=\"{addr}\" s=\"{style}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                    esc(&raw)));
            }
        }
        rows_xml.push_str("</row>");
    }
    let sheet = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
<sheetViews><sheetView workbookViewId=\"0\"/></sheetViews>\
<sheetFormatPr defaultRowHeight=\"15\"/><cols>{cols_xml}</cols><sheetData>{rows_xml}</sheetData></worksheet>");
    let workbook = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" \
xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
<sheets><sheet name=\"{}\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>", esc(&sheet_name));
    let ffont = blk.font_family.clone().unwrap_or_else(|| "MiSans".to_string());
    let fsz = blk.font_size.unwrap_or(11.0);
    let styles = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
<fonts count=\"2\"><font><sz val=\"{fsz}\"/><name val=\"{ffont}\"/></font>\
<font><b/><sz val=\"{fsz}\"/><name val=\"{ffont}\"/></font></fonts>\
<fills count=\"3\"><fill><patternFill patternType=\"none\"/></fill>\
<fill><patternFill patternType=\"gray125\"/></fill>\
<fill><patternFill patternType=\"solid\"><fgColor rgb=\"FFDCE9F5\"/></patternFill></fill></fills>\
<borders count=\"2\"><border/><border>\
<left style=\"thin\"><color rgb=\"FFB9C6D6\"/></left><right style=\"thin\"><color rgb=\"FFB9C6D6\"/></right>\
<top style=\"thin\"><color rgb=\"FFB9C6D6\"/></top><bottom style=\"thin\"><color rgb=\"FFB9C6D6\"/></bottom></border></borders>\
<cellXfs count=\"3\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/>\
<xf numFmtId=\"0\" fontId=\"1\" fillId=\"2\" borderId=\"1\" applyFont=\"1\" applyFill=\"1\" applyBorder=\"1\"/>\
<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"1\" applyBorder=\"1\"/></cellXfs></styleSheet>");
    let content_types = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
<Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>\
<Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/></Types>";
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>";
    let wb_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/>\
<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/></Relationships>";
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in [
        ("[Content_Types].xml", content_types),
        ("_rels/.rels", rels),
        ("xl/workbook.xml", &workbook),
        ("xl/_rels/workbook.xml.rels", wb_rels),
        ("xl/worksheets/sheet1.xml", &sheet),
        ("xl/styles.xml", &styles),
    ] {
        zip.start_file(name, opts).map_err(|e| e.to_string())?;
        zip.write_all(data.as_bytes()).map_err(|e| e.to_string())?;
    }
    Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
}

/// 导入 xlsx：解析第一个工作表（共享字符串/内联字符串/公式/数值、列宽行高）
pub fn import_xlsx(path: &std::path::Path) -> Result<Block, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("不是有效的 xlsx：{e}"))?;
    let read = |zip: &mut zip::ZipArchive<std::fs::File>, name: &str| -> Option<String> {
        let mut entry = zip.by_name(name).ok()?;
        let mut s = String::new();
        entry.read_to_string(&mut s).ok()?;
        Some(s)
    };
    // 共享字符串
    let mut shared: Vec<String> = Vec::new();
    if let Some(xml) = read(&mut zip, "xl/sharedStrings.xml") {
        for si in xml.split("<si>").skip(1) {
            let mut text = String::new();
            let mut rest = si;
            while let Some(start) = rest.find("<t") {
                if let Some(gt) = rest[start..].find('>') {
                    let after = &rest[start + gt + 1..];
                    if let Some(end) = after.find("</t>") {
                        text.push_str(&unescape(&after[..end]));
                        rest = &after[end + 4..];
                        continue;
                    }
                }
                break;
            }
            shared.push(text);
        }
    }
    let sheet_name = read(&mut zip, "xl/workbook.xml")
        .and_then(|xml| {
            let pos = xml.find("name=\"")?;
            let rest = &xml[pos + 6..];
            Some(unescape(&rest[..rest.find('"')?]))
        })
        .unwrap_or_else(|| "Sheet1".to_string());
    // 第一个工作表文件
    let sheet_file = (1..=9)
        .map(|i| format!("xl/worksheets/sheet{i}.xml"))
        .find(|name| zip.by_name(name).is_ok())
        .ok_or("xlsx 里找不到工作表")?;
    let xml = read(&mut zip, &sheet_file).ok_or("工作表读取失败")?;
    // 列宽
    let mut col_widths: Vec<f64> = Vec::new();
    if let Some(cols_start) = xml.find("<cols>") {
        if let Some(cols_end) = xml[cols_start..].find("</cols>") {
            let cols_xml = &xml[cols_start..cols_start + cols_end];
            for col in cols_xml.split("<col ").skip(1) {
                if let Some(w) = attr(col, "width") {
                    col_widths.push(w.parse().unwrap_or(10.0));
                }
            }
        }
    }
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row_heights: Vec<f64> = Vec::new();
    for row_xml in xml.split("<row").skip(1) {
        let row_end = row_xml.find("</row>").unwrap_or(row_xml.len());
        let row_xml = &row_xml[..row_end];
        row_heights.push(attr(row_xml, "ht").and_then(|v| v.parse().ok()).unwrap_or(0.0));
        let mut row: Vec<String> = Vec::new();
        for cell in row_xml.split("<c ").skip(1) {
            let addr = attr(cell, "r").unwrap_or_default();
            let (_, c) = cell_ref(&addr).unwrap_or((0, row.len()));
            while row.len() < c { row.push(String::new()); }
            let t = attr(cell, "t").unwrap_or_default();
            let formula = between(cell, "<f>", "</f>").or_else(|| between(cell, "<f ", "</f>"));
            let value = if let Some(f) = formula {
                let f = f.split('>').last().unwrap_or("").to_string();
                format!("={}", unescape(&f))
            } else if t == "s" {
                between(cell, "<v>", "</v>")
                    .and_then(|v| v.trim().parse::<usize>().ok())
                    .and_then(|i| shared.get(i).cloned())
                    .unwrap_or_default()
            } else if t == "inlineStr" || t == "str" {
                between(cell, "<t", "</t>")
                    .map(|x| unescape(x.split('>').last().unwrap_or("")))
                    .unwrap_or_default()
            } else {
                between(cell, "<v>", "</v>").map(|v| unescape(v.trim())).unwrap_or_default()
            };
            if row.len() == c { row.push(value); } else { row[c] = value; }
        }
        rows.push(row);
    }
    while rows.last().map(|r| r.iter().all(|c| c.is_empty())).unwrap_or(false) {
        rows.pop();
        row_heights.pop();
    }
    let cols = rows.iter().map(|r| r.len()).max().unwrap_or(1);
    let col_widths = if col_widths.len() >= cols {
        let sum: f64 = col_widths[..cols].iter().sum();
        Some(col_widths[..cols].iter().map(|w| w / sum).collect())
    } else { None };
    Ok(Block {
        id: "xlsx-import".to_string(),
        kind: "sheet".to_string(),
        text: String::new(),
        caption: Some(sheet_name.clone()),
        rows: Some(rows),
        ordered: None, list_style: None,
        flow: None,
        col_widths,
        row_heights: Some(row_heights),
        table_width: None,
        sheet_name: Some(sheet_name),
        font_family: None,
        font_size: None,
    })
}

fn attr(xml: &str, name: &str) -> Option<String> {
    let pat = format!("{name}=\"");
    let pos = xml.find(&pat)?;
    let rest = &xml[pos + pat.len()..];
    Some(rest[..rest.find('"')?].to_string())
}
fn between<'a>(xml: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let s = xml.find(start)? + start.len();
    let e = xml[s..].find(end)? + s;
    Some(&xml[s..e])
}
fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"")
        .replace("&apos;", "'").replace("&amp;", "&")
}
