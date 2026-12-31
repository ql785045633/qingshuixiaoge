// v0.7.0 最后一批：表单模板编辑 / Excel 导出 / PDF 打印 / CSV 导入导出 /
// 备份恢复清空演示 / 仪表台预警 / 预置补齐。口径权威 Go 版 main.go/index.html/xlsx.go。
// 种子全量数据（物料/签名/设备）不进公开仓库：运行时从 exe/db 同目录
// qd_erp_seed.db 读取补齐（交付 zip 内附），无种子文件时跳过并如实提示。
use super::*;
use std::collections::{HashMap, HashSet};

// ---------- 表单模板（Go defaultTemplates / templatesOrDefault / apiTemplates） ----------
pub(crate) const PAGE_SIZES: [(&str, f64, f64); 8] = [
    ("A4纵向", 210.0, 297.0),
    ("A4横向", 297.0, 210.0),
    ("A5纵向", 148.0, 210.0),
    ("针式241整页(241×279)", 241.0, 279.0),
    ("针式241二等分(241×140)", 241.0, 140.0),
    ("针式241三等分(241×93)", 241.0, 93.0),
    ("针式120×140", 120.0, 140.0),
    ("针式190×140", 190.0, 140.0),
];
pub(crate) fn page_dims(page_size: &str) -> (f64, f64) {
    PAGE_SIZES.iter().find(|(n, _, _)| *n == page_size)
        .map(|(_, w, h)| (*w, *h)).unwrap_or((210.0, 297.0))
}
fn tpl_col(header: &str, field: &str, width: f64) -> Value {
    serde_json::json!({"header": header, "field": field, "width": width})
}
fn tpl_info(label: &str, field: &str) -> Value {
    serde_json::json!({"label": label, "field": field})
}
pub(crate) fn default_cols(kind: &str) -> Vec<Value> {
    match kind {
        "notice" => vec![
            tpl_col("序号", "no", 4.26), tpl_col("产品编号", "item_code", 13.71),
            tpl_col("产品名称", "item_name", 12.9),
            tpl_col("带扣/带线/其他规格描述", "spec_desc", 23.42),
            tpl_col("凝胶规格", "gel_spec", 7.65), tpl_col("基材规格&颜色", "substrate", 8.06),
            tpl_col("订单数量", "qty_uom", 7.03), tpl_col("订单交期", "due_date", 9.03),
            tpl_col("备注", "remark", 13.94),
        ],
        "workorder" => vec![
            tpl_col("序号", "no", 6.0), tpl_col("物料编码", "item_code", 18.0),
            tpl_col("物料名称", "item_name", 30.0), tpl_col("源仓库", "source_warehouse", 14.0),
            tpl_col("需求", "required_qty", 12.0), tpl_col("已领", "transferred_qty", 10.0),
            tpl_col("已耗", "consumed_qty", 10.0),
        ],
        "stockentry" => vec![
            tpl_col("序号", "no", 6.0), tpl_col("物料编码", "item_code", 18.0),
            tpl_col("物料名称", "item_name", 30.0), tpl_col("数量", "qty_uom", 12.0),
            tpl_col("源仓库", "source_warehouse", 14.0),
            tpl_col("目标仓库", "target_warehouse", 14.0), tpl_col("批次", "batch_no", 14.0),
        ],
        _ => vec![
            tpl_col("序号", "no", 5.1), tpl_col("物料编码", "code", 14.4),
            tpl_col("物料名称", "name", 47.6), tpl_col("单位", "uom", 9.6),
            tpl_col("单件用量", "qty", 11.3), tpl_col("备注", "remark", 12.0),
        ],
    }
}
pub(crate) fn default_infos(kind: &str) -> Vec<Value> {
    match kind {
        "notice" => vec![
            tpl_info("客户名称", "customer"), tpl_info("订单/合同号", "order_no"),
            tpl_info("业务员", "salesman"), tpl_info("日期", "date"),
        ],
        "workorder" => vec![
            tpl_info("工单号", "id"), tpl_info("产品", "production_item"),
            tpl_info("计划数量", "qty"), tpl_info("已完工", "produced_qty"),
        ],
        "stockentry" => vec![
            tpl_info("单据号", "id"), tpl_info("类型", "purpose"),
            tpl_info("日期", "posting_date"), tpl_info("工单", "work_order_id"),
        ],
        _ => vec![],
    }
}
pub(crate) fn default_templates() -> Vec<Value> {
    let co = "东莞市荃鼎医疗用品有限公司 Dongguan Quanding Medical Supplies Co.,Ltd";
    vec![
        serde_json::json!({"id":"TPL-NOTICE","kind":"notice","name":"生产通知单模板",
            "title":"生产通知单","form_no":"SZQD-F-069","version":"A/0","company":co,
            "font_size":13,"show_spare":true,"show_payment":true,"show_shipping":true,
            "show_freight":true,"show_sign":true,"page_size":"A4纵向","row_height":65,
            "cols":default_cols("notice"),"infos":default_infos("notice")}),
        serde_json::json!({"id":"TPL-WO","kind":"workorder","name":"生产工单模板",
            "title":"生产工单","form_no":"SZQD-F-070","version":"A/0","company":co,
            "font_size":13,"show_spare":true,"show_payment":true,"show_shipping":true,
            "show_freight":true,"show_sign":true,"page_size":"A4纵向","row_height":30,
            "cols":default_cols("workorder"),"infos":default_infos("workorder")}),
        serde_json::json!({"id":"TPL-SE","kind":"stockentry","name":"库存单据模板",
            "title":"库存单据","form_no":"SZQD-F-071","version":"A/0","company":co,
            "font_size":13,"show_spare":true,"show_payment":true,"show_shipping":true,
            "show_freight":true,"show_sign":true,"page_size":"A4纵向","row_height":30,
            "cols":default_cols("stockentry"),"infos":default_infos("stockentry")}),
        serde_json::json!({"id":"TPL-BOM","kind":"bom","name":"BOM物料清单模板",
            "title":"BOM物料清单","form_no":"QP-032 FM060","version":"Rev 1.0",
            "company":"东莞市荃鼎医疗用品有限公司","font_size":13,
            "show_spare":true,"show_payment":true,"show_shipping":true,
            "show_freight":true,"show_sign":true,"page_size":"A4横向","row_height":26,
            "cols":default_cols("bom")}),
    ]
}
/// Go templatesOrDefault：缺失种类补默认，空 page_size/row_height/cols 补默认；
/// 另含 Go load 的旧通知单列宽迁移（9 列且首列 4.5 -> 新列宽 + 行高 65）。
pub(crate) fn templates_or_default(raw: &HashMap<String, Vec<Value>>) -> Vec<Value> {
    let mut out: Vec<Value> = rows_of(raw, "templates").to_vec();
    for d in default_templates() {
        if !out.iter().any(|t| s(t, "kind") == s(&d, "kind")) {
            out.push(d);
        }
    }
    // 固定顺序：通知单 / 工单 / 库存单据 / BOM（清单展示稳定）
    let order = ["notice", "workorder", "stockentry", "bom"];
    out.sort_by_key(|t| order.iter().position(|k| *k == s(t, "kind")).unwrap_or(9));
    for t in out.iter_mut() {
        let kind = s(t, "kind");
        if kind == "notice" {
            let old = t.get("cols").and_then(|c| c.as_array())
                .map(|a| a.len() == 9 && a.first().map(|c| fnum(c, "width")) == Some(4.5))
                .unwrap_or(false);
            if old {
                if let Some(o) = t.as_object_mut() {
                    o.insert("cols".into(), Value::Array(default_cols("notice")));
                    o.insert("row_height".into(), serde_json::json!(65));
                }
            }
        }
        if let Some(o) = t.as_object_mut() {
            if s(&Value::Object(o.clone()), "page_size").is_empty() {
                o.insert("page_size".into(), Value::String(
                    if kind == "bom" { "A4横向".into() } else { "A4纵向".into() }));
            }
            if o.get("row_height").and_then(|x| x.as_f64()).unwrap_or(0.0) == 0.0 {
                o.insert("row_height".into(), serde_json::json!(30));
            }
            let cols_empty = o.get("cols").and_then(|c| c.as_array())
                .map(|a| a.is_empty()).unwrap_or(true);
            if cols_empty {
                o.insert("cols".into(), Value::Array(default_cols(&kind)));
                let infos = default_infos(&kind);
                if !infos.is_empty() {
                    o.insert("infos".into(), Value::Array(infos));
                }
            }
        }
    }
    out
}
pub(crate) fn template_of(raw: &HashMap<String, Vec<Value>>, kind: &str) -> Value {
    templates_or_default(raw).into_iter().find(|t| s(t, "kind") == kind)
        .unwrap_or_else(|| default_templates()[0].clone())
}
pub(crate) fn tpl_margins(tpl: &Value) -> (f64, f64, f64, f64) {
    // (left, right, top, bottom) mm；全 0 时同 Go pageSetupXML 默认 5/5/5/10
    let (ml, mr, mt, mb) = (fnum(tpl, "margin_left"), fnum(tpl, "margin_right"),
        fnum(tpl, "margin_top"), fnum(tpl, "margin_bottom"));
    if ml == 0.0 && mr == 0.0 && mt == 0.0 && mb == 0.0 {
        (5.0, 5.0, 5.0, 10.0)
    } else {
        (ml, mr, mt, mb)
    }
}
/// 保存模板：id/kind/name/version 与栏目参数引用（field/orig/custom）锁定原始值，
/// 只接受标题/编号/抬头/页面/字号/行高/边距/显隐/栏目文字/列宽/信息栏文字。
/// 列宽总和不超 100%（内容区），超出按比例缩放。返回保存后的模板。
pub(crate) fn save_template(raw: &mut HashMap<String, Vec<Value>>, work: &Value)
    -> Result<Value, String> {
    let id = s(work, "id");
    let mut all = templates_or_default(raw);
    let pos = all.iter().position(|t| s(t, "id") == id)
        .ok_or_else(|| format!("模板 {id} 不存在"))?;
    let orig = all[pos].clone();
    let kind = s(&orig, "kind");
    let mut t = work.clone();
    let o = t.as_object_mut().ok_or("模板格式不正确")?;
    o.insert("id".into(), Value::String(id.clone()));
    o.insert("kind".into(), Value::String(kind.clone()));
    for k in ["name", "version"] {
        match orig.get(k) {
            Some(v) => { o.insert(k.into(), v.clone()); }
            None => { o.remove(k); }
        }
    }
    let fs = o.get("font_size").and_then(|x| x.as_f64()).unwrap_or(13.0);
    if !(10.0..=20.0).contains(&fs) {
        o.insert("font_size".into(), serde_json::json!(13));
    }
    if !PAGE_SIZES.iter().any(|(n, _, _)| *n == s(work, "page_size")) {
        o.insert("page_size".into(), Value::String(
            if kind == "bom" { "A4横向".into() } else { "A4纵向".into() }));
    }
    for k in ["margin_top", "margin_bottom", "margin_left", "margin_right"] {
        if let Some(v) = o.get(k).and_then(|x| x.as_f64()) {
            o.insert(k.into(), serde_json::json!(v.clamp(0.0, 40.0)));
        }
    }
    // Go 版 font_size/row_height/title/info/header/footer_size 为 int，
    // 写浮点（如 65.0）会导致 Go 版整库读失败，一律整数落库
    for k in ["font_size", "title_size", "info_size", "header_size", "footer_size"] {
        if let Some(v) = o.get(k).and_then(|x| x.as_f64()) {
            o.insert(k.into(), serde_json::json!(v.round() as i64));
        }
    }
    if let Some(v) = o.get("row_height").and_then(|x| x.as_f64()) {
        o.insert("row_height".into(),
                 serde_json::json!(v.clamp(18.0, 90.0).round() as i64));
    }
    // 栏目：文字/列宽可改，参数引用锁定
    let orig_cols = orig.get("cols").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    let mut cols: Vec<Value> = Vec::new();
    for (i, oc) in orig_cols.iter().enumerate() {
        let wc = work.get("cols").and_then(|c| c.as_array())
            .and_then(|a| a.get(i)).cloned().unwrap_or_else(|| oc.clone());
        let mut c = oc.clone();
        if let Some(co) = c.as_object_mut() {
            let header = s(&wc, "header");
            if !header.trim().is_empty() {
                co.insert("header".into(), Value::String(header));
            }
            let w = fnum(&wc, "width");
            co.insert("width".into(), serde_json::json!(if w > 0.0 { w.max(2.0) } else { fnum(oc, "width") }));
        }
        cols.push(c);
    }
    let sum: f64 = cols.iter().map(|c| fnum(c, "width")).sum();
    if sum > 100.0 {
        for c in cols.iter_mut() {
            if let Some(co) = c.as_object_mut() {
                let w = fnum(&Value::Object(co.clone()), "width") * 100.0 / sum;
                co.insert("width".into(), serde_json::json!((w * 100.0).round() / 100.0));
            }
        }
    }
    o.insert("cols".into(), Value::Array(cols));
    let orig_infos = orig.get("infos").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    if !orig_infos.is_empty() {
        let mut infos: Vec<Value> = Vec::new();
        for (i, oi) in orig_infos.iter().enumerate() {
            let wi = work.get("infos").and_then(|c| c.as_array())
                .and_then(|a| a.get(i)).cloned().unwrap_or_else(|| oi.clone());
            let mut inf = oi.clone();
            if let Some(io) = inf.as_object_mut() {
                let label = s(&wi, "label");
                if !label.trim().is_empty() {
                    io.insert("label".into(), Value::String(label));
                }
            }
            infos.push(inf);
        }
        o.insert("infos".into(), Value::Array(infos));
    }
    all[pos] = t.clone();
    raw.insert("templates".into(), all);
    Ok(t)
}

// ---------- 纸面字段取值（Go index.html fieldVal / infoVal） ----------
pub(crate) fn field_val(raw: &HashMap<String, Vec<Value>>, row: &Value, field: &str,
                        idx: usize, col: Option<&Value>) -> String {
    match field {
        "custom" => col.map(|c| s(c, "custom")).unwrap_or_default(),
        "no" => {
            let n = s(row, "no");
            if n.is_empty() { format!("{}", idx + 1) } else { n }
        }
        "item_name" | "name" => {
            let code = {
                let c = s(row, "item_code");
                if c.is_empty() { s(row, "code") } else { c }
            };
            find_in(raw, "items", "code", &code).map(|v| s(v, "name")).unwrap_or_default()
        }
        "item_group" | "item_category" | "item_spec" | "item_uom" | "item_stock" => {
            let code = {
                let c = s(row, "item_code");
                if c.is_empty() { s(row, "code") } else { c }
            };
            if field == "item_stock" {
                let q: f64 = compute_bins(raw).iter()
                    .filter(|((c, _, _), _)| c == &code).map(|(_, (q, _, _))| *q).sum();
                return fmt_qty(q);
            }
            let key = &field["item_".len()..];
            find_in(raw, "items", "code", &code).map(|v| s(v, key)).unwrap_or_default()
        }
        "qty_uom" => format!("{}{}", fmt_qty(fnum(row, "qty")), s(row, "uom")),
        "due_date" => s(row, "due_date").replace('-', "."),
        "qty" | "required_qty" | "transferred_qty" | "consumed_qty" => fmt_qty(fnum(row, field)),
        _ => s(row, field),
    }
}
pub(crate) fn info_val(raw: &HashMap<String, Vec<Value>>, obj: &Value, field: &str,
                       inf: Option<&Value>) -> String {
    match field {
        "custom" => inf.map(|c| s(c, "custom")).unwrap_or_default(),
        "date" | "posting_date" | "planned_end" => s(obj, field).replace('-', "."),
        "purpose" => purpose_cn(&s(obj, "purpose")),
        "production_name" => find_in(raw, "items", "code", &s(obj, "production_item"))
            .map(|v| s(v, "name")).unwrap_or_default(),
        "product_name" => find_in(raw, "items", "code", &s(obj, "item_code"))
            .map(|v| s(v, "name")).unwrap_or_default(),
        _ if field.starts_with("customer_") => {
            let key = &field["customer_".len()..];
            find_in(raw, "customers", "name", &s(obj, "customer"))
                .map(|c| s(c, key)).unwrap_or_default()
        }
        _ => {
            for who in ["salesman", "maker", "auditor"] {
                if let Some(rest) = field.strip_prefix(&format!("{who}_")) {
                    if ["dept", "role", "phone"].contains(&rest) {
                        return find_in(raw, "people", "name", &s(obj, who))
                            .map(|p| s(p, rest)).unwrap_or_default();
                    }
                }
            }
            match obj.get(field) {
                Some(Value::Number(_)) => fmt_qty(fnum(obj, field)),
                _ => s(obj, field),
            }
        }
    }
}

// ---------- ZIP（stored，无压缩；OOXML 合法） ----------
fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, t) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB88320 ^ (c >> 1) } else { c >> 1 };
        }
        *t = c;
    }
    let mut crc = 0xFFFFFFFFu32;
    for &b in data {
        crc = table[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    crc ^ 0xFFFFFFFF
}
pub(crate) fn zip_store(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    for (name, data) in files {
        let offset = out.len() as u32;
        let crc = crc32(data);
        let nb = name.as_bytes();
        let mut lh = Vec::new();
        lh.extend_from_slice(&0x04034b50u32.to_le_bytes());
        lh.extend_from_slice(&20u16.to_le_bytes()); // version
        lh.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 flag
        lh.extend_from_slice(&0u16.to_le_bytes()); // stored
        lh.extend_from_slice(&0u16.to_le_bytes()); // time
        lh.extend_from_slice(&0x21u16.to_le_bytes()); // date 1980-01-01
        lh.extend_from_slice(&crc.to_le_bytes());
        lh.extend_from_slice(&(data.len() as u32).to_le_bytes());
        lh.extend_from_slice(&(data.len() as u32).to_le_bytes());
        lh.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        lh.extend_from_slice(&0u16.to_le_bytes());
        lh.extend_from_slice(nb);
        out.extend_from_slice(&lh);
        out.extend_from_slice(data);
        let mut ch = Vec::new();
        ch.extend_from_slice(&0x02014b50u32.to_le_bytes());
        ch.extend_from_slice(&20u16.to_le_bytes());
        ch.extend_from_slice(&20u16.to_le_bytes());
        ch.extend_from_slice(&0x0800u16.to_le_bytes());
        ch.extend_from_slice(&0u16.to_le_bytes());
        ch.extend_from_slice(&0u16.to_le_bytes());
        ch.extend_from_slice(&0x21u16.to_le_bytes());
        ch.extend_from_slice(&crc.to_le_bytes());
        ch.extend_from_slice(&(data.len() as u32).to_le_bytes());
        ch.extend_from_slice(&(data.len() as u32).to_le_bytes());
        ch.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        ch.extend_from_slice(&[0u8; 12]); // extra/comment/disk/attrs
        ch.extend_from_slice(&offset.to_le_bytes());
        ch.extend_from_slice(nb);
        central.extend_from_slice(&ch);
    }
    let cd_offset = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x06054b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}
fn xml_esc(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
        .replace('"', "&quot;")
}
/// Go xlsx.go pageSetupXML：横向时 paperWidth/Height 互换（Excel 纵向纸面+旋转），
/// 针式 241×140 不转置成 140×241。fit 1=一页宽高，2=只缩宽。返回 (xml, 内容宽mm)。
pub(crate) fn page_setup_xml(tpl: &Value, fit_mode: i32) -> (String, f64) {
    let page_size = s(tpl, "page_size");
    let (w, h) = page_dims(&page_size);
    let (ml, mr, mt, mb) = tpl_margins(tpl);
    let (orient, pw, ph) = if w > h { ("landscape", h, w) } else { ("portrait", w, h) };
    let paper = match page_size.as_str() {
        "A4纵向" | "A4横向" | "" => "paperSize=\"9\"".to_string(),
        "A5纵向" => "paperSize=\"11\"".to_string(),
        _ => format!("paperWidth=\"{}mm\" paperHeight=\"{}mm\"",
                     fmt_qty(pw), fmt_qty(ph)),
    };
    let fit = match fit_mode {
        1 => " fitToWidth=\"1\" fitToHeight=\"1\"",
        2 => " fitToWidth=\"1\" fitToHeight=\"0\"",
        _ => "",
    };
    let inch = |mm: f64| mm / 25.4;
    (format!("<pageMargins left=\"{}\" right=\"{}\" top=\"{}\" bottom=\"{}\" header=\"0.1\" footer=\"0.1\"/><pageSetup {} orientation=\"{}\"{} />",
             inch(ml), inch(mr), inch(mt), inch(mb), paper, orient, fit)
        .replace("\" />", "\"/>"),
     w - ml - mr)
}
fn xlsx_cell(ref_: &str, style: i32, val: &str) -> String {
    if val.is_empty() {
        format!("<c r=\"{ref_}\" s=\"{style}\"/>")
    } else {
        format!("<c r=\"{ref_}\" s=\"{style}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                xml_esc(val))
    }
}
fn xlsx_package(sheet: &str, styles: &str, workbook: &str) -> Vec<u8> {
    let wb_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/></Relationships>";
    let root_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>";
    let content_types = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/></Types>";
    zip_store(&[
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", root_rels.as_bytes()),
        ("xl/workbook.xml", workbook.as_bytes()),
        ("xl/_rels/workbook.xml.rels", wb_rels.as_bytes()),
        ("xl/styles.xml", styles.as_bytes()),
        ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
    ])
}
fn col_letter(i: usize) -> String {
    let mut n = i + 1;
    let mut out = String::new();
    while n > 0 {
        let r = (n - 1) % 26;
        out.insert(0, (b'A' + r as u8) as char);
        n = (n - 1) / 26;
    }
    out
}
/// 模板列宽 -> Excel 列宽：基准列宽 × (模板列宽%/默认列宽%) × 页面内容缩放。
fn scaled_widths(tpl: &Value, base: &[f64], defaults: &[f64], page_scale: f64) -> Vec<f64> {
    let cols = tpl.get("cols").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    base.iter().enumerate().map(|(i, b)| {
        let ratio = match (cols.get(i), defaults.get(i)) {
            (Some(c), Some(d)) if *d > 0.0 && fnum(c, "width") > 0.0 => fnum(c, "width") / d,
            _ => 1.0,
        };
        b * ratio * page_scale
    }).collect()
}
fn tpl_heads(tpl: &Value, fallback: &[&str]) -> Vec<String> {
    let cols = tpl.get("cols").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    fallback.iter().enumerate().map(|(i, f)| {
        cols.get(i).map(|c| s(c, "header")).filter(|h| !h.is_empty())
            .unwrap_or_else(|| f.to_string())
    }).collect()
}

/// BOM 导出 Excel（Go buildBOMXLSX）：母版标题18/右上8/正文10、子件序号、
/// 分数用量、页脚表单编号、打印标题行第6行、只缩宽一页（备注列不溢页）。
/// 模板栏目文字/列宽/标题/表单编号/页面大小/边距/行高同步；无 logo 图片
/// （公开仓库无 logo 文件，纸面为文字抬头，导出左上留空同母版合并区）。
pub(crate) fn build_bom_xlsx(raw: &HashMap<String, Vec<Value>>, bom: &Value) -> Vec<u8> {
    let tpl = template_of(raw, "bom");
    let prod_name = find_in(raw, "items", "code", &s(bom, "item_code"))
        .map(|v| s(v, "name")).filter(|n| !n.is_empty())
        .unwrap_or_else(|| s(bom, "item_code"));
    let rows = bom_paper_rows(raw, bom);
    let date = {
        let d = s(bom, "created_at");
        if d.len() >= 10 { d[..10].to_string() } else { today_str() }
    };
    let serial = date_serial(&date);
    let ver = format!("{:.1}", fnum(bom, "version"));
    let (page_xml, content_w) = page_setup_xml(&tpl, 2);
    let scale = {
        let sc = content_w / 279.0;
        if sc <= 0.0 { 1.0 } else { sc }
    };
    let widths = scaled_widths(&tpl,
        &[7.5703125, 21.28515625, 70.28515625, 14.140625, 16.7109375, 17.7109375],
        &[5.1, 14.4, 47.6, 9.6, 11.3, 12.0], scale);
    let row_ht = (fnum(&tpl, "row_height") * 0.75).clamp(12.0, 60.0);
    let row_ht = if row_ht <= 0.0 { 19.5 } else { row_ht };
    let mut sh = String::new();
    sh.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n");
    sh.push_str("<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">");
    sh.push_str("<sheetPr><pageSetUpPr fitToPage=\"1\"/></sheetPr>");
    sh.push_str(&format!("<dimension ref=\"A1:F{}\"/>", 7 + rows.len()));
    sh.push_str("<sheetViews><sheetView workbookViewId=\"0\"/></sheetViews>");
    sh.push_str("<sheetFormatPr defaultRowHeight=\"15\"/>");
    sh.push_str("<cols>");
    for (i, w) in widths.iter().enumerate() {
        sh.push_str(&format!("<col min=\"{}\" max=\"{}\" width=\"{}\" customWidth=\"1\"/>",
                             i + 1, i + 1, w));
    }
    sh.push_str("</cols><sheetData>");
    sh.push_str(&format!("<row r=\"1\" ht=\"13\" customHeight=\"1\">{}{}{}{}{}</row>",
        xlsx_cell("A1", 0, ""), xlsx_cell("B1", 0, ""),
        xlsx_cell("C1", 1, &s(&tpl, "title")),
        xlsx_cell("E1", 2, "文件编号 ："), xlsx_cell("F1", 3, &s(bom, "item_code"))));
    sh.push_str(&format!("<row r=\"2\" ht=\"13\" customHeight=\"1\">{}{}</row>",
        xlsx_cell("E2", 2, "版本："), xlsx_cell("F2", 3, &ver)));
    sh.push_str(&format!("<row r=\"3\" ht=\"13\" customHeight=\"1\">{}<c r=\"F3\" s=\"10\"><v>{}</v></c></row>",
        xlsx_cell("E3", 2, "制定日期：："), serial));
    sh.push_str("<row r=\"4\" ht=\"6\" customHeight=\"1\"></row>");
    sh.push_str(&format!("<row r=\"5\" ht=\"22\" customHeight=\"1\">{}{}{}</row>",
        xlsx_cell("A5", 4, &format!("客户名称：{}", s(bom, "customer"))),
        xlsx_cell("C5", 4, &format!("产品编码：{}", s(bom, "item_code"))),
        xlsx_cell("D5", 4, &format!("产品名称：{prod_name}"))));
    let heads = tpl_heads(&tpl, &["序号", "物料编码", "物料名称", "单位", "单件用量", "备注"]);
    sh.push_str("<row r=\"6\" ht=\"23\" customHeight=\"1\">");
    for (i, hd) in heads.iter().enumerate() {
        sh.push_str(&xlsx_cell(&format!("{}6", col_letter(i)), 5, hd));
    }
    sh.push_str("</row>");
    // 栏目参数锁定，字段顺序固定；自定义文字（旧数据）照 Go fieldVal 显示
    let cols = tpl.get("cols").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    for (i, r) in rows.iter().enumerate() {
        let rn = 7 + i;
        sh.push_str(&format!("<row r=\"{rn}\" ht=\"{row_ht}\" customHeight=\"1\">"));
        let vals = [r.no.clone(), r.code.clone(), r.name.clone(), r.uom.clone(),
                    r.qty_text.clone(), r.remark.clone()];
        for (ci, v) in vals.iter().enumerate() {
            let custom = cols.get(ci).filter(|c| s(c, "field") == "custom")
                .map(|c| s(c, "custom"));
            let style = if ci == 1 || ci == 2 { 7 } else { 6 };
            sh.push_str(&xlsx_cell(&format!("{}{rn}", col_letter(ci)), style,
                                   custom.as_deref().unwrap_or(v)));
        }
        sh.push_str("</row>");
    }
    let sign_row = 7 + rows.len();
    sh.push_str(&format!("<row r=\"{sign_row}\" ht=\"44\" customHeight=\"1\">{}{}{}</row>",
        xlsx_cell(&format!("A{sign_row}"), 8, "编制："),
        xlsx_cell(&format!("C{sign_row}"), 9, "审核："),
        xlsx_cell(&format!("D{sign_row}"), 9, "批准：")));
    sh.push_str("</sheetData>");
    sh.push_str(&format!("<mergeCells count=\"5\"><mergeCell ref=\"A1:B3\"/><mergeCell ref=\"C1:D3\"/><mergeCell ref=\"A5:B5\"/><mergeCell ref=\"D5:F5\"/><mergeCell ref=\"A{sign_row}:B{sign_row}\"/></mergeCells>"));
    sh.push_str(&page_xml);
    sh.push_str(&format!("<headerFooter><oddFooter>&amp;C第 &amp;P 页 / 共 &amp;N 页&amp;R表单编号：{}</oddFooter></headerFooter>",
                         xml_esc(&s(&tpl, "form_no"))));
    sh.push_str("</worksheet>");
    let styles = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n",
        "<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">",
        "<fonts count=\"5\">",
        "<font><sz val=\"10\"/><name val=\"微软雅黑\"/><family val=\"2\"/><charset val=\"134\"/></font>",
        "<font><b/><sz val=\"18\"/><name val=\"微软雅黑\"/><family val=\"2\"/><charset val=\"134\"/></font>",
        "<font><b/><sz val=\"8\"/><name val=\"微软雅黑\"/><family val=\"2\"/><charset val=\"134\"/></font>",
        "<font><b/><sz val=\"10\"/><name val=\"微软雅黑\"/><family val=\"2\"/><charset val=\"134\"/></font>",
        "<font><sz val=\"10\"/><name val=\"微软雅黑\"/><family val=\"2\"/><charset val=\"134\"/></font></fonts>",
        "<fills count=\"3\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill>",
        "<fill><patternFill patternType=\"solid\"><fgColor rgb=\"FFF2F4F7\"/><bgColor indexed=\"64\"/></patternFill></fill></fills>",
        "<borders count=\"3\"><border><left/><right/><top/><bottom/><diagonal/></border>",
        "<border><left/><right/><top/><bottom style=\"medium\"><color auto=\"1\"/></bottom><diagonal/></border>",
        "<border><left style=\"thin\"><color auto=\"1\"/></left><right style=\"thin\"><color auto=\"1\"/></right><top style=\"thin\"><color auto=\"1\"/></top><bottom style=\"thin\"><color auto=\"1\"/></bottom><diagonal/></border></borders>",
        "<cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>",
        "<cellXfs count=\"11\">",
        "<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/>",
        "<xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment horizontal=\"center\" vertical=\"center\"/></xf>",
        "<xf numFmtId=\"0\" fontId=\"2\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\" applyAlignment=\"1\"><alignment horizontal=\"distributed\" vertical=\"center\"/></xf>",
        "<xf numFmtId=\"0\" fontId=\"2\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\" applyAlignment=\"1\"><alignment horizontal=\"left\" vertical=\"center\"/></xf>",
        "<xf numFmtId=\"0\" fontId=\"3\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\" applyAlignment=\"1\"><alignment horizontal=\"left\" vertical=\"center\" wrapText=\"1\"/></xf>",
        "<xf numFmtId=\"0\" fontId=\"3\" fillId=\"2\" borderId=\"2\" xfId=\"0\" applyFont=\"1\" applyFill=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment horizontal=\"center\" vertical=\"center\" wrapText=\"1\"/></xf>",
        "<xf numFmtId=\"0\" fontId=\"4\" fillId=\"0\" borderId=\"2\" xfId=\"0\" applyFont=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment horizontal=\"center\" vertical=\"center\" wrapText=\"1\"/></xf>",
        "<xf numFmtId=\"0\" fontId=\"4\" fillId=\"0\" borderId=\"2\" xfId=\"0\" applyFont=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment horizontal=\"left\" vertical=\"center\" wrapText=\"1\"/></xf>",
        "<xf numFmtId=\"0\" fontId=\"4\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\" applyAlignment=\"1\"><alignment horizontal=\"left\" vertical=\"center\"/></xf>",
        "<xf numFmtId=\"0\" fontId=\"4\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\" applyAlignment=\"1\"><alignment horizontal=\"center\" vertical=\"center\"/></xf>",
        "<xf numFmtId=\"14\" fontId=\"2\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\" applyFont=\"1\" applyAlignment=\"1\"><alignment horizontal=\"left\" vertical=\"center\"/></xf>",
        "</cellXfs>",
        "<cellStyles count=\"1\"><cellStyle name=\"常规\" xfId=\"0\" builtinId=\"0\"/></cellStyles></styleSheet>");
    let workbook = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><definedNames><definedName name=\"_xlnm.Print_Titles\" localSheetId=\"0\">Sheet1!$6:$6</definedName></definedNames><sheets><sheet name=\"Sheet1\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>";
    xlsx_package(&sh, styles, workbook)
}
fn date_serial(date: &str) -> f64 {
    // Excel 序列号：1899-12-30 起天数
    let days = |d: &str| -> Option<i64> {
        if d.len() != 10 { return None; }
        let (y, m, dd) = (d[0..4].parse::<i64>().ok()?,
                          d[5..7].parse::<i64>().ok()?,
                          d[8..10].parse::<i64>().ok()?);
        let yy = if m <= 2 { y - 1 } else { y };
        let era = if yy >= 0 { yy } else { yy - 399 } / 400;
        let yoe = yy - era * 400;
        let mp = if m > 2 { m - 3 } else { m + 9 };
        let doy = (153 * mp + 2) / 5 + dd - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        Some(era * 146097 + doe - 719468)
    };
    match (days(date), days("1899-12-30")) {
        (Some(a), Some(b)) => (a - b) as f64,
        _ => 0.0,
    }
}

/// 生产通知单导出 Excel（Go buildNoticeXLSX）：除抬头 22 外全 10 号（仅限该单），
/// 一页宽高、部门确认固定格式、显隐照模板；栏目文字/列宽/信息栏/页面同步模板。
pub(crate) fn build_notice_xlsx(raw: &HashMap<String, Vec<Value>>, n: &Value) -> Vec<u8> {
    let tpl = template_of(raw, "notice");
    let (page_xml, content_w) = page_setup_xml(&tpl, 1);
    let scale = {
        let sc = content_w / 200.0;
        if sc <= 0.0 { 1.0 } else { sc }
    };
    let widths = scaled_widths(&tpl,
        &[4.6, 14.9, 14.0, 25.4, 8.3, 8.7, 7.6, 9.8, 15.1],
        &[4.26, 13.71, 12.9, 23.42, 7.65, 8.06, 7.03, 9.03, 13.94], scale);
    let row_ht = (fnum(&tpl, "row_height") * 0.75).clamp(15.0, 90.0);
    let mut sh = String::new();
    sh.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n");
    sh.push_str("<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">");
    sh.push_str("<sheetPr><pageSetUpPr fitToPage=\"1\"/></sheetPr>");
    sh.push_str("<sheetViews><sheetView workbookViewId=\"0\"/></sheetViews><sheetFormatPr defaultRowHeight=\"15\"/>");
    sh.push_str("<cols>");
    for (i, w) in widths.iter().enumerate() {
        sh.push_str(&format!("<col min=\"{}\" max=\"{}\" width=\"{}\" customWidth=\"1\"/>",
                             i + 1, i + 1, w));
    }
    sh.push_str("</cols><sheetData>");
    sh.push_str(&format!("<row r=\"1\" ht=\"34\" customHeight=\"1\">{}</row>",
                         xlsx_cell("A1", 1, &s(&tpl, "title"))));
    let infos = tpl.get("infos").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    let info_text = if infos.is_empty() {
        format!("客户名称：{}  订单/合同号：{}   业务员：{}          日期：{}",
                s(n, "customer"), s(n, "order_no"), s(n, "salesman"),
                s(n, "date").replace('-', "."))
    } else {
        infos.iter().map(|inf| format!("{}：{}", s(inf, "label"),
                                       info_val(raw, n, &s(inf, "field"), Some(inf))))
            .collect::<Vec<_>>().join("   ")
    };
    sh.push_str(&format!("<row r=\"2\" ht=\"20\" customHeight=\"1\">{}</row>",
                         xlsx_cell("A2", 2, &info_text)));
    let mut heads = tpl_heads(&tpl, &["序号", "产品编号", "产品名称",
        "带扣/带线/其他规格描述", "凝胶规格", "基材规格&颜色", "订单数量",
        "订单交期", "备注"]);
    if heads.get(3).map(|h| h.as_str()) == Some("带扣/带线/其他规格描述") {
        heads[3] = "带扣/带线/\n其他规格描述".into();
    }
    if heads.get(5).map(|h| h.as_str()) == Some("基材规格&颜色") {
        heads[5] = "基材规格&\n颜色".into();
    }
    sh.push_str("<row r=\"3\" ht=\"32\" customHeight=\"1\">");
    for (i, hd) in heads.iter().enumerate() {
        sh.push_str(&xlsx_cell(&format!("{}3", col_letter(i)), 3, hd));
    }
    sh.push_str("</row>");
    let cols = tpl.get("cols").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    let mut rn = 4usize;
    for (i, ln) in notice_lines_of(n).iter().enumerate() {
        sh.push_str(&format!("<row r=\"{rn}\" ht=\"{row_ht}\" customHeight=\"1\">"));
        for ci in 0..9 {
            let field = cols.get(ci).map(|c| s(c, "field"))
                .unwrap_or_else(|| ["no", "item_code", "item_name", "spec_desc",
                    "gel_spec", "substrate", "qty_uom", "due_date", "remark"][ci].into());
            let text = field_val(raw, ln, &field, i, cols.get(ci));
            let style = if [3, 8].contains(&ci) { 5 } else { 4 };
            sh.push_str(&xlsx_cell(&format!("{}{rn}", col_letter(ci)), style, &text));
        }
        sh.push_str("</row>");
        rn += 1;
    }
    let show = |k: &str| tpl.get(k).and_then(|x| x.as_bool()).unwrap_or(true);
    let mut merges: Vec<String> = vec!["A1:I1".into(), "A2:I2".into()];
    if show("show_spare") {
        let spare = s(n, "spare_note");
        let spare = if spare.is_empty() { "/".to_string() } else { spare };
        sh.push_str(&format!("<row r=\"{rn}\" ht=\"20\" customHeight=\"1\">"));
        for ci in 0..9 {
            let v = match ci { 0 => "备品说明：", 3 => spare.as_str(), _ => "" };
            sh.push_str(&xlsx_cell(&format!("{}{rn}", col_letter(ci)), 5, v));
        }
        sh.push_str("</row>");
        merges.push(format!("A{rn}:C{rn}"));
        merges.push(format!("D{rn}:I{rn}"));
        rn += 1;
    }
    // 文件确认部门固定格式
    sh.push_str(&format!("<row r=\"{rn}\" ht=\"25.5\" customHeight=\"1\">"));
    for (ci, v) in ["文件确认部门：", "", "技术部：", "生产部：", "采购部：", "",
                    "品质部：", "", "财务部："].iter().enumerate() {
        sh.push_str(&xlsx_cell(&format!("{}{rn}", col_letter(ci)), 5, v));
    }
    sh.push_str("</row>");
    merges.push(format!("A{rn}:B{}", rn + 1));
    merges.push(format!("E{rn}:F{rn}"));
    merges.push(format!("G{rn}:H{rn}"));
    rn += 1;
    sh.push_str(&format!("<row r=\"{rn}\" ht=\"25.5\" customHeight=\"1\">"));
    for (ci, v) in ["", "", "日期：", "日期：", "日期：", "", "日期：", "", "日期"]
        .iter().enumerate() {
        sh.push_str(&xlsx_cell(&format!("{}{rn}", col_letter(ci)), 5, v));
    }
    sh.push_str("</row>");
    merges.push(format!("E{rn}:F{rn}"));
    merges.push(format!("G{rn}:H{rn}"));
    rn += 1;
    let check = |opts: &[&str], sel: &[String]| -> String {
        opts.iter().map(|o| format!("{} {o}",
            if sel.iter().any(|x| x == o) { "☑" } else { "□" }))
            .collect::<Vec<_>>().join("    ")
    };
    let section = |sh: &mut String, rn: &mut usize, merges: &mut Vec<String>,
                       on: bool, text: String| {
        if !on { return; }
        sh.push_str(&format!("<row r=\"{rn}\" ht=\"18\" customHeight=\"1\">{}</row>",
                             xlsx_cell(&format!("A{rn}"), 6, &text)));
        merges.push(format!("A{rn}:I{rn}"));
        *rn += 1;
    };
    let payment: Vec<String> = n.get("payment").and_then(|x| x.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(|v| v.to_string())).collect())
        .unwrap_or_default();
    section(&mut sh, &mut rn, &mut merges, show("show_payment"),
            format!("付款方式： {}", check(&PAY_OPTS, &payment)));
    section(&mut sh, &mut rn, &mut merges, show("show_shipping"),
            format!("发货方式： {}", check(&["国际货代", "快递", "物流"], &[s(n, "shipping")])));
    section(&mut sh, &mut rn, &mut merges, show("show_freight"),
            format!("运费支付： {}", check(&["客户已预付", "到付", "我司承担"], &[s(n, "freight")])));
    if show("show_sign") {
        sh.push_str(&format!("<row r=\"{rn}\" ht=\"22\" customHeight=\"1\">{}{}</row>",
            xlsx_cell(&format!("A{rn}"), 6, &format!("审核：{}", s(n, "auditor"))),
            xlsx_cell(&format!("F{rn}"), 6, &format!("制表：{}", s(n, "maker")))));
        merges.push(format!("A{rn}:E{rn}"));
        merges.push(format!("F{rn}:I{rn}"));
        rn += 1;
    }
    sh.push_str(&format!("<row r=\"{rn}\" ht=\"20\" customHeight=\"1\">{}{}</row>",
        xlsx_cell(&format!("A{rn}"), 6, &s(&tpl, "company")),
        xlsx_cell(&format!("F{rn}"), 6, &format!("表单编号：{}", s(&tpl, "form_no")))));
    merges.push(format!("A{rn}:E{rn}"));
    merges.push(format!("F{rn}:I{rn}"));
    sh.push_str("</sheetData>");
    sh.push_str(&format!("<mergeCells count=\"{}\">", merges.len()));
    for m in &merges {
        sh.push_str(&format!("<mergeCell ref=\"{m}\"/>"));
    }
    sh.push_str("</mergeCells>");
    sh.push_str(&page_xml);
    sh.push_str("</worksheet>");
    let styles = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n",
        "<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">",
        "<fonts count=\"3\">",
        "<font><sz val=\"10\"/><name val=\"微软雅黑\"/><family val=\"2\"/><charset val=\"134\"/></font>",
        "<font><b/><sz val=\"22\"/><name val=\"微软雅黑\"/><family val=\"2\"/><charset val=\"134\"/></font>",
        "<font><b/><sz val=\"10\"/><name val=\"微软雅黑\"/><family val=\"2\"/><charset val=\"134\"/></font></fonts>",
        "<fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills>",
        "<borders count=\"2\"><border><left/><right/><top/><bottom/><diagonal/></border>",
        "<border><left style=\"thin\"><color auto=\"1\"/></left><right style=\"thin\"><color auto=\"1\"/></right><top style=\"thin\"><color auto=\"1\"/></top><bottom style=\"thin\"><color auto=\"1\"/></bottom><diagonal/></border></borders>",
        "<cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>",
        "<cellXfs count=\"8\">",
        "<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/>",
        "<xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\" applyAlignment=\"1\"><alignment horizontal=\"center\" vertical=\"center\"/></xf>",
        "<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\" applyAlignment=\"1\"><alignment horizontal=\"left\" vertical=\"center\"/></xf>",
        "<xf numFmtId=\"0\" fontId=\"2\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment horizontal=\"center\" vertical=\"center\" wrapText=\"1\"/></xf>",
        "<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment horizontal=\"center\" vertical=\"center\" wrapText=\"1\"/></xf>",
        "<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment horizontal=\"left\" vertical=\"center\" wrapText=\"1\"/></xf>",
        "<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\" applyAlignment=\"1\"><alignment horizontal=\"left\" vertical=\"center\" wrapText=\"1\"/></xf>",
        "<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\" applyAlignment=\"1\"><alignment horizontal=\"center\" vertical=\"center\"/></xf>",
        "</cellXfs><cellStyles count=\"1\"><cellStyle name=\"常规\" xfId=\"0\" builtinId=\"0\"/></cellStyles></styleSheet>");
    let workbook = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets><sheet name=\"Sheet1\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>";
    xlsx_package(&sh, styles, workbook)
}

// ---------- CSV（Go encoding/csv 口径：引号/逗号/换行转义） ----------
pub(crate) fn parse_csv(text: &str) -> Result<Vec<Vec<String>>, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut chars = text.chars().peekable();
    let mut in_quotes = false;
    let mut field_started = false;
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
        } else if c == '"' && field.is_empty() && !field_started {
            in_quotes = true;
            field_started = true;
        } else if c == ',' {
            row.push(std::mem::take(&mut field));
            field_started = false;
        } else if c == '\r' {
            if chars.peek() == Some(&'\n') { chars.next(); }
            row.push(std::mem::take(&mut field));
            field_started = false;
            rows.push(std::mem::take(&mut row));
        } else if c == '\n' {
            row.push(std::mem::take(&mut field));
            field_started = false;
            rows.push(std::mem::take(&mut row));
        } else {
            field.push(c);
            field_started = true;
        }
    }
    if in_quotes {
        return Err("CSV 解析失败：引号未闭合（请另存为 CSV UTF-8）".into());
    }
    if field_started || !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    Ok(rows)
}
pub(crate) fn write_csv(rows: &[Vec<String>]) -> String {
    let mut out = String::from("\u{feff}");
    for row in rows {
        let cells: Vec<String> = row.iter().map(|c| {
            if c.contains([',', '"', '\n', '\r']) {
                format!("\"{}\"", c.replace('"', "\"\""))
            } else {
                c.clone()
            }
        }).collect();
        out.push_str(&cells.join(","));
        out.push('\n');
    }
    out
}
fn csv_get(row: &[String], idx: usize) -> String {
    row.get(idx).map(|v| v.trim().to_string()).unwrap_or_default()
}
fn valid_date(d: &str) -> bool {
    if d.len() != 10 || d.as_bytes()[4] != b'-' || d.as_bytes()[7] != b'-' {
        return false;
    }
    let (y, m, dd) = (d[0..4].parse::<i64>(), d[5..7].parse::<i64>(),
                      d[8..10].parse::<i64>());
    match (y, m, dd) {
        (Ok(y), Ok(m), Ok(dd)) => {
            if !(1..=12).contains(&m) || dd < 1 { return false; }
            let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
            let dim = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30,
                       31, 31, 30, 31, 30, 31][(m - 1) as usize];
            dd <= dim
        }
        _ => false,
    }
}
/// 期初库存 CSV 导入（Go importOpeningCSV）：整批校验，任一行错整批拒绝报行号；
/// 成功生成一张入库单据（可整单冲销）。
pub(crate) fn import_opening_csv(raw: &mut HashMap<String, Vec<Value>>,
    counters: &mut serde_json::Map<String, Value>, text: &str)
    -> Result<(usize, String), String> {
    let rows = parse_csv(text)?;
    let mut lines: Vec<SeInputLine> = Vec::new();
    let mut meta: HashMap<String, (String, String)> = HashMap::new();
    let mut errs: Vec<String> = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let line_no = i + 1;
        let code = csv_get(row, 0);
        if code.is_empty() { continue; }
        if i == 0 && (code == "物料编码" || code.eq_ignore_ascii_case("code")
                      || code.eq_ignore_ascii_case("item_code")) {
            continue;
        }
        let it = match find_in(raw, "items", "code", &code) {
            Some(v) => v.clone(),
            None => {
                errs.push(format!("第{line_no}行 物料 {code} 不存在"));
                continue;
            }
        };
        if fbool(&it, "disabled") {
            errs.push(format!("第{line_no}行 物料 {code} 已停用"));
            continue;
        }
        let wh = csv_get(row, 1);
        if let Err(e) = check_warehouse_usable(raw, &wh) {
            errs.push(format!("第{line_no}行 {e}"));
            continue;
        }
        let (batch_no, mfg, expiry) = (csv_get(row, 2), csv_get(row, 3), csv_get(row, 4));
        let mut bad_date = false;
        for d in [&mfg, &expiry] {
            if !d.is_empty() && !valid_date(d) {
                errs.push(format!("第{line_no}行 日期 {d} 格式不对，应为 2026-12-31"));
                bad_date = true;
            }
        }
        if bad_date { continue; }
        if fbool(&it, "has_batch") && !batch_no.is_empty() {
            if let Some(bt) = find_in(raw, "batches", "id", &batch_no) {
                if s(bt, "item_code") != code {
                    errs.push(format!("第{line_no}行 批次 {batch_no} 已属于物料 {}",
                                      s(bt, "item_code")));
                    continue;
                }
            }
        }
        let qty_text = csv_get(row, 5);
        let qty: f64 = qty_text.replace(',', "").parse().unwrap_or(0.0);
        if qty <= 0.0 {
            errs.push(format!("第{line_no}行 数量 {qty_text:?} 不对，必须大于 0"));
            continue;
        }
        if !batch_no.is_empty() {
            meta.insert(format!("{code}|{batch_no}"), (mfg.clone(), expiry.clone()));
        }
        lines.push(SeInputLine {
            item_code: code, qty, source_warehouse: String::new(),
            target_warehouse: wh, batch_no, mfg_date: mfg, expiry_date: expiry,
        });
    }
    if !errs.is_empty() {
        let mut shown: Vec<String> = errs.iter().take(10).cloned().collect();
        if errs.len() > 10 {
            shown.push(format!("……共 {} 处错误", errs.len()));
        }
        return Err(format!("整批未导入，请改好再导：{}", shown.join("；")));
    }
    if lines.is_empty() {
        return Err("没有可导入的行（列顺序：物料编码,仓库,批号,生产日期,到期日,数量）".into());
    }
    for ln in lines.iter_mut() {
        if let Some((mfg, expiry)) = meta.get(&format!("{}|{}", ln.item_code, ln.batch_no)) {
            ln.mfg_date = mfg.clone();
            ln.expiry_date = expiry.clone();
        }
    }
    let n = lines.len();
    let se_id = create_stock_entry(raw, counters, "Material Receipt",
        &format!("期初库存批量导入（{}）", today_str()), &lines)?;
    Ok((n, se_id))
}
/// 物料 CSV 导入（Go importItemsCSV）：编码已存在跳过并报数；兼容旧版含标准价列。
pub(crate) fn import_items_csv(raw: &mut HashMap<String, Vec<Value>>, text: &str)
    -> Result<(usize, usize), String> {
    let rows = parse_csv(text)?;
    let legacy = rows.first().map(|r| r.join(",").contains("标准价")).unwrap_or(false);
    let off = if legacy { 1 } else { 0 };
    let (mut added, mut skipped) = (0usize, 0usize);
    let mut r = raw.clone();
    for (i, row) in rows.iter().enumerate() {
        if row.len() < 2 { continue; }
        let code = csv_get(row, 0);
        if i == 0 && (code == "物料编码" || code.eq_ignore_ascii_case("code")
                      || code.eq_ignore_ascii_case("item_code")) {
            continue;
        }
        if code.is_empty() || find_in(&r, "items", "code", &code).is_some() {
            skipped += 1;
            continue;
        }
        let get = |idx: usize| csv_get(row, idx);
        let or = |v: String, d: &str| if v.is_empty() { d.to_string() } else { v };
        let min_stock: f64 = get(5 + off).parse().unwrap_or(0.0);
        let shelf: i64 = get(6 + off).parse().unwrap_or(0);
        let has_batch = get(7 + off) == "是"
            || get(7 + off).eq_ignore_ascii_case("true") || get(7 + off) == "1";
        let mut obj = serde_json::Map::new();
        obj.insert("code".into(), Value::String(code));
        obj.insert("name".into(), Value::String(get(1)));
        obj.insert("group".into(), Value::String(or(get(2), "原材料")));
        obj.insert("uom".into(), Value::String(or(get(3), "个")));
        set_opt(&mut obj, "spec", &get(4));
        obj.insert("has_batch".into(), Value::Bool(has_batch));
        if shelf != 0 {
            obj.insert("shelf_life_days".into(), serde_json::json!(shelf));
        }
        obj.insert("valuation_method".into(), Value::String("Moving Average".into()));
        obj.insert("standard_rate".into(), serde_json::json!(0));
        if min_stock != 0.0 {
            obj.insert("min_stock".into(), serde_json::json!(min_stock));
        }
        obj.insert("disabled".into(), Value::Bool(false));
        obj.insert("created_at".into(), Value::String(now_str()));
        obj.insert("modified_at".into(), Value::String(now_str()));
        r.entry("items".into()).or_default().push(Value::Object(obj));
        added += 1;
    }
    *raw = r;
    Ok((added, skipped))
}
/// 结存含预留（Go computeBins）：(物料,仓库,批次,结存,预留,预计可用,到期日)
pub(crate) fn bins_with_reserved(raw: &HashMap<String, Vec<Value>>)
    -> Vec<(String, String, String, f64, f64, f64, String)> {
    let mut m: HashMap<(String, String, String), (f64, f64)> = HashMap::new();
    let mut order: Vec<(String, String, String)> = Vec::new();
    fn get<'a>(m: &'a mut HashMap<(String, String, String), (f64, f64)>,
               order: &mut Vec<(String, String, String)>,
               k: (String, String, String)) -> &'a mut (f64, f64) {
        if !m.contains_key(&k) {
            order.push(k.clone());
            m.insert(k.clone(), (0.0, 0.0));
        }
        m.get_mut(&k).unwrap()
    }
    for e in rows_of(raw, "ledger") {
        let k = (s(e, "item_code"), s(e, "warehouse"), s(e, "batch_no"));
        let ent = get(&mut m, &mut order, k);
        ent.0 = round_p(ent.0 + fnum(e, "actual_qty"), 6);
    }
    for wo in rows_of(raw, "work_orders") {
        if ["Completed", "Closed", "Cancelled"].contains(&s(wo, "status").as_str()) {
            continue;
        }
        for it in wo_items_of(wo) {
            let remain = if fbool(wo, "skip_transfer") {
                fnum(&it, "required_qty") - fnum(&it, "consumed_qty")
            } else {
                fnum(&it, "required_qty") - fnum(&it, "transferred_qty")
            };
            if remain > EPS {
                let k = (s(&it, "item_code"), s(&it, "source_warehouse"), String::new());
                get(&mut m, &mut order, k).1 += remain;
            }
        }
    }
    let mut out: Vec<_> = order.into_iter().filter_map(|k| {
        let (actual, reserved) = m[&k];
        let actual = if actual.abs() < EPS { 0.0 } else { actual };
        let reserved = round_p(reserved, 6);
        if actual == 0.0 && reserved == 0.0 {
            return None;
        }
        let expiry = find_in(raw, "batches", "id", &k.2)
            .map(|b| s(b, "expiry_date")).unwrap_or_default();
        Some((k.0, k.1, k.2, actual, reserved,
              round_p(actual - reserved, 6), expiry))
    }).collect();
    out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(a.6.cmp(&b.6)));
    out
}
/// CSV 导出（Go apiExport）：无金额列。
pub(crate) fn export_csv(raw: &HashMap<String, Vec<Value>>, kind: &str) -> String {
    let rows: Vec<Vec<String>> = match kind {
        "items.csv" => {
            let mut out = vec![vec!["物料编码", "物料名称", "物料组", "单位", "规格",
                                     "最低库存", "保质期天", "启用批次"]
                .iter().map(|x| x.to_string()).collect()];
            for it in rows_of(raw, "items") {
                out.push(vec![s(it, "code"), s(it, "name"), s(it, "group"),
                    s(it, "uom"), s(it, "spec"), fmt_qty(fnum(it, "min_stock")),
                    format!("{}", it.get("shelf_life_days")
                        .and_then(|x| x.as_i64()).unwrap_or(0)),
                    if fbool(it, "has_batch") { "是".into() } else { "否".into() }]);
            }
            out
        }
        "bin.csv" => {
            let mut out = vec![vec!["物料编码", "物料名称", "仓库", "批次", "结存数量",
                                     "预留数量", "预计可用", "到期日"]
                .iter().map(|x| x.to_string()).collect()];
            for (code, wh, batch, actual, reserved, projected, expiry)
                in bins_with_reserved(raw) {
                let name = find_in(raw, "items", "code", &code)
                    .map(|v| s(v, "name")).unwrap_or_default();
                out.push(vec![code, name, wh, batch, fmt_qty(actual),
                              fmt_qty(reserved), fmt_qty(projected), expiry]);
            }
            out
        }
        "ledger.csv" => {
            let mut out = vec![vec!["序号", "过账时间", "物料编码", "仓库", "批次",
                                     "数量变化", "结存数量", "凭证类型", "凭证号",
                                     "业务类型", "工单"]
                .iter().map(|x| x.to_string()).collect()];
            for e in rows_of(raw, "ledger") {
                out.push(vec![
                    e.get("id").map(|v| v.to_string()).unwrap_or_default(),
                    s(e, "posting_time"), s(e, "item_code"), s(e, "warehouse"),
                    s(e, "batch_no"), fmt_qty(fnum(e, "actual_qty")),
                    fmt_qty(fnum(e, "qty_after_transaction")), s(e, "voucher_type"),
                    s(e, "voucher_no"), s(e, "purpose"), s(e, "work_order_id")]);
            }
            out
        }
        "work-orders.csv" => {
            let mut out = vec![vec!["工单号", "生产物料", "BOM", "计划数量", "已完工",
                                     "状态", "计划开始", "计划结束", "源仓库", "在制仓",
                                     "成品仓"].iter().map(|x| x.to_string()).collect()];
            for wo in rows_of(raw, "work_orders") {
                out.push(vec![s(wo, "id"), s(wo, "production_item"), s(wo, "bom_id"),
                    fmt_qty(fnum(wo, "qty")), fmt_qty(fnum(wo, "produced_qty")),
                    s(wo, "status"), s(wo, "planned_start"), s(wo, "planned_end"),
                    s(wo, "source_warehouse"), s(wo, "wip_warehouse"),
                    s(wo, "fg_warehouse")]);
            }
            out
        }
        _ => vec![],
    };
    write_csv(&rows)
}

// ---------- 备份 / 恢复 / 清空 / 演示（Go apiBackup/apiRestore/apiReset） ----------
pub(crate) fn backup_json(raw: &HashMap<String, Vec<Value>>,
    counters: &serde_json::Map<String, Value>, company: &str) -> String {
    // 备份不带登录密码哈希，恢复后需在人员编辑里重设（同 Go）
    let people: Vec<Value> = rows_of(raw, "people").iter().map(|p| {
        let mut p = p.clone();
        if let Some(o) = p.as_object_mut() {
            o.remove("password_hash");
            o.remove("password");
        }
        p
    }).collect();
    let state = serde_json::json!({
        "version": "0.7.0", "company": company,
        "items": rows_of(raw, "items"), "warehouses": rows_of(raw, "warehouses"),
        "batches": rows_of(raw, "batches"), "boms": rows_of(raw, "boms"),
        "work_orders": rows_of(raw, "work_orders"), "notices": rows_of(raw, "notices"),
        "people": people, "customers": rows_of(raw, "customers"),
        "templates": templates_or_default(raw), "equipment": rows_of(raw, "equipment"),
        "stock_entries": rows_of(raw, "stock_entries"), "ledger": rows_of(raw, "ledger"),
        "counters": Value::Object(counters.clone()),
    });
    serde_json::to_string_pretty(&state).unwrap_or_default()
}
pub(crate) fn restore_backup(text: &str)
    -> Result<(HashMap<String, Vec<Value>>, serde_json::Map<String, Value>, String), String> {
    let v: Value = serde_json::from_str(text)
        .map_err(|e| format!("备份文件格式不正确：{e}"))?;
    let obj = v.as_object().ok_or("备份文件格式不正确：不是 JSON 对象")?;
    // 至少含核心集合才认，避免误恢复其它 JSON 清空数据
    if !obj.contains_key("items") || !obj.contains_key("warehouses") {
        return Err("备份文件格式不正确：缺少 items/warehouses 集合".into());
    }
    let mut raw: HashMap<String, Vec<Value>> = HashMap::new();
    for t in TABLES {
        let arr = obj.get(t).and_then(|x| x.as_array()).cloned().unwrap_or_default();
        raw.insert(t.to_string(), arr);
    }
    let counters = obj.get("counters").and_then(|x| x.as_object()).cloned()
        .unwrap_or_default();
    let company = obj.get("company").and_then(|x| x.as_str())
        .unwrap_or("东莞市荃鼎医疗用品有限公司").to_string();
    Ok((raw, counters, company))
}
pub(crate) fn default_warehouses() -> Vec<Value> {
    let t = now_str();
    [("所有仓库", "", "", true), ("原材料仓", "所有仓库", "原材料", false),
     ("包材仓", "所有仓库", "包材", false), ("在制仓", "所有仓库", "在制", false),
     ("成品仓", "所有仓库", "成品", false), ("不合格品仓", "所有仓库", "不合格", false)]
        .iter().map(|(name, parent, typ, group)| {
            let mut o = serde_json::Map::new();
            o.insert("name".into(), Value::String(name.to_string()));
            set_opt(&mut o, "parent", parent);
            o.insert("is_group".into(), Value::Bool(*group));
            set_opt(&mut o, "type", typ);
            o.insert("disabled".into(), Value::Bool(false));
            o.insert("created_at".into(), Value::String(t.clone()));
            o.insert("modified_at".into(), Value::String(t.clone()));
            Value::Object(o)
        }).collect()
}
/// 清空（Go emptyWithWarehouses）：保留默认仓库 + 默认模板 + 设备（种子设备；
/// 无种子文件时保留现有设备，避免生产设备台账丢失，界面会提示）。
pub(crate) fn cleared_state(cur: &HashMap<String, Vec<Value>>,
    seed: Option<&HashMap<String, Vec<Value>>>)
    -> (HashMap<String, Vec<Value>>, serde_json::Map<String, Value>) {
    let mut raw: HashMap<String, Vec<Value>> = HashMap::new();
    for t in TABLES {
        raw.insert(t.to_string(), vec![]);
    }
    raw.insert("warehouses".into(), default_warehouses());
    raw.insert("templates".into(), default_templates());
    let equipment = match seed {
        Some(sd) if !rows_of(sd, "equipment").is_empty() =>
            rows_of(sd, "equipment").to_vec(),
        _ => rows_of(cur, "equipment").to_vec(),
    };
    let eqp_n = equipment.len();
    raw.insert("equipment".into(), equipment);
    let mut counters = serde_json::Map::new();
    if eqp_n > 0 {
        counters.insert("EQP".into(), serde_json::json!(eqp_n));
    }
    (raw, counters)
}

// ---------- 种子库读取与预置补齐（Go mergeSeedItems/Signatures + 设备空恢复） ----------
pub(crate) fn seed_db_path() -> PathBuf {
    db_path().with_file_name("qd_erp_seed.db")
}
pub(crate) fn read_db_raw(path: &std::path::Path)
    -> Option<(HashMap<String, Vec<Value>>, serde_json::Map<String, Value>, String)> {
    if !path.exists() {
        return None;
    }
    let conn = rusqlite::Connection::open_with_flags(
        path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let mut raw: HashMap<String, Vec<Value>> = HashMap::new();
    for t in TABLES {
        let mut out = Vec::new();
        if let Ok(mut stmt) = conn.prepare(&format!("SELECT v FROM {t} ORDER BY rowid")) {
            if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
                for r in rows.flatten() {
                    if let Ok(v) = serde_json::from_str::<Value>(&r) {
                        out.push(v);
                    }
                }
            }
        }
        raw.insert(t.to_string(), out);
    }
    let (mut counters, mut company) = (serde_json::Map::new(), String::new());
    if let Ok(mut stmt) = conn.prepare("SELECT k, v FROM meta") {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        }) {
            for r in rows.flatten() {
                match r.0.as_str() {
                    "company" => company = r.1,
                    "counters" => {
                        if let Ok(Value::Object(m)) = serde_json::from_str::<Value>(&r.1) {
                            counters = m;
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    Some((raw, counters, company))
}
/// 预置补齐（每次启动）：种子物料按编码缺失补入（已有不覆盖，停用不删——
/// 停用物料仍在库中不会被补回启用）；签名人员缺失新建、签名空补签名；
/// 设备全删空时从种子恢复；模板缺失种类补默认。返回是否改动。
pub(crate) fn merge_seed(raw: &mut HashMap<String, Vec<Value>>,
    counters: &mut serde_json::Map<String, Value>,
    seed: &HashMap<String, Vec<Value>>) -> bool {
    let mut changed = false;
    let have: HashSet<String> = rows_of(raw, "items").iter()
        .map(|v| s(v, "code")).collect();
    for sd in rows_of(seed, "items") {
        let code = s(sd, "code");
        if code.is_empty() || have.contains(&code) {
            continue;
        }
        // 同 Go mergeSeedItems：只带编码/名称/组/类别/单位
        let mut o = serde_json::Map::new();
        o.insert("code".into(), Value::String(code));
        o.insert("name".into(), Value::String(s(sd, "name")));
        o.insert("group".into(), Value::String(s(sd, "group")));
        set_opt(&mut o, "category", &s(sd, "category"));
        o.insert("uom".into(), Value::String(s(sd, "uom")));
        o.insert("has_batch".into(), Value::Bool(false));
        o.insert("valuation_method".into(), Value::String(String::new()));
        o.insert("standard_rate".into(), serde_json::json!(0));
        o.insert("disabled".into(), Value::Bool(false));
        o.insert("created_at".into(), Value::String(now_str()));
        o.insert("modified_at".into(), Value::String(now_str()));
        raw.entry("items".into()).or_default().push(Value::Object(o));
        changed = true;
    }
    for sd in rows_of(seed, "people") {
        let sig = s(sd, "signature");
        if sig.is_empty() {
            continue;
        }
        let name = s(sd, "name");
        let people = raw.entry("people".into()).or_default();
        if let Some(p) = people.iter_mut().find(|p| s(p, "name") == name) {
            if s(p, "signature").is_empty() {
                if let Some(o) = p.as_object_mut() {
                    o.insert("signature".into(), Value::String(sig));
                    changed = true;
                }
            }
        } else {
            let n = counters.get("PER").and_then(|x| x.as_i64()).unwrap_or(0) + 1;
            counters.insert("PER".into(), serde_json::json!(n));
            people.push(serde_json::json!({
                "id": format!("PER-{n:04}"), "name": name, "signature": sig}));
            changed = true;
        }
    }
    if rows_of(raw, "equipment").is_empty() && !rows_of(seed, "equipment").is_empty() {
        let eq = rows_of(seed, "equipment").to_vec();
        counters.insert("EQP".into(), serde_json::json!(eq.len()));
        raw.insert("equipment".into(), eq);
        changed = true;
    }
    let tpl_before = rows_of(raw, "templates").len();
    let tpl = templates_or_default(raw);
    if tpl.len() != tpl_before {
        raw.insert("templates".into(), tpl);
        changed = true;
    }
    changed
}

// ---------- 仪表台预警 ----------
#[derive(Default, Debug)]
pub(crate) struct Alerts {
    pub low: Vec<(String, String, f64, f64, String)>, // 编码,名称,结存,最低,单位
    pub expiring: Vec<(String, String, String, String, f64, String, bool)>,
    // 编码,名称,批次,仓库,数量,到期日,已过期
    pub equip: Vec<(String, String, String, String, bool)>, // 编号,名称,校准/保养,日期,已过期
    pub wo_not_started: usize,
    pub wo_in_process: usize,
    pub wo_completed: usize,
    pub wo_other: usize,
}
/// 低库存（结存<最低）/ 临期批次 30 天内（含已过期，结存>0）/
/// 设备校准保养 30 天内黄、过期红（报废除外）/ 工单进度统计。
/// 注：Go 仪表台临期为 90 天，本批按任务口径 30 天。
pub(crate) fn dashboard_alerts(raw: &HashMap<String, Vec<Value>>, today: &str) -> Alerts {
    let in30 = add_days(today, 30);
    let bins = bins_with_reserved(raw);
    let mut total: HashMap<String, f64> = HashMap::new();
    for (code, _, _, actual, _, _, _) in &bins {
        *total.entry(code.clone()).or_default() += actual;
    }
    let mut a = Alerts::default();
    for it in rows_of(raw, "items") {
        let min = fnum(it, "min_stock");
        if !fbool(it, "disabled") && min > 0.0 {
            let q = total.get(&s(it, "code")).copied().unwrap_or(0.0);
            if q < min {
                a.low.push((s(it, "code"), s(it, "name"), q, min, s(it, "uom")));
            }
        }
    }
    for (code, wh, batch, actual, _, _, expiry) in &bins {
        if !batch.is_empty() && !expiry.is_empty() && expiry.as_str() <= in30.as_str()
            && *actual > 0.0 {
            let name = find_in(raw, "items", "code", code)
                .map(|v| s(v, "name")).unwrap_or_default();
            a.expiring.push((code.clone(), name, batch.clone(), wh.clone(),
                             *actual, expiry.clone(), expiry.as_str() < today));
        }
    }
    a.expiring.sort_by(|x, y| x.5.cmp(&y.5));
    for e in rows_of(raw, "equipment") {
        if s(e, "status") == "报废" {
            continue;
        }
        for (key, kind) in [("next_calibration", "校准"), ("next_maint", "保养")] {
            let d = s(e, key);
            if !d.is_empty() && d.as_str() <= in30.as_str() {
                a.equip.push((s(e, "code"), s(e, "name"), kind.into(),
                              d.clone(), d.as_str() < today));
            }
        }
    }
    a.equip.sort_by(|x, y| x.3.cmp(&y.3));
    for wo in rows_of(raw, "work_orders") {
        match s(wo, "status").as_str() {
            "Not Started" => a.wo_not_started += 1,
            "In Process" => a.wo_in_process += 1,
            "Completed" => a.wo_completed += 1,
            _ => a.wo_other += 1,
        }
    }
    a
}

// ---------- 导出目录 / 打开文件 ----------
pub(crate) fn export_dir() -> PathBuf {
    let dir = db_path().parent().map(|p| p.join("export"))
        .unwrap_or_else(|| PathBuf::from("export"));
    let _ = std::fs::create_dir_all(&dir);
    dir
}
pub(crate) fn write_export_file(name: &str, data: &[u8]) -> Result<PathBuf, String> {
    let safe: String = name.chars().map(|c| {
        if "\\/:*?\"<>|".contains(c) { '_' } else { c }
    }).collect();
    let path = export_dir().join(safe);
    std::fs::write(&path, data).map_err(|e| format!("写入 {} 失败：{e}", path.display()))?;
    Ok(path)
}
pub(crate) fn open_system(path: &std::path::Path) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", &path.display().to_string()]).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(path).spawn();
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}

// ---------- PDF 打印（手写 PDF：运行时嵌入鸿蒙/微软雅黑 TTF/TTC，缺失回退 STSong） ----------
// 方案：导出 PDF 到 export/ 并调用系统默认阅读器打开，在阅读器里打印（纸张/边距
// 已按模板写入 PDF 页面）。字体优先 exe/db 同目录 harmony.ttf（鸿蒙），其次
// Windows 系统微软雅黑 msyh.ttc/ttf、宋体 simsun.ttc，整字体嵌入不子集化，
// 字形不变形；都找不到时用 PDF 标准 CID 字体 STSong-Light（阅读器替代宋体）。
pub(crate) struct PdfFont {
    name: String,
    data: Vec<u8>,
    cmap: HashMap<u32, u16>,
    widths: Vec<f64>, // 每 glyph 千分 em 宽
    bbox: [i32; 4],
    ascent: i32,
    descent: i32,
}
fn be16(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*b.get(o)?, *b.get(o + 1)?]))
}
fn be32(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_be_bytes([*b.get(o)?, *b.get(o + 1)?, *b.get(o + 2)?, *b.get(o + 3)?]))
}
fn bei16(b: &[u8], o: usize) -> Option<i16> {
    be16(b, o).map(|v| v as i16)
}
pub(crate) fn parse_pdf_font(bytes: &[u8], name: &str) -> Option<PdfFont> {
    let base = if bytes.get(0..4) == Some(b"ttcf") {
        be32(bytes, 12)? as usize
    } else {
        0
    };
    let sfnt = be32(bytes, base)?;
    if sfnt != 0x00010000 && &bytes[base..base + 4] != b"true" {
        return None; // CFF/OTTO 不走此路，回退标准字体
    }
    let num_tables = be16(bytes, base + 4)? as usize;
    let mut tables: HashMap<String, (usize, usize)> = HashMap::new();
    for i in 0..num_tables {
        let o = base + 12 + i * 16;
        let tag = String::from_utf8_lossy(bytes.get(o..o + 4)?).to_string();
        tables.insert(tag, (be32(bytes, o + 8)? as usize,
                            be32(bytes, o + 12)? as usize));
    }
    let (head_o, _) = *tables.get("head")?;
    let upem = be16(bytes, head_o + 18)? as f64;
    if upem <= 0.0 { return None; }
    let bbox = [bei16(bytes, head_o + 36)? as i32, bei16(bytes, head_o + 38)? as i32,
                bei16(bytes, head_o + 40)? as i32, bei16(bytes, head_o + 42)? as i32];
    let (hhea_o, _) = *tables.get("hhea")?;
    let ascent = (bei16(bytes, hhea_o + 4)? as f64 * 1000.0 / upem) as i32;
    let descent = (bei16(bytes, hhea_o + 6)? as f64 * 1000.0 / upem) as i32;
    let num_h = be16(bytes, hhea_o + 34)? as usize;
    let (maxp_o, _) = *tables.get("maxp")?;
    let num_glyphs = be16(bytes, maxp_o + 4)? as usize;
    let (hmtx_o, _) = *tables.get("hmtx")?;
    let mut widths = vec![1000.0; num_glyphs];
    let mut last = 1000.0;
    for gid in 0..num_glyphs {
        if gid < num_h {
            last = be16(bytes, hmtx_o + gid * 4)? as f64 * 1000.0 / upem;
        }
        widths[gid] = last;
    }
    // cmap：优先 format12，其次 format4
    let (cmap_o, _) = *tables.get("cmap")?;
    let n_sub = be16(bytes, cmap_o + 2)? as usize;
    let mut subs: Vec<(u16, u16, usize)> = Vec::new();
    for i in 0..n_sub {
        let o = cmap_o + 4 + i * 8;
        subs.push((be16(bytes, o)?, be16(bytes, o + 2)?,
                   cmap_o + be32(bytes, o + 4)? as usize));
    }
    subs.sort_by_key(|(p, e, o)| {
        let fmt = be16(bytes, *o).unwrap_or(0);
        let rank = match (fmt, *p, *e) {
            (12, 3, 10) => 0, (12, _, _) => 1, (4, 3, 1) => 2, (4, _, _) => 3,
            _ => 9,
        };
        rank
    });
    let mut cmap: HashMap<u32, u16> = HashMap::new();
    for (_, _, o) in subs {
        match be16(bytes, o) {
            Some(12) => {
                let n = be32(bytes, o + 12)? as usize;
                for i in 0..n.min(200_000) {
                    let g = o + 16 + i * 12;
                    let (start, end, gid) = (be32(bytes, g)?, be32(bytes, g + 4)?,
                                             be32(bytes, g + 8)?);
                    if end >= start && end - start < 100_000 {
                        for (j, cp) in (start..=end).enumerate() {
                            cmap.insert(cp, (gid + j as u32) as u16);
                        }
                    }
                }
            }
            Some(4) => {
                let seg_x2 = be16(bytes, o + 6)? as usize;
                let seg = seg_x2 / 2;
                let end_o = o + 14;
                let start_o = end_o + seg_x2 + 2;
                let delta_o = start_o + seg_x2;
                let range_o = delta_o + seg_x2;
                for i in 0..seg {
                    let end = be16(bytes, end_o + i * 2)? as u32;
                    let start = be16(bytes, start_o + i * 2)? as u32;
                    let delta = bei16(bytes, delta_o + i * 2)? as i32;
                    let range_off = be16(bytes, range_o + i * 2)? as usize;
                    if start == 0xFFFF { continue; }
                    for cp in start..=end.min(0xFFFE) {
                        let gid = if range_off == 0 {
                            ((cp as i32 + delta) & 0xFFFF) as u16
                        } else {
                            let go = range_o + i * 2 + range_off
                                + (cp - start) as usize * 2;
                            match be16(bytes, go) {
                                Some(0) | None => continue,
                                Some(g) => ((g as i32 + delta) & 0xFFFF) as u16,
                            }
                        };
                        if gid != 0 {
                            cmap.insert(cp, gid);
                        }
                    }
                }
            }
            _ => continue,
        }
        if !cmap.is_empty() {
            break;
        }
    }
    if cmap.is_empty() {
        return None;
    }
    // TTC 抽单字体重组 TTF；单 TTF 原样嵌入
    let data = if base == 0 {
        bytes.to_vec()
    } else {
        let mut out: Vec<u8> = Vec::new();
        out.extend_from_slice(&bytes[base..base + 12]);
        let dir_len = 12 + num_tables * 16;
        out.resize(dir_len, 0);
        for i in 0..num_tables {
            let o = base + 12 + i * 16;
            let tag = &bytes[o..o + 4];
            let (toff, tlen) = (be32(bytes, o + 8)? as usize,
                                be32(bytes, o + 12)? as usize);
            while out.len() % 4 != 0 { out.push(0); }
            let new_off = out.len();
            let mut tdata = bytes.get(toff..toff + tlen)?.to_vec();
            if tag == b"head" && tdata.len() >= 12 {
                tdata[8..12].copy_from_slice(&[0, 0, 0, 0]); // checkSumAdjustment
            }
            out.extend_from_slice(&tdata);
            let d = 12 + i * 16;
            out[d..d + 4].copy_from_slice(tag);
            out[d + 4..d + 8].copy_from_slice(&bytes[o + 4..o + 8]);
            out[d + 8..d + 12].copy_from_slice(&(new_off as u32).to_be_bytes());
            out[d + 12..d + 16].copy_from_slice(&(tlen as u32).to_be_bytes());
        }
        out
    };
    Some(PdfFont { name: name.to_string(), data, cmap, widths, bbox, ascent, descent })
}
pub(crate) fn find_pdf_font() -> Option<PdfFont> {
    let exe_dir = std::env::current_exe().ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_default();
    let db_dir = db_path().parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let candidates: Vec<(PathBuf, &str)> = vec![
        (db_dir.join("harmony.ttf"), "HarmonyOS-Sans"),
        (exe_dir.join("harmony.ttf"), "HarmonyOS-Sans"),
        (PathBuf::from("harmony.ttf"), "HarmonyOS-Sans"),
        (PathBuf::from(r"C:\Windows\Fonts\msyh.ttc"), "Microsoft-YaHei"),
        (PathBuf::from(r"C:\Windows\Fonts\msyh.ttf"), "Microsoft-YaHei"),
        (PathBuf::from(r"C:\Windows\Fonts\simsun.ttc"), "SimSun"),
        (PathBuf::from("/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc"),
         "Noto-Sans-CJK"),
    ];
    for (path, name) in candidates {
        if let Ok(bytes) = std::fs::read(&path) {
            if let Some(f) = parse_pdf_font(&bytes, name) {
                return Some(f);
            }
        }
    }
    None
}
#[derive(Clone)]
enum PdfOp {
    Text { x: f64, y: f64, size: f64, bold: bool, text: String },
    Line { x1: f64, y1: f64, x2: f64, y2: f64, w: f64 },
    Rect { x: f64, y: f64, w: f64, h: f64, fill: Option<(f64, f64, f64)> },
}
#[derive(Clone)]
struct PdfPage {
    w: f64,
    h: f64,
    ops: Vec<PdfOp>,
}
fn text_width(font: Option<&PdfFont>, text: &str, size: f64) -> f64 {
    text.chars().map(|c| {
        let em = match font {
            Some(f) => f.cmap.get(&(c as u32))
                .and_then(|g| f.widths.get(*g as usize)).copied()
                .unwrap_or(1000.0) / 1000.0,
            None => {
                if (c as u32) < 0x80 {
                    if c == ' ' { 0.3 } else { 0.55 }
                } else {
                    1.0
                }
            }
        };
        em * size
    }).sum()
}
fn wrap_text(font: Option<&PdfFont>, text: &str, max_w: f64, size: f64) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for part in text.split('\n') {
        if part.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut cur = String::new();
        for c in part.chars() {
            let trial = format!("{cur}{c}");
            if !cur.is_empty() && text_width(font, &trial, size) > max_w {
                lines.push(std::mem::take(&mut cur));
                cur.push(c);
            } else {
                cur = trial;
            }
        }
        lines.push(cur);
    }
    if lines.is_empty() { lines.push(String::new()); }
    lines
}
struct PageGeom {
    w: f64, h: f64, left: f64, right: f64, top: f64, bottom: f64,
}
fn page_geom(tpl: &Value) -> PageGeom {
    let (w_mm, h_mm) = page_dims(&s(tpl, "page_size"));
    let (ml, mr, mt, mb) = tpl_margins(tpl);
    let pt = 72.0 / 25.4;
    PageGeom {
        w: w_mm * pt, h: h_mm * pt, left: ml * pt, right: (w_mm - mr) * pt,
        top: mt * pt, bottom: (h_mm - mb) * pt,
    }
}
impl PageGeom {
    fn content_w(&self) -> f64 { self.right - self.left }
    fn new_page(&self) -> PdfPage {
        PdfPage { w: self.w, h: self.h, ops: Vec::new() }
    }
}
fn pdf_text(page: &mut PdfPage, x: f64, y: f64, size: f64, bold: bool, text: &str) {
    if !text.is_empty() {
        page.ops.push(PdfOp::Text { x, y, size, bold, text: text.to_string() });
    }
}
fn pdf_text_center(page: &mut PdfPage, font: Option<&PdfFont>, cx: f64, y: f64,
                   size: f64, bold: bool, text: &str) {
    let w = text_width(font, text, size);
    pdf_text(page, cx - w / 2.0, y, size, bold, text);
}
fn pdf_text_right(page: &mut PdfPage, font: Option<&PdfFont>, rx: f64, y: f64,
                  size: f64, bold: bool, text: &str) {
    let w = text_width(font, text, size);
    pdf_text(page, rx - w, y, size, bold, text);
}
/// 表格行绘制（含换行/分页/表头重复），返回结束 y。cells: (文字, 居中)
#[allow(clippy::too_many_arguments)]
fn pdf_table(pages: &mut Vec<PdfPage>, geom: &PageGeom, font: Option<&PdfFont>,
             mut y: f64, col_ws: &[f64], header: Option<&[String]>,
             rows: &[Vec<(String, bool)>], size: f64, row_min_h: f64,
             header_fill: bool) -> f64 {
    let draw_row = |page: &mut PdfPage, y: f64, cells: &[(String, bool)],
                    h: f64, bold: bool, fill: bool| {
        let mut x = geom.left;
        for (i, (text, center)) in cells.iter().enumerate() {
            let w = col_ws.get(i).copied().unwrap_or(50.0);
            page.ops.push(PdfOp::Rect {
                x, y, w, h,
                fill: if fill { Some((0.949, 0.957, 0.969)) } else { None },
            });
            let lines = wrap_text(font, text, w - 6.0, size);
            let lh = size * 1.3;
            let start_y = y + (h - lines.len() as f64 * lh) / 2.0 + size;
            for (li, line) in lines.iter().enumerate() {
                let ly = start_y + li as f64 * lh;
                if *center {
                    pdf_text_center(page, font, x + w / 2.0, ly, size, bold, line);
                } else {
                    pdf_text(page, x + 3.0, ly, size, bold, line);
                }
            }
            x += w;
        }
    };
    let row_h = |cells: &[(String, bool)]| -> f64 {
        let lines = cells.iter().enumerate().map(|(i, (t, _))| {
            wrap_text(font, t, col_ws.get(i).copied().unwrap_or(50.0) - 6.0, size).len()
        }).max().unwrap_or(1);
        (lines as f64 * size * 1.3 + 6.0).max(row_min_h)
            .min((geom.bottom - geom.top).max(40.0))
    };
    let header_cells: Option<Vec<(String, bool)>> = header
        .map(|hs| hs.iter().map(|h| (h.clone(), true)).collect());
    let header_h = header_cells.as_ref().map(|c| row_h(c).max(24.0)).unwrap_or(0.0);
    if let Some(hc) = &header_cells {
        if y + header_h > geom.bottom {
            pages.push(geom.new_page());
            y = geom.top;
        }
        let page = pages.last_mut().unwrap();
        draw_row(page, y, hc, header_h, true, header_fill);
        y += header_h;
    }
    for row in rows {
        let h = row_h(row);
        if y + h > geom.bottom && y > geom.top {
            pages.push(geom.new_page());
            y = geom.top;
            if let Some(hc) = &header_cells {
                let page = pages.last_mut().unwrap();
                draw_row(page, y, hc, header_h, true, header_fill);
                y += header_h;
            }
        }
        let page = pages.last_mut().unwrap();
        draw_row(page, y, row, h, false, false);
        y += h;
    }
    y
}
fn pdf_serialize(pages: &[PdfPage], font: Option<&PdfFont>) -> Vec<u8> {
    // 收集用字
    let mut used: Vec<(u16, u32)> = Vec::new();
    if let Some(f) = font {
        let mut seen: HashSet<u16> = HashSet::new();
        for page in pages {
            for op in &page.ops {
                if let PdfOp::Text { text, .. } = op {
                    for c in text.chars() {
                        if let Some(g) = f.cmap.get(&(c as u32)) {
                            if seen.insert(*g) {
                                used.push((*g, c as u32));
                            }
                        }
                    }
                }
            }
        }
        used.sort();
    }
    let encode = |text: &str| -> String {
        match font {
            Some(f) => text.chars().map(|c| {
                format!("{:04X}", f.cmap.get(&(c as u32)).copied().unwrap_or(0))
            }).collect(),
            None => text.encode_utf16().map(|u| format!("{u:04X}")).collect(),
        }
    };
    let mut objects: Vec<Vec<u8>> = Vec::new();
    let n_pages = pages.len();
    // 1 catalog, 2 pages, 3 font, 4 cidfont, 5 descriptor, 6 fontfile, 7 tounicode,
    // 8.. page/content 交替
    let page_ids: Vec<usize> = (0..n_pages).map(|i| 8 + i * 2).collect();
    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objects.push(format!("<< /Type /Pages /Kids [{}] /Count {} >>",
        page_ids.iter().map(|i| format!("{i} 0 R")).collect::<Vec<_>>().join(" "),
        n_pages).into_bytes());
    match font {
        Some(f) => {
            objects.push(format!(
                "<< /Type /Font /Subtype /Type0 /BaseFont /{} /Encoding /Identity-H /DescendantFonts [4 0 R] /ToUnicode 7 0 R >>",
                f.name).into_bytes());
            let w_arr: Vec<String> = used.iter().map(|(g, _)| {
                format!("{} [{}]", g,
                        f.widths.get(*g as usize).copied().unwrap_or(1000.0) as i32)
            }).collect();
            objects.push(format!(
                "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor 5 0 R /DW 1000 /W [{}] >>",
                f.name, w_arr.join(" ")).into_bytes());
            objects.push(format!(
                "<< /Type /FontDescriptor /FontName /{} /Flags 4 /FontBBox [{} {} {} {}] /Ascent {} /Descent {} /CapHeight 700 /StemV 80 /FontFile2 6 0 R >>",
                f.name, f.bbox[0], f.bbox[1], f.bbox[2], f.bbox[3],
                f.ascent, f.descent).into_bytes());
            let mut ff = format!("<< /Length {} /Length1 {} >>\nstream\n",
                                 f.data.len(), f.data.len()).into_bytes();
            ff.extend_from_slice(&f.data);
            ff.extend_from_slice(b"\nendstream");
            objects.push(ff);
            let mut cmap = String::from(
                "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n");
            for chunk in used.chunks(100) {
                cmap.push_str(&format!("{} beginbfchar\n", chunk.len()));
                for (g, cp) in chunk {
                    let uni: String = char::from_u32(*cp)
                        .map(|c| c.to_string().encode_utf16().map(|u| format!("{u:04X}")).collect())
                        .unwrap_or_else(|| format!("{cp:04X}"));
                    cmap.push_str(&format!("<{g:04X}> <{uni}>\n"));
                }
                cmap.push_str("endbfchar\n");
            }
            cmap.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
            objects.push(format!("<< /Length {} >>\nstream\n{}endstream",
                                 cmap.len(), cmap).into_bytes());
        }
        None => {
            objects.push(b"<< /Type /Font /Subtype /Type0 /BaseFont /STSong-Light /Encoding /UniGB-UCS2-H /DescendantFonts [4 0 R] >>".to_vec());
            objects.push(b"<< /Type /Font /Subtype /CIDFontType0 /BaseFont /STSong-Light /CIDSystemInfo << /Registry (Adobe) /Ordering (GB1) /Supplement 2 >> /DW 1000 >>".to_vec());
            objects.push(b"<< >>".to_vec());
            objects.push(b"<< >>".to_vec());
            objects.push(b"<< >>".to_vec());
        }
    }
    for (i, page) in pages.iter().enumerate() {
        let content_id = page_ids[i] + 1;
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.2} {:.2}] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
            page.w, page.h, content_id).into_bytes());
        let mut content = String::new();
        for op in &page.ops {
            match op {
                PdfOp::Text { x, y, size, bold, text } => {
                    content.push_str(&format!(
                        "BT /F1 {:.2} Tf {}1 0 0 1 {:.2} {:.2} Tm <{}> Tj ET\n",
                        size,
                        if *bold { "2 Tr 0.35 w " } else { "0 Tr " },
                        x, page.h - y, encode(text)));
                }
                PdfOp::Line { x1, y1, x2, y2, w } => {
                    content.push_str(&format!(
                        "{:.2} w {:.2} {:.2} m {:.2} {:.2} l S\n",
                        w, x1, page.h - y1, x2, page.h - y2));
                }
                PdfOp::Rect { x, y, w, h, fill } => {
                    if let Some((r, g, b)) = fill {
                        content.push_str(&format!(
                            "{r:.3} {g:.3} {b:.3} rg {:.2} {:.2} {:.2} {:.2} re f 0 g\n",
                            x, page.h - y - h, w, h));
                    }
                    content.push_str(&format!(
                        "0.5 w {:.2} {:.2} {:.2} {:.2} re S\n",
                        x, page.h - y - h, w, h));
                }
            }
        }
        objects.push(format!("<< /Length {} >>\nstream\n{}endstream",
                             content.len(), content).into_bytes());
    }
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets: Vec<usize> = Vec::new();
    for (i, obj) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(obj);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for off in &offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
        objects.len() + 1, xref).as_bytes());
    out
}

fn tpl_col_widths_pt(tpl: &Value, geom: &PageGeom) -> Vec<f64> {
    let cols = tpl.get("cols").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    let sum: f64 = cols.iter().map(|c| fnum(c, "width")).sum();
    let total = if sum > 0.0 && sum < 100.0 {
        geom.content_w() * sum / 100.0
    } else {
        geom.content_w()
    };
    let denom = if sum > 0.0 { sum } else { 1.0 };
    cols.iter().map(|c| total * fnum(c, "width") / denom).collect()
}
/// 生产通知单 PDF：标题22、其余10号，页面/边距/列宽/显隐照模板，部门确认固定格式。
pub(crate) fn build_notice_pdf(raw: &HashMap<String, Vec<Value>>, n: &Value) -> Vec<u8> {
    let tpl = template_of(raw, "notice");
    let geom = page_geom(&tpl);
    let font = find_pdf_font();
    let f = font.as_ref();
    let mut pages = vec![geom.new_page()];
    let mut y = geom.top;
    // 标题 22
    {
        let page = pages.last_mut().unwrap();
        pdf_text_center(page, f, (geom.left + geom.right) / 2.0, y + 22.0,
                        22.0, true, &s(&tpl, "title"));
    }
    y += 34.0;
    // 信息栏 10
    let infos = tpl.get("infos").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    let info_text = infos.iter().map(|inf| format!("{}：{}", s(inf, "label"),
        info_val(raw, n, &s(inf, "field"), Some(inf))))
        .collect::<Vec<_>>().join("    ");
    for line in wrap_text(f, &info_text, geom.content_w(), 10.0) {
        let page = pages.last_mut().unwrap();
        pdf_text(page, geom.left, y + 10.0, 10.0, false, &line);
        y += 15.0;
    }
    y += 4.0;
    let col_ws = tpl_col_widths_pt(&tpl, &geom);
    let heads = tpl_heads(&tpl, &["序号", "产品编号", "产品名称",
        "带扣/带线/其他规格描述", "凝胶规格", "基材规格&颜色", "订单数量",
        "订单交期", "备注"]);
    let cols = tpl.get("cols").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    let rows: Vec<Vec<(String, bool)>> = notice_lines_of(n).iter().enumerate()
        .map(|(i, ln)| {
            (0..heads.len()).map(|ci| {
                let field = cols.get(ci).map(|c| s(c, "field")).unwrap_or_default();
                (field_val(raw, ln, &field, i, cols.get(ci)),
                 ![2, 3, 8].contains(&ci))
            }).collect()
        }).collect();
    let row_min = (fnum(&tpl, "row_height") * 0.75).clamp(18.0, 90.0);
    y = pdf_table(&mut pages, &geom, f, y, &col_ws, Some(&heads), &rows,
                  10.0, row_min, false);
    let show = |k: &str| tpl.get(k).and_then(|x| x.as_bool()).unwrap_or(true);
    let ensure = |pages: &mut Vec<PdfPage>, y: &mut f64, need: f64| {
        if *y + need > geom.bottom {
            pages.push(geom.new_page());
            *y = geom.top;
        }
    };
    if show("show_spare") && col_ws.len() >= 4 {
        let w3: f64 = col_ws.iter().take(3).sum();
        let rest: f64 = col_ws.iter().skip(3).sum();
        let spare = s(n, "spare_note");
        let spare = if spare.is_empty() { "/".to_string() } else { spare };
        y = pdf_table(&mut pages, &geom, f, y, &[w3, rest], None,
                      &[vec![("备品说明：".into(), false), (spare, false)]],
                      10.0, 22.0, false);
    }
    // 文件确认部门固定格式两行
    if col_ws.len() >= 2 {
        let label_w: f64 = col_ws.iter().take(2).sum();
        let dept_w = (col_ws.iter().sum::<f64>() - label_w) / 5.0;
        let ws = vec![label_w, dept_w, dept_w, dept_w, dept_w, dept_w];
        y = pdf_table(&mut pages, &geom, f, y, &ws, None, &[
            vec![("文件确认部门：".into(), true), ("技术部：".into(), false),
                 ("生产部：".into(), false), ("采购部：".into(), false),
                 ("品质部：".into(), false), ("财务部：".into(), false)],
            vec![("".into(), true), ("日期：".into(), false), ("日期：".into(), false),
                 ("日期：".into(), false), ("日期：".into(), false),
                 ("日期".into(), false)],
        ], 10.0, 26.0, false);
    }
    let check = |opts: &[&str], sel: &[String]| -> String {
        opts.iter().map(|o| format!("{} {o}",
            if sel.iter().any(|x| x == o) { "☑" } else { "□" }))
            .collect::<Vec<_>>().join("    ")
    };
    let payment: Vec<String> = n.get("payment").and_then(|x| x.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(|v| v.to_string())).collect())
        .unwrap_or_default();
    let mut lines: Vec<String> = Vec::new();
    if show("show_payment") {
        lines.push(format!("付款方式：  {}", check(&PAY_OPTS, &payment)));
    }
    if show("show_shipping") {
        lines.push(format!("发货方式：  {}",
            check(&["国际货代", "快递", "物流"], &[s(n, "shipping")])));
    }
    if show("show_freight") {
        lines.push(format!("运费支付：  {}",
            check(&["客户已预付", "到付", "我司承担"], &[s(n, "freight")])));
    }
    for line in lines {
        for wl in wrap_text(f, &line, geom.content_w(), 10.0) {
            ensure(&mut pages, &mut y, 16.0);
            let page = pages.last_mut().unwrap();
            pdf_text(page, geom.left, y + 12.0, 10.0, false, &wl);
            y += 16.0;
        }
    }
    if show("show_sign") {
        ensure(&mut pages, &mut y, 30.0);
        y += 8.0;
        let page = pages.last_mut().unwrap();
        pdf_text(page, geom.left + 40.0, y + 12.0, 10.0, false,
                 &format!("审核：{}", s(n, "auditor")));
        pdf_text(page, geom.left + geom.content_w() / 2.0, y + 12.0, 10.0, false,
                 &format!("制表：{}", s(n, "maker")));
        y += 24.0;
    }
    ensure(&mut pages, &mut y, 20.0);
    y += 6.0;
    let page = pages.last_mut().unwrap();
    pdf_text(page, geom.left, y + 10.0, 10.0, false, &s(&tpl, "company"));
    pdf_text_right(page, f, geom.right, y + 10.0, 10.0, false,
                   &format!("表单编号：{}", s(&tpl, "form_no")));
    pdf_serialize(&pages, f)
}
/// BOM PDF：母版标题18/右上8/正文10，页脚第x页/共y页+表单编号，页面照模板。
pub(crate) fn build_bom_pdf(raw: &HashMap<String, Vec<Value>>, bom: &Value) -> Vec<u8> {
    let tpl = template_of(raw, "bom");
    let geom = page_geom(&tpl);
    let font = find_pdf_font();
    let f = font.as_ref();
    let prod_name = find_in(raw, "items", "code", &s(bom, "item_code"))
        .map(|v| s(v, "name")).filter(|n| !n.is_empty())
        .unwrap_or_else(|| s(bom, "item_code"));
    let mut pages = vec![geom.new_page()];
    let mut y = geom.top;
    {
        let page = pages.last_mut().unwrap();
        pdf_text(page, geom.left, y + 16.0, 15.0, true, "荃鼎医疗");
        pdf_text(page, geom.left, y + 29.0, 8.0, false,
                 &s(&tpl, "company"));
        pdf_text_center(page, f, (geom.left + geom.right) / 2.0, y + 22.0,
                        18.0, true, &s(&tpl, "title"));
        let date = s(bom, "created_at").chars().take(10).collect::<String>()
            .replace('-', "/");
        for (i, line) in [
            format!("文件编号 ：{}", s(bom, "item_code")),
            format!("版本：{:.1}", fnum(bom, "version")),
            format!("制定日期：{date}"),
        ].iter().enumerate() {
            pdf_text_right(page, f, geom.right, y + 10.0 + i as f64 * 11.0,
                           8.0, true, line);
        }
        page.ops.push(PdfOp::Line {
            x1: geom.left, y1: y + 38.0, x2: geom.right, y2: y + 38.0, w: 1.2,
        });
    }
    y += 46.0;
    {
        let page = pages.last_mut().unwrap();
        let cw = geom.content_w();
        pdf_text(page, geom.left, y + 10.0, 10.0, true,
                 &format!("客户名称：{}", s(bom, "customer")));
        pdf_text(page, geom.left + cw * 0.38, y + 10.0, 10.0, true,
                 &format!("产品编码：{}", s(bom, "item_code")));
        pdf_text(page, geom.left + cw * 0.62, y + 10.0, 10.0, true,
                 &format!("产品名称：{prod_name}"));
    }
    y += 18.0;
    let col_ws = tpl_col_widths_pt(&tpl, &geom);
    let heads = tpl_heads(&tpl, &["序号", "物料编码", "物料名称", "单位",
                                 "单件用量", "备注"]);
    let cols = tpl.get("cols").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    let rows: Vec<Vec<(String, bool)>> = bom_paper_rows(raw, bom).iter()
        .map(|r| {
            let vals = [r.no.clone(), r.code.clone(), r.name.clone(),
                        r.uom.clone(), r.qty_text.clone(), r.remark.clone()];
            vals.iter().enumerate().map(|(ci, v)| {
                let custom = cols.get(ci).filter(|c| s(c, "field") == "custom")
                    .map(|c| s(c, "custom"));
                (custom.unwrap_or_else(|| v.clone()), ci != 2)
            }).collect()
        }).collect();
    let row_min = (fnum(&tpl, "row_height") * 0.75).clamp(14.0, 60.0);
    y = pdf_table(&mut pages, &geom, f, y, &col_ws, Some(&heads), &rows,
                  10.0, row_min, true);
    if y + 44.0 > geom.bottom {
        pages.push(geom.new_page());
        y = geom.top;
    }
    {
        let page = pages.last_mut().unwrap();
        let cw = geom.content_w();
        pdf_text(page, geom.left, y + 26.0, 10.0, false, "编制：");
        pdf_text_center(page, f, geom.left + cw / 2.0, y + 26.0, 10.0, false, "审核：");
        pdf_text_center(page, f, geom.left + cw * 0.82, y + 26.0, 10.0, false, "批准：");
    }
    let total = pages.len();
    for (i, page) in pages.iter_mut().enumerate() {
        pdf_text_center(page, f, (geom.left + geom.right) / 2.0,
                        geom.h - 18.0, 9.0, false,
                        &format!("第 {} 页 / 共 {} 页", i + 1, total));
        pdf_text_right(page, f, geom.right, geom.h - 18.0, 9.0, false,
                       &format!("表单编号：{}", s(&tpl, "form_no")));
    }
    pdf_serialize(&pages, f)
}

// ---------- 启动：预置补齐 + 重置登录密码 flag（Go Store.load） ----------
pub(crate) fn startup_prepare(data: Data) -> (Data, String) {
    if !data.error.is_empty() {
        return (data, String::new());
    }
    let flag = db_path().with_file_name("重置登录密码.flag");
    let flag_pending = flag.exists();
    let seed = read_db_raw(&seed_db_path());
    let mut raw = data.raw.clone();
    let mut counters = data.counters.clone();
    let mut changed = false;
    let mut notes: Vec<String> = Vec::new();
    if flag_pending {
        for p in raw.entry("people".into()).or_default().iter_mut() {
            if let Some(o) = p.as_object_mut() {
                let _ = o.remove("password_hash");
            }
        }
        changed = true;
        notes.push("已按「重置登录密码.flag」清空全部登录密码，请在基础信息-人员里重设".into());
    }
    if let Some((seed_raw, _, _)) = &seed {
        if merge_seed(&mut raw, &mut counters, seed_raw) {
            changed = true;
            notes.push("预置物料/签名/设备已按种子库补齐".into());
        }
    }
    if !changed {
        return (data, String::new());
    }
    match save_data(&data, &raw, &counters) {
        Ok(_) => {
            if flag_pending {
                let _ = std::fs::remove_file(&flag);
            }
            (load_data(), notes.join("；"))
        }
        Err(e) if e == "EXTERNAL_CHANGED" => {
            (load_data(),
             "数据已被 Go 版/其他程序更新，已刷新；预置补齐未写入，下次启动再补".into())
        }
        Err(e) => (data, format!("启动补齐保存失败：{e}")),
    }
}

impl Erp {
    fn perm_ok(&mut self, perm: &str, label: &str) -> bool {
        if self.has_perm(perm) {
            true
        } else {
            self.notice = format!("操作人 {} 没有{label}权限，请在基础信息-人员里开通",
                                  self.operator);
            false
        }
    }
    fn persist_company(&mut self, raw: HashMap<String, Vec<Value>>,
                       counters: serde_json::Map<String, Value>, company: &str)
        -> Result<(), String> {
        match save_data_company(&self.data, &raw, &counters, company) {
            Ok(_) => {
                self.data = load_data();
                self.tpl_work = None;
                self.tpl_sel.clear();
                self.notice_sel.clear();
                self.bom_sel_product.clear();
                self.bom_sel_id.clear();
                self.refilter();
                Ok(())
            }
            Err(e) if e == "EXTERNAL_CHANGED" => {
                self.data = load_data();
                self.refilter();
                self.notice = "数据已被 Go 版/其他程序更新，已刷新最新数据，请重新操作（未覆盖对方数据）".into();
                Err(e)
            }
            Err(e) => Err(e),
        }
    }
    pub(crate) fn export_notice(&mut self, id: &str, pdf: bool) {
        if !self.perm_ok("export", "导出") { return; }
        let Some(n) = find_in(&self.data.raw, "notices", "id", id).cloned() else {
            self.notice = format!("生产通知单 {id} 不存在");
            return;
        };
        let (name, data) = if pdf {
            (format!("Notice_{id}.pdf"), build_notice_pdf(&self.data.raw, &n))
        } else {
            (format!("Notice_{id}.xlsx"), build_notice_xlsx(&self.data.raw, &n))
        };
        match write_export_file(&name, &data) {
            Ok(path) => {
                self.notice = format!("已导出到 {}（{} KB）{}",
                    path.display(), data.len() / 1024,
                    if pdf { "，已调用系统阅读器打开，在阅读器里打印" } else { "" });
                if pdf {
                    open_system(&path);
                }
            }
            Err(e) => self.notice = e,
        }
    }
    pub(crate) fn export_bom(&mut self, id: &str, pdf: bool) {
        if !self.perm_ok("export", "导出") { return; }
        let Some(bom) = find_in(&self.data.raw, "boms", "id", id).cloned() else {
            self.notice = format!("BOM {id} 不存在");
            return;
        };
        let base = format!("BOM_{}_v{}", s(&bom, "item_code"),
                           fnum(&bom, "version") as i64);
        let (name, data) = if pdf {
            (format!("{base}.pdf"), build_bom_pdf(&self.data.raw, &bom))
        } else {
            (format!("{base}.xlsx"), build_bom_xlsx(&self.data.raw, &bom))
        };
        match write_export_file(&name, &data) {
            Ok(path) => {
                self.notice = format!("已导出到 {}（{} KB）{}",
                    path.display(), data.len() / 1024,
                    if pdf { "，已调用系统阅读器打开，在阅读器里打印" } else { "" });
                if pdf {
                    open_system(&path);
                }
            }
            Err(e) => self.notice = e,
        }
    }
    pub(crate) fn export_csv_file(&mut self, kind: &str) {
        if !self.perm_ok("export", "导出") { return; }
        let data = export_csv(&self.data.raw, kind);
        match write_export_file(kind, data.as_bytes()) {
            Ok(path) => self.notice = format!("已导出到 {}", path.display()),
            Err(e) => self.notice = e,
        }
    }
    fn read_path_file(&mut self) -> Option<String> {
        let path = self.path_input.trim().trim_matches('"').to_string();
        if path.is_empty() {
            self.notice = "请先填写文件路径，或点「浏览」选择文件".into();
            return None;
        }
        match std::fs::read_to_string(&path) {
            Ok(t) => Some(t),
            Err(e) => {
                self.notice = format!("读取 {path} 失败：{e}（CSV 请另存为 UTF-8）");
                None
            }
        }
    }
    fn browse_file(&mut self, ext: &str, label: &str) {
        let picked = rfd::FileDialog::new()
            .add_filter(label, &[ext])
            .set_title(format!("选择{label}文件"))
            .pick_file();
        if let Some(p) = picked {
            self.path_input = p.display().to_string();
            self.notice = format!("已选择 {}", self.path_input);
        }
    }
    fn do_backup(&mut self) {
        if !self.perm_ok("model", "模型与设置") { return; }
        let text = backup_json(&self.data.raw, &self.data.counters, &self.data.company);
        let stamp = now_str().replace(['-', ' ', ':'], "");
        let name = format!("qd_erp_backup_{stamp}.json");
        match write_export_file(&name, text.as_bytes()) {
            Ok(path) => self.notice = format!(
                "备份已保存到 {}（不含登录密码哈希，恢复后需重设密码）", path.display()),
            Err(e) => self.notice = e,
        }
    }
    fn do_restore(&mut self) {
        if !self.perm_ok("model", "模型与设置") { return; }
        let Some(text) = self.read_path_file() else { return };
        match restore_backup(&text) {
            Ok((raw, counters, company)) => {
                match self.persist_company(raw, counters, &company) {
                    Ok(_) => self.notice = "备份已恢复（登录密码需在人员编辑里重设）".into(),
                    Err(e) if e != "EXTERNAL_CHANGED" =>
                        self.notice = format!("恢复保存失败：{e}"),
                    _ => {}
                }
            }
            Err(e) => self.notice = e,
        }
        self.settings_confirm.clear();
    }
    fn do_clear(&mut self) {
        if !self.perm_ok("model", "模型与设置") { return; }
        let seed = read_db_raw(&seed_db_path());
        let seed_raw = seed.as_ref().map(|(r, _, _)| r);
        let (raw, counters) = cleared_state(&self.data.raw, seed_raw);
        let company = self.data.company.clone();
        match self.persist_company(raw, counters, &company) {
            Ok(_) => self.notice = if seed_raw.is_some() {
                "已清空全部数据（保留默认仓库、默认模板与种子设备）".into()
            } else {
                "已清空（保留默认仓库与模板；未找到种子库，现有设备已保留）".into()
            },
            Err(e) if e != "EXTERNAL_CHANGED" =>
                self.notice = format!("清空保存失败：{e}"),
            _ => {}
        }
        self.settings_confirm.clear();
    }
    fn do_demo(&mut self) {
        if !self.perm_ok("model", "模型与设置") { return; }
        match read_db_raw(&seed_db_path()) {
            Some((raw, counters, company)) => {
                let company = if company.is_empty() {
                    "东莞市荃鼎医疗用品有限公司".to_string()
                } else { company };
                match self.persist_company(raw, counters, &company) {
                    Ok(_) => self.notice = "演示数据（种子库）已恢复，当前数据已被覆盖".into(),
                    Err(e) if e != "EXTERNAL_CHANGED" =>
                        self.notice = format!("恢复演示保存失败：{e}"),
                    _ => {}
                }
            }
            None => self.notice = format!(
                "未找到种子库 {}，无法恢复演示数据（交付 zip 内附 qd_erp_seed.db，请与 exe 同目录）",
                seed_db_path().display()),
        }
        self.settings_confirm.clear();
    }
    fn do_import_items(&mut self) {
        if !self.perm_ok("items", "物料") { return; }
        let Some(text) = self.read_path_file() else { return };
        let mut raw = self.data.raw.clone();
        match import_items_csv(&mut raw, &text) {
            Ok((added, skipped)) => {
                let counters = self.data.counters.clone();
                match self.persist(raw, counters) {
                    Ok(_) => self.notice = format!(
                        "物料导入完成：新增 {added} 条，跳过 {skipped} 条（编码已存在）"),
                    Err(e) if e != "EXTERNAL_CHANGED" =>
                        self.notice = format!("导入保存失败：{e}"),
                    _ => {}
                }
            }
            Err(e) => self.notice = e,
        }
    }
    fn do_import_opening(&mut self) {
        if !self.perm_ok("stockentries", "库存单据") { return; }
        let Some(text) = self.read_path_file() else { return };
        let mut raw = self.data.raw.clone();
        let mut counters = self.data.counters.clone();
        match import_opening_csv(&mut raw, &mut counters, &text) {
            Ok((rows, se_id)) => match self.persist(raw, counters) {
                Ok(_) => self.notice = format!(
                    "期初库存导入完成：{rows} 行，入库单据 {se_id}（导错可在库存单据整单冲销）"),
                Err(e) if e != "EXTERNAL_CHANGED" =>
                    self.notice = format!("导入保存失败：{e}"),
                _ => {}
            },
            Err(e) => self.notice = e,
        }
    }
}

impl Erp {
    /// 仪表台：结存/工单进度/低库存/临期过期批次/设备校准保养预警/仓库分布/最近台账。
    pub(crate) fn render_dashboard(&self) -> impl IntoElement {
        let raw = &self.data.raw;
        let alerts = dashboard_alerts(raw, &today_str());
        let bins = bins_with_reserved(raw);
        let bin_count = bins.iter().filter(|b| b.3 > 0.0).count();
        let open_wo = alerts.wo_not_started + alerts.wo_in_process;
        let mut by_wh: Vec<(String, usize)> = Vec::new();
        for b in bins.iter().filter(|b| b.3 > 0.0) {
            match by_wh.iter_mut().find(|(w, _)| *w == b.1) {
                Some(e) => e.1 += 1,
                None => by_wh.push((b.1.clone(), 1)),
            }
        }
        by_wh.sort_by(|a, b| b.1.cmp(&a.1));
        let max_wh = by_wh.iter().map(|(_, n)| *n).max().unwrap_or(1).max(1);
        let card = |k: &str, v: String, d: String, bad: bool| {
            div().w(px(230.)).p_4().rounded_lg().bg(rgb(0xffffff)).border_1()
                .border_color(rgb(0xe2e8f2)).flex().flex_col().gap_1()
                .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(k.to_string()))
                .child(div().text_2xl().font_weight(gpui::FontWeight::BOLD)
                    .text_color(if bad { rgb(0xdc2626) } else { rgb(0x17233a) })
                    .child(v))
                .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(d))
        };
        let pill = |text: &str, bad: bool| {
            div().px_2().py_1().rounded_md().text_sm().flex_none()
                .bg(if bad { rgb(0xfee2e2) } else { rgb(0xfef3c7) })
                .text_color(if bad { rgb(0xb91c1c) } else { rgb(0x92400e) })
                .child(text.to_string())
        };
        let mut todo = div().flex().flex_col().gap_2().rounded_lg()
            .bg(rgb(0xffffff)).border_1().border_color(rgb(0xe2e8f2)).p_4()
            .child(div().font_weight(gpui::FontWeight::BOLD)
                .child("待办：低库存 / 临期过期批次 / 设备到期"));
        if alerts.low.is_empty() && alerts.expiring.is_empty() && alerts.equip.is_empty() {
            todo = todo.child(div().text_color(rgb(0x5b6b7f)).child("没有预警"));
        }
        for (code, name, q, min, uom) in alerts.low.iter().take(30) {
            todo = todo.child(div().flex().items_center().gap_2().text_sm()
                .child(pill("低库存", true))
                .child(div().child(format!("{code} {name} 结存 {} {uom}，最低 {}",
                                           fmt_qty(*q), fmt_qty(*min)))));
        }
        for (code, name, batch, wh, q, expiry, expired) in alerts.expiring.iter().take(30) {
            todo = todo.child(div().flex().items_center().gap_2().text_sm()
                .child(pill(if *expired { "已过期" } else { "临期" }, *expired))
                .child(div().child(format!(
                    "{code} {name} 批次 {batch}（{wh}）{}，到期 {expiry}",
                    fmt_qty(*q)))));
        }
        for (code, name, kind, date, expired) in alerts.equip.iter().take(30) {
            todo = todo.child(div().flex().items_center().gap_2().text_sm()
                .child(pill(if *expired { "已过期" } else { "临期" }, *expired))
                .child(div().child(format!("设备 {code} {name} {kind}到期 {date}"))));
        }
        let mut wh_panel = div().flex().flex_col().gap_2().rounded_lg()
            .bg(rgb(0xffffff)).border_1().border_color(rgb(0xe2e8f2)).p_4()
            .child(div().font_weight(gpui::FontWeight::BOLD).child("各仓库结存条数"));
        if by_wh.is_empty() {
            wh_panel = wh_panel.child(div().text_color(rgb(0x5b6b7f)).child("暂无库存"));
        }
        for (wh, n) in &by_wh {
            wh_panel = wh_panel.child(div().flex().items_center().gap_2().text_sm()
                .child(div().w(px(120.)).flex_none().child(wh.clone()))
                .child(div().flex_1().h(px(12.)).rounded_md().bg(rgb(0xe8eef7))
                    .child(div().h_full().rounded_md().bg(rgb(0x2563eb))
                        .w(px(420.0 * *n as f32 / max_wh as f32))))
                .child(div().child(format!("{n} 条"))));
        }
        let ledger = rows_of(raw, "ledger");
        let mut recent = div().flex().flex_col().gap_1().rounded_lg()
            .bg(rgb(0xffffff)).border_1().border_color(rgb(0xe2e8f2)).p_4()
            .child(div().font_weight(gpui::FontWeight::BOLD).child("最近库存台账"));
        for e in ledger.iter().rev().take(10) {
            let name = find_in(raw, "items", "code", &s(e, "item_code"))
                .map(|v| s(v, "name")).unwrap_or_default();
            recent = recent.child(div().text_sm().child(format!(
                "{}  {} {}  {}  批次{}  {:+}  结存{}  {} {}",
                s(e, "posting_time"), s(e, "item_code"), name, s(e, "warehouse"),
                s(e, "batch_no"), fnum(e, "actual_qty"),
                fmt_qty(fnum(e, "qty_after_transaction")),
                purpose_cn(&s(e, "purpose")), s(e, "voucher_no"))));
        }
        div().id("dashboard-scroll").size_full().overflow_y_scroll()
            .flex().flex_col().gap_4()
            .child(div().text_xl().font_weight(gpui::FontWeight::BOLD).child("仪表台"))
            .when(!self.notice.is_empty(), |d| d.child(
                div().text_sm().text_color(rgb(0x166534)).child(self.notice.clone())))
            .child(div().flex().flex_wrap().gap_3()
                .child(card("库存结存", bin_count.to_string(),
                            "条结存（物料×仓库×批次）".into(), false))
                .child(card("进行中工单", open_wo.to_string(),
                            format!("未开工 {} · 生产中 {} · 已完成 {}",
                                    alerts.wo_not_started, alerts.wo_in_process,
                                    alerts.wo_completed), false))
                .child(card("物料 / BOM",
                            format!("{} / {}", rows_of(raw, "items").len(),
                                    rows_of(raw, "boms").len()),
                            format!("启用批次管理 {} 种", rows_of(raw, "items")
                                .iter().filter(|i| fbool(i, "has_batch")).count()),
                            false))
                .child(card("低库存预警", alerts.low.len().to_string(),
                            format!("临期/过期批次 {} 条 · 设备到期 {} 项",
                                    alerts.expiring.len(), alerts.equip.len()),
                            !alerts.low.is_empty())))
            .child(wh_panel)
            .child(todo)
            .child(recent)
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(format!(
                "与 Go 版共用数据库 {}。GPUI v0.7.0 全模块可写：主数据/批次/库存单据/BOM/通知单/工单/表单模板，Excel 与 PDF 导出打印、CSV 导入导出、备份恢复、仪表台预警（临期 30 天）。",
                self.data.db_path)))
    }
}

impl Erp {
    fn tpl_load(&mut self, work: Value) {
        let (ml, mr, mt, mb) = tpl_margins(&work);
        let num = |k: &str, d: f64| {
            let v = fnum(&work, k);
            fmt_qty(if v == 0.0 { d } else { v })
        };
        let mut texts = vec![String::new(); 400];
        texts[0] = s(&work, "title");
        texts[1] = s(&work, "form_no");
        texts[2] = s(&work, "company");
        texts[3] = num("font_size", 13.0);
        texts[4] = num("row_height", 30.0);
        texts[5] = num("line_height", 1.5);
        texts[6] = fmt_qty(mt);
        texts[7] = fmt_qty(mb);
        texts[8] = fmt_qty(ml);
        texts[9] = fmt_qty(mr);
        texts[10] = num("title_size", 29.0);
        texts[11] = num("info_size", 13.0);
        texts[12] = num("header_size", 13.0);
        texts[13] = num("footer_size", 13.0);
        texts[14] = num("pad_y", 4.0);
        texts[15] = num("pad_x", 6.0);
        if let Some(cols) = work.get("cols").and_then(|c| c.as_array()) {
            for (i, c) in cols.iter().enumerate() {
                texts[100 + i] = s(c, "header");
                texts[200 + i] = fmt_qty(fnum(c, "width"));
            }
        }
        if let Some(infos) = work.get("infos").and_then(|c| c.as_array()) {
            for (i, inf) in infos.iter().enumerate() {
                texts[300 + i] = s(inf, "label");
            }
        }
        self.tpl_sel = s(&work, "id");
        self.tpl_texts = texts;
        self.tpl_work = Some(work);
    }
    pub(crate) fn tpl_sync_text(&mut self, idx: usize) {
        let Some(work) = &mut self.tpl_work else { return };
        let text = self.tpl_texts.get(idx).cloned().unwrap_or_default();
        let Some(o) = work.as_object_mut() else { return };
        let set_str = |o: &mut serde_json::Map<String, Value>, k: &str, v: &str| {
            o.insert(k.into(), Value::String(v.to_string()));
        };
        let set_num = |o: &mut serde_json::Map<String, Value>, k: &str, v: &str| {
            if let Ok(n) = v.trim().parse::<f64>() {
                o.insert(k.into(), serde_json::json!(n));
            }
        };
        match idx {
            0 => set_str(o, "title", &text),
            1 => set_str(o, "form_no", &text),
            2 => set_str(o, "company", &text),
            3 => set_num(o, "font_size", &text),
            4 => set_num(o, "row_height", &text),
            5 => set_num(o, "line_height", &text),
            6 => set_num(o, "margin_top", &text),
            7 => set_num(o, "margin_bottom", &text),
            8 => set_num(o, "margin_left", &text),
            9 => set_num(o, "margin_right", &text),
            10 => set_num(o, "title_size", &text),
            11 => set_num(o, "info_size", &text),
            12 => set_num(o, "header_size", &text),
            13 => set_num(o, "footer_size", &text),
            14 => set_num(o, "pad_y", &text),
            15 => set_num(o, "pad_x", &text),
            100..=199 => {
                if let Some(c) = o.get_mut("cols").and_then(|c| c.as_array_mut())
                    .and_then(|a| a.get_mut(idx - 100)) {
                    if let Some(co) = c.as_object_mut() {
                        co.insert("header".into(), Value::String(text));
                    }
                }
            }
            200..=299 => {
                if let Ok(n) = text.trim().parse::<f64>() {
                    if let Some(cols) = o.get_mut("cols").and_then(|c| c.as_array_mut()) {
                        let others: f64 = cols.iter().enumerate()
                            .filter(|(i, _)| *i != idx - 200)
                            .map(|(_, c)| fnum(c, "width")).sum();
                        // 列宽不超页面边距内容区（总和 ≤100%），同 Go 编辑器钳制
                        let w = n.max(2.0).min((100.0 - others).max(2.0));
                        if let Some(c) = cols.get_mut(idx - 200) {
                            if let Some(co) = c.as_object_mut() {
                                co.insert("width".into(), serde_json::json!(w));
                            }
                        }
                    }
                }
            }
            300..=399 => {
                if let Some(inf) = o.get_mut("infos").and_then(|c| c.as_array_mut())
                    .and_then(|a| a.get_mut(idx - 300)) {
                    if let Some(io) = inf.as_object_mut() {
                        io.insert("label".into(), Value::String(text));
                    }
                }
            }
            _ => {}
        }
    }
    fn tpl_save_action(&mut self) {
        if !self.perm_ok("templates", "表单模板") { return; }
        let Some(work) = self.tpl_work.clone() else { return };
        let mut raw = self.data.raw.clone();
        match save_template(&mut raw, &work) {
            Ok(saved) => {
                let counters = self.data.counters.clone();
                match self.persist(raw, counters) {
                    Ok(_) => {
                        let id = s(&saved, "id");
                        if let Some(t) = templates_or_default(&self.data.raw)
                            .into_iter().find(|t| s(t, "id") == id) {
                            self.tpl_load(t);
                        }
                        self.notice = "模板已保存，通知单/BOM 纸面、Excel 导出与 PDF 打印同步生效".into();
                    }
                    Err(e) if e != "EXTERNAL_CHANGED" =>
                        self.notice = format!("模板保存失败：{e}"),
                    _ => {}
                }
            }
            Err(e) => self.notice = e,
        }
    }
    /// 工单/库存单据通用纸面（模板预览，字号照模板设置）
    fn render_generic_paper(&self, tpl: &Value) -> gpui::AnyElement {
        let kind = s(tpl, "kind");
        let (obj, rows_data): (Value, Vec<Value>) = if kind == "workorder" {
            let w = rows_of(&self.data.raw, "work_orders").first().cloned()
                .unwrap_or_else(|| serde_json::json!({
                    "id": "WO-示例", "production_item": "", "qty": 200,
                    "produced_qty": 0, "items": []}));
            let items = wo_items_of(&w);
            (w, items)
        } else {
            let e = rows_of(&self.data.raw, "stock_entries").first().cloned()
                .unwrap_or_else(|| serde_json::json!({
                    "id": "STE-示例", "purpose": "Material Receipt",
                    "posting_date": today_str(), "details": []}));
            let details = e.get("details").and_then(|d| d.as_array())
                .cloned().unwrap_or_default();
            (e, details)
        };
        let fs = fnum(tpl, "font_size");
        let fs = if fs <= 0.0 { 13.0 } else { fs } as f32;
        let title_fs = fnum(tpl, "title_size");
        let title_fs = if title_fs <= 0.0 { 29.0 } else { title_fs } as f32;
        let row_h = fnum(tpl, "row_height");
        let row_h = if row_h <= 0.0 { 30.0 } else { row_h } as f32;
        let cols = tpl.get("cols").and_then(|c| c.as_array()).cloned().unwrap_or_default();
        let infos = tpl.get("infos").and_then(|c| c.as_array()).cloned().unwrap_or_default();
        let cell = |text: String, w: f32, center: bool, h: f32| {
            let mut d = div().w(px(w)).flex_none().h(px(h)).px_2()
                .flex().items_center().border_r_1().border_color(rgb(0x333333))
                .whitespace_normal().overflow_hidden();
            if center { d = d.justify_center().text_center(); }
            d.child(text)
        };
        let total_w: f32 = cols.iter().map(|c| fnum(c, "width") as f32 * 9.8).sum();
        let mut paper = div().w(px(total_w + 48.)).bg(rgb(0xffffff)).shadow_md()
            .px_6().py_5().flex().flex_col().text_color(rgb(0x111111))
            .text_size(px(fs))
            .child(div().flex().justify_center()
                .child(div().text_size(px(title_fs))
                    .font_weight(gpui::FontWeight::BOLD).child(s(tpl, "title"))))
            .child(div().flex().flex_wrap().gap_x_6().gap_y_1().py_2()
                .children(infos.iter().map(|inf| {
                    div().child(format!("{}：{}", s(inf, "label"),
                        info_val(&self.data.raw, &obj, &s(inf, "field"), Some(inf))))
                })));
        let mut head = div().flex().border_1().border_color(rgb(0x333333))
            .font_weight(gpui::FontWeight::BOLD);
        for c in &cols {
            head = head.child(cell(s(c, "header"), fnum(c, "width") as f32 * 9.8,
                                   true, 36.));
        }
        paper = paper.child(head);
        if rows_data.is_empty() {
            paper = paper.child(div().py_4().text_color(rgb(0x5b6b7f))
                .child("暂无单据数据，纸面版式如上（建单后自动带入）"));
        }
        for (i, r) in rows_data.iter().enumerate() {
            let mut row = div().flex().border_l_1().border_r_1().border_b_1()
                .border_color(rgb(0x333333));
            for c in &cols {
                let field = s(c, "field");
                let center = !["item_name", "name"].contains(&field.as_str());
                row = row.child(cell(
                    field_val(&self.data.raw, r, &field, i, Some(c)),
                    fnum(c, "width") as f32 * 9.8, center, row_h));
            }
            paper = paper.child(row);
        }
        let show_sign = tpl.get("show_sign").and_then(|x| x.as_bool()).unwrap_or(true);
        if show_sign {
            paper = paper.child(div().flex().gap_24().px_16().pt_3()
                .child(div().child(if kind == "workorder" {
                    "生产确认：".to_string()
                } else {
                    "仓库确认：".to_string()
                }))
                .child(div().child("制表：")));
        }
        paper = paper.child(div().flex().justify_between().pt_6()
            .child(div().child(s(tpl, "company")))
            .child(div().child(format!("表单编号：{}", s(tpl, "form_no")))));
        paper.into_any_element()
    }
    fn tpl_preview(&self, tpl: &Value) -> gpui::AnyElement {
        match s(tpl, "kind").as_str() {
            "notice" => {
                let n = rows_of(&self.data.raw, "notices").first().cloned()
                    .unwrap_or_else(|| serde_json::json!({
                        "customer": "示例客户", "order_no": "QDW示例",
                        "salesman": "", "date": today_str(), "spare_note": "/",
                        "payment": ["货到付款"], "shipping": "快递",
                        "freight": "我司承担", "lines": [{
                            "item_code": "", "spec_desc": "示例规格",
                            "gel_spec": "", "substrate": "", "qty": 200,
                            "uom": "片", "due_date": today_str(), "remark": ""}]}));
                self.render_notice_paper_tpl(&n, Some(tpl))
            }
            "bom" => {
                let bom = rows_of(&self.data.raw, "boms").iter()
                    .find(|b| fbool(b, "is_default"))
                    .or_else(|| rows_of(&self.data.raw, "boms").first()).cloned();
                match bom {
                    Some(bom) => {
                        let prod = self.item_of(&s(&bom, "item_code"))
                            .unwrap_or(Value::Object(Default::default()));
                        self.render_bom_paper_tpl(&bom, &prod, Some(tpl))
                    }
                    None => div().p_6().text_color(rgb(0x5b6b7f))
                        .child("暂无 BOM 数据，先建一张 BOM 再看纸面").into_any_element(),
                }
            }
            _ => self.render_generic_paper(tpl),
        }
    }
    /// 表单模板：上清单下纸面，工具栏编辑（参数锁定原始引用，不显示参数名，
    /// 无自己填写，无表单版本显示）。
    pub(crate) fn render_templates(&mut self, cx: &mut Context<Self>)
        -> gpui::AnyElement {
        let list = templates_or_default(&self.data.raw);
        if self.tpl_work.is_none()
            || !list.iter().any(|t| s(t, "id") == self.tpl_sel) {
            let first = list.iter().find(|t| s(t, "id") == self.tpl_sel)
                .or_else(|| list.first()).cloned();
            if let Some(t) = first {
                self.tpl_load(t);
            }
        }
        let work = self.tpl_work.clone().unwrap_or_default();
        let kind_name = |k: &str| match k {
            "notice" => "生产通知单", "bom" => "BOM 物料清单",
            "workorder" => "生产工单", "stockentry" => "库存单据", _ => "表单",
        };
        let allowed = self.has_perm("templates");
        let btn_bg = if allowed { 0x2563eb } else { 0xb9c6d8 };
        let mut root = div().flex().flex_col().gap_3().size_full()
            .child(div().flex().items_center().gap_3()
                .child(div().text_xl().font_weight(gpui::FontWeight::BOLD)
                    .child("基础信息"))
                .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(
                    "上栏选模板，下栏纸面实时预览；栏目参数锁定原始引用，只能改栏目文字与列宽")));
        root = root.child(div().flex().gap_2().children(
            ["人员", "客户", "表单模板"].iter().enumerate().map(|(i, name)| {
                div().id(SharedString::from(format!("basic-tab-{i}")))
                    .px_4().py_1().rounded_md().cursor_pointer()
                    .bg(if self.basic_tab == i { rgb(0x2563eb) } else { rgb(0xe8eef7) })
                    .text_color(if self.basic_tab == i {
                        rgb(0xffffff)
                    } else {
                        rgb(0x17233a)
                    })
                    .child(name.to_string())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.basic_tab = i;
                        this.search.clear();
                        this.refilter();
                        window.focus(&this.focus, cx);
                        cx.notify();
                    }))
            })));
        if !self.notice.is_empty() {
            root = root.child(div().text_sm().text_color(rgb(0x166534))
                .child(self.notice.clone()));
        }
        // 上栏模板清单
        let mut upper = div().flex().flex_col().rounded_lg().bg(rgb(0xffffff))
            .border_1().border_color(rgb(0xe2e8f2)).p_3().gap_1()
            .child(div().font_weight(gpui::FontWeight::BOLD).child("模板清单"));
        for t in &list {
            let id = s(t, "id");
            let sel = id == self.tpl_sel;
            upper = upper.child(
                div().id(SharedString::from(format!("tpl-row-{id}")))
                    .flex().items_center().gap_3().px_3().py_2().rounded_md()
                    .cursor_pointer().text_sm()
                    .bg(if sel { rgb(0xeaf2fc) } else { rgb(0xffffff) })
                    .child(div().w(px(170.)).flex_none()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(rgb(0x1d4ed8)).child(s(t, "name")))
                    .child(div().w(px(130.)).flex_none()
                        .child(kind_name(&s(t, "kind")).to_string()))
                    .child(div().w(px(160.)).flex_none().child(s(t, "title")))
                    .child(div().w(px(150.)).flex_none().child(s(t, "form_no")))
                    .child(div().w(px(190.)).flex_none().child(s(t, "page_size")))
                    .child(div().child(format!("字号 {} / 行高 {}",
                        fmt_qty(fnum(t, "font_size")),
                        fmt_qty(fnum(t, "row_height")))))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(t) = templates_or_default(&this.data.raw)
                            .into_iter().find(|x| s(x, "id") == id) {
                            this.tpl_load(t);
                        }
                        window.focus(&this.focus, cx);
                        cx.notify();
                    })));
        }
        root = root.child(upper);
        // 编辑工具栏
        let inp = |this: &Self, idx: usize, label: &str, w: f32,
                   cx: &mut Context<Self>| {
            div().flex().flex_col().gap_1()
                .child(div().text_sm().text_color(rgb(0x5b6b7f))
                    .child(label.to_string()))
                .child(this.se_input(Field::Tpl(idx),
                    this.tpl_texts.get(idx).cloned().unwrap_or_default().as_str(),
                    "", w, cx))
        };
        let mut bar = div().flex().flex_col().gap_2().rounded_lg()
            .bg(rgb(0xffffff)).border_1().border_color(rgb(0xe2e8f2)).p_3()
            .child(div().flex().items_center().gap_2().flex_wrap()
                .child(div().font_weight(gpui::FontWeight::BOLD).child("① 表单"))
                .child(inp(self, 0, "标题", 150., cx))
                .child(inp(self, 1, "表单编号", 140., cx))
                .child(inp(self, 2, "公司抬头", 360., cx))
                .child(self.bom_btn("tpl-discard".into(), "放弃修改".into(),
                                    0xe8eef7, 0x17233a)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let id = this.tpl_sel.clone();
                        if let Some(t) = templates_or_default(&this.data.raw)
                            .into_iter().find(|x| s(x, "id") == id) {
                            this.tpl_load(t);
                        }
                        cx.notify();
                    })))
                .child(self.bom_btn("tpl-save".into(), "保存模板".into(),
                                    btn_bg, 0xffffff)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.tpl_save_action();
                        cx.notify();
                    }))));
        bar = bar.child(div().flex().items_end().gap_2().flex_wrap()
            .child(div().font_weight(gpui::FontWeight::BOLD).child("② 页面"))
            .child(div().flex().flex_col().gap_1()
                .child(div().text_sm().text_color(rgb(0x5b6b7f)).child("页面大小（点选切换）"))
                .child(self.bom_btn("tpl-page-size".into(),
                    format!("{} ▾", s(&work, "page_size")), 0xe8eef7, 0x17233a)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(w) = &mut this.tpl_work {
                            let cur = s(w, "page_size");
                            let pos = PAGE_SIZES.iter()
                                .position(|(n, _, _)| *n == cur).unwrap_or(0);
                            let next = PAGE_SIZES[(pos + 1) % PAGE_SIZES.len()].0;
                            if let Some(o) = w.as_object_mut() {
                                o.insert("page_size".into(),
                                         Value::String(next.into()));
                            }
                        }
                        cx.notify();
                    }))))
            .child(inp(self, 3, "正文字号px", 80., cx))
            .child(inp(self, 4, "行高px", 80., cx))
            .child(inp(self, 5, "字高倍数", 80., cx))
            .child(inp(self, 10, "标题字号", 80., cx))
            .child(inp(self, 11, "信息栏字号", 90., cx))
            .child(inp(self, 12, "表头字号", 80., cx))
            .child(inp(self, 13, "页脚字号", 80., cx))
            .child(inp(self, 14, "格内上下距", 90., cx))
            .child(inp(self, 15, "格内左右距", 90., cx)));
        bar = bar.child(div().flex().items_end().gap_2().flex_wrap()
            .child(div().font_weight(gpui::FontWeight::BOLD).child("③ 页边距(mm)"))
            .child(inp(self, 6, "上", 70., cx))
            .child(inp(self, 7, "下", 70., cx))
            .child(inp(self, 8, "左", 70., cx))
            .child(inp(self, 9, "右", 70., cx))
            .child(div().text_sm().text_color(rgb(0x5b6b7f))
                .child("列宽总和不超 100% 内容区；通知单除抬头22外全10号、BOM 标题18/右上8/正文10 按母版固定，字号设置作用于工单/库存单据纸面")));
        let mut show_row = div().flex().items_center().gap_2().flex_wrap()
            .child(div().font_weight(gpui::FontWeight::BOLD).child("④ 显示区块"));
        for (key, label) in [("show_spare", "备品"), ("show_payment", "付款"),
                             ("show_shipping", "发货"), ("show_freight", "运费"),
                             ("show_sign", "审核/制表")] {
            let on = work.get(key).and_then(|x| x.as_bool()).unwrap_or(true);
            show_row = show_row.child(self.bom_btn(
                format!("tpl-show-{key}"),
                format!("{} {label}", if on { "☑" } else { "□" }),
                if on { 0xdbeafe } else { 0xe8eef7 }, 0x17233a)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(w) = &mut this.tpl_work {
                        let cur = w.get(key).and_then(|x| x.as_bool())
                            .unwrap_or(true);
                        if let Some(o) = w.as_object_mut() {
                            o.insert(key.into(), Value::Bool(!cur));
                        }
                    }
                    cx.notify();
                })));
        }
        bar = bar.child(show_row);
        // 栏目文字 + 列宽（参数锁定，不显示参数名）
        let cols = work.get("cols").and_then(|c| c.as_array()).cloned()
            .unwrap_or_default();
        let mut col_row = div().flex().items_end().gap_2().flex_wrap()
            .child(div().font_weight(gpui::FontWeight::BOLD)
                .child("⑤ 栏目文字 / 列宽%"));
        for i in 0..cols.len() {
            col_row = col_row
                .child(inp(self, 100 + i, "栏目", 130., cx))
                .child(inp(self, 200 + i, "宽%", 64., cx));
        }
        bar = bar.child(col_row);
        let infos = work.get("infos").and_then(|c| c.as_array()).cloned()
            .unwrap_or_default();
        if !infos.is_empty() {
            let mut info_row = div().flex().items_end().gap_2().flex_wrap()
                .child(div().font_weight(gpui::FontWeight::BOLD)
                    .child("⑥ 信息栏文字"));
            for i in 0..infos.len() {
                info_row = info_row.child(inp(self, 300 + i, "信息栏", 130., cx));
            }
            bar = bar.child(info_row);
        }
        root = root.child(bar);
        // 下栏纸面
        root.child(div().id("tpl-paper-wrap").flex_1().overflow_y_scroll()
            .bg(rgb(0xe8edf2)).rounded_lg().p_4()
            .child(div().id("tpl-paper-x").overflow_x_scroll()
                .child(self.tpl_preview(&work))))
            .into_any_element()
    }
}

impl Erp {
    /// 模型与设置：模型映射、备份恢复、导入导出、清空/演示（Go vModel）。
    pub(crate) fn render_settings(&mut self, cx: &mut Context<Self>)
        -> gpui::AnyElement {
        let seed_ok = seed_db_path().exists();
        let panel = |title: &str| {
            div().flex().flex_col().gap_2().rounded_lg().bg(rgb(0xffffff))
                .border_1().border_color(rgb(0xe2e8f2)).p_4()
                .child(div().font_weight(gpui::FontWeight::BOLD)
                    .child(title.to_string()))
        };
        let mut root = div().id("settings-scroll").size_full()
            .overflow_y_scroll().flex().flex_col().gap_3()
            .child(div().text_xl().font_weight(gpui::FontWeight::BOLD)
                .child("模型与设置"))
            .child(div().text_color(rgb(0x5b6b7f)).child(format!(
                "数据库：{}（与 Go 版共用，保存前自动备份到 backup/，检测到 Go 版改动先刷新不覆盖）",
                self.data.db_path)))
            .child(div().text_color(rgb(0x5b6b7f)).child(
                "GPUI 版 v0.7.0：全模块可写，表单模板编辑、通知单/BOM Excel 导出与 PDF 打印（export/ 目录，PDF 调用系统阅读器打开打印）、CSV 导入导出、备份恢复、仪表台预警、预置补齐。"));
        if !self.notice.is_empty() {
            root = root.child(div().text_sm().text_color(rgb(0x166534))
                .child(self.notice.clone()));
        }
        root = root.child(panel("ERPNext 模型映射（只保留制造 + 库存核心）")
            .children([
                ("Item 物料", "编码唯一、库存单位、批次开关、保质期、最低库存预警"),
                ("Warehouse 仓库", "树形层级，汇总仓库不存货"),
                ("Batch 批次", "批号唯一、生产/到期日，出库 FEFO、过期拦截"),
                ("BOM 物料清单", "多版本、默认版、损耗率、多级展开、循环引用校验"),
                ("Work Order 工单", "需求/已领/已耗三量跟踪，状态流转"),
                ("Stock Entry 库存单据", "入库/出库/调拨/领料/完工/退料，提交后只能冲销"),
                ("Stock Ledger 台账", "只追加：数量、结存、凭证全记录"),
                ("Bin 结存", "由台账汇总：结存、预留、预计可用"),
            ].iter().map(|(a, b)| {
                div().flex().gap_3().text_sm()
                    .child(div().w(px(220.)).flex_none()
                        .font_weight(gpui::FontWeight::BOLD).child(a.to_string()))
                    .child(div().text_color(rgb(0x5b6b7f)).child(b.to_string()))
            }))
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(
                "未包含（按需求裁剪）：销售/采购订单、财务总账、HR、CRM、生产计划排程、工序工时。所有模块不显示金额。")));
        // 文件路径 + 浏览
        root = root.child(panel("导入 / 恢复文件")
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(
                "填写完整路径或点「浏览」选择文件。物料 CSV 列：物料编码,物料名称,物料组,单位,规格,最低库存,保质期天,启用批次(是/否)，编码已存在自动跳过。期初库存 CSV 列：物料编码,仓库,批号,生产日期,到期日,数量（批号/日期可空），整批校验、任一行错整批不导入并报行号，成功生成入库单据可整单冲销。"))
            .child(div().flex().items_end().gap_2().flex_wrap()
                .child(div().flex().flex_col().gap_1()
                    .child(div().text_sm().text_color(rgb(0x5b6b7f))
                        .child("文件路径"))
                    .child(self.se_input(Field::Path, &self.path_input.clone(),
                                         "如 D:\\导入\\期初库存.csv", 520., cx)))
                .child(self.bom_btn("browse-csv".into(), "浏览 CSV".into(),
                                    0xe8eef7, 0x17233a)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.browse_file("csv", "CSV");
                        cx.notify();
                    })))
                .child(self.bom_btn("browse-json".into(), "浏览备份 JSON".into(),
                                    0xe8eef7, 0x17233a)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.browse_file("json", "备份 JSON");
                        cx.notify();
                    }))))
            .child(div().flex().gap_2().flex_wrap()
                .child(self.bom_btn("import-items".into(), "导入物料 CSV".into(),
                                    0xe8eef7, 0x17233a)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.do_import_items();
                        cx.notify();
                    })))
                .child(self.bom_btn("import-opening".into(),
                                    "导入期初库存 CSV".into(), 0x2563eb, 0xffffff)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.do_import_opening();
                        cx.notify();
                    })))));
        root = root.child(panel("导出（保存到 exe 同目录 export/，无金额列）")
            .child(div().flex().gap_2().flex_wrap()
                .child(self.bom_btn("exp-items".into(), "物料模板/导出 CSV".into(),
                                    0xe8eef7, 0x17233a)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.export_csv_file("items.csv");
                        cx.notify();
                    })))
                .child(self.bom_btn("exp-bin".into(), "结存导出 CSV".into(),
                                    0xe8eef7, 0x17233a)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.export_csv_file("bin.csv");
                        cx.notify();
                    })))
                .child(self.bom_btn("exp-ledger".into(), "台账导出 CSV".into(),
                                    0xe8eef7, 0x17233a)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.export_csv_file("ledger.csv");
                        cx.notify();
                    })))
                .child(self.bom_btn("exp-wo".into(), "工单导出 CSV".into(),
                                    0xe8eef7, 0x17233a)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.export_csv_file("work-orders.csv");
                        cx.notify();
                    })))));
        // 备份恢复
        let mut backup = panel("数据与备份")
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(
                "数据文件 qd_erp.db 与 exe 同目录，拷贝整个文件夹即可迁移/备份；每天自动在 backup/ 留一份。下载备份为 JSON 且不含登录密码哈希，恢复后需重设密码。恢复会覆盖当前全部数据，恢复前建议先下载一份当前备份。忘记全部密码：exe 同目录放空文件「重置登录密码.flag」，下次启动清空全部登录密码并删除该文件。"))
            .child(div().flex().gap_2().flex_wrap()
                .child(self.bom_btn("backup-download".into(), "下载完整备份".into(),
                                    0x2563eb, 0xffffff)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.do_backup();
                        cx.notify();
                    }))));
        if self.settings_confirm == "restore" {
            backup = backup.child(div().flex().items_center().gap_2()
                .child(div().text_sm().text_color(rgb(0xb91c1c))
                    .child("用上方路径的备份文件覆盖当前全部数据？"))
                .child(self.bom_btn("restore-yes".into(), "确认恢复".into(),
                                    0xdc2626, 0xffffff)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.do_restore();
                        cx.notify();
                    })))
                .child(self.bom_btn("restore-no".into(), "取消".into(),
                                    0xe8eef7, 0x17233a)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings_confirm.clear();
                        cx.notify();
                    }))));
        } else {
            backup = backup.child(div().child(
                self.bom_btn("restore".into(), "恢复备份（用上方路径）".into(),
                             0xe8eef7, 0x17233a)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.perm_ok("model", "模型与设置") {
                            this.settings_confirm = "restore".into();
                        }
                        cx.notify();
                    }))));
        }
        root = root.child(backup);
        // 清空 / 演示
        let mut demo = panel("演示数据")
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(format!(
                "种子库 {}：{}。预置物料/签名人员每次启动自动补齐（停用不删），设备全删空自动恢复；种子数据只在交付 zip 的 qd_erp_seed.db 里，不进公开仓库。正式使用前请清空后录入真实物料与期初库存。",
                seed_db_path().display(),
                if seed_ok { "已找到" } else { "未找到，补齐/演示恢复不可用" })));
        if self.settings_confirm == "clear" || self.settings_confirm == "demo" {
            let is_clear = self.settings_confirm == "clear";
            demo = demo.child(div().flex().items_center().gap_2()
                .child(div().text_sm().text_color(rgb(0xb91c1c)).child(if is_clear {
                    "清空全部数据？此操作不可撤销（backup/ 有每日备份）。"
                } else {
                    "恢复演示数据（种子库）？当前数据将被覆盖。"
                }))
                .child(self.bom_btn("reset-yes".into(), "确认".into(),
                                    0xdc2626, 0xffffff)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if is_clear { this.do_clear(); } else { this.do_demo(); }
                        cx.notify();
                    })))
                .child(self.bom_btn("reset-no".into(), "取消".into(),
                                    0xe8eef7, 0x17233a)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings_confirm.clear();
                        cx.notify();
                    }))));
        } else {
            demo = demo.child(div().flex().gap_2()
                .child(self.bom_btn("reset-clear".into(),
                                    "清空全部数据（保留仓库）".into(),
                                    0xfee2e2, 0xb91c1c)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.perm_ok("model", "模型与设置") {
                            this.settings_confirm = "clear".into();
                        }
                        cx.notify();
                    })))
                .child(self.bom_btn("reset-demo".into(), "恢复演示数据".into(),
                                    0xe8eef7, 0x17233a)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.perm_ok("model", "模型与设置") {
                            this.settings_confirm = "demo".into();
                        }
                        cx.notify();
                    }))));
        }
        root.child(demo).into_any_element()
    }
}
