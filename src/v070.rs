// v0.8.0 最后一批：表单模板编辑 / Excel 导出 / PDF 打印 / CSV 导入导出 /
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
    // (left, right, top, bottom) mm。逐字段缺省：种子/Go 模板边距键常缺失
    // （Go omitempty），只改一个边距时其余三个不能变 0——键缺失按 Go 默认
    // 左5/右5/上5/下10；键存在时显式 0 是合法边距（v0.10.0 允许 0），
    // 负数钳到 0，上限 40 与编辑器一致。
    let one = |k: &str, d: f64| match tpl.get(k).and_then(|x| x.as_f64()) {
        Some(v) if v.is_finite() => v.clamp(0.0, 40.0),
        _ => d,
    };
    (one("margin_left", 5.0), one("margin_right", 5.0),
     one("margin_top", 5.0), one("margin_bottom", 10.0))
}
/// 模板数值参数：缺失/≤0 用默认值，并钳到合理范围（预览/导出共用，
/// 保证工具栏改了立刻生效且不把纸面撑爆）。
pub(crate) fn tpl_param(tpl: &Value, k: &str, d: f64, lo: f64, hi: f64) -> f64 {
    let v = fnum(tpl, k);
    if !v.is_finite() || v <= 0.0 { d } else { v.clamp(lo, hi) }
}
/// 允许显式 0 的模板参数（格内距 pad_x/pad_y）：键缺失才用默认值，
/// 键存在且为 0 时就是 0（v0.10.0），预览/Excel/PDF 三处同口径。
pub(crate) fn tpl_param0(tpl: &Value, k: &str, d: f64, lo: f64, hi: f64) -> f64 {
    match tpl.get(k).and_then(|x| x.as_f64()) {
        Some(v) if v.is_finite() => v.clamp(lo, hi),
        _ => d,
    }
}
pub(crate) fn tpl_pad_x(tpl: &Value) -> f64 { tpl_param0(tpl, "pad_x", 6.0, 0.0, 24.0) }
pub(crate) fn tpl_pad_y(tpl: &Value) -> f64 { tpl_param0(tpl, "pad_y", 4.0, 0.0, 20.0) }
/// 模板行高（px）作最小行高：长文本三处自动增高不截断（v0.10.0）。
pub(crate) fn tpl_row_min_px(tpl: &Value, d: f64) -> f64 {
    tpl_param(tpl, "row_height", d, 18.0, 90.0)
}
/// 估算文本在给定可用宽（与字号同单位）下的换行行数：CJK/全角按 1em、
/// ASCII 按 0.55em、空格 0.3em，与 PDF wrap_text 无字体口径一致；
/// 预览/Excel 用它算增高，宁可多留一行也不截断。
pub(crate) fn est_wrap_lines(text: &str, avail_w: f64, font: f64) -> usize {
    if font <= 0.0 { return 1; }
    let avail = avail_w.max(font);
    let mut total = 0usize;
    for part in text.split('\n') {
        if part.is_empty() { total += 1; continue; }
        let mut lines = 1usize;
        let mut cur = 0.0f64;
        for c in part.chars() {
            let w = if c == ' ' { 0.3 } else if (c as u32) < 0x80 { 0.55 } else { 1.0 } * font;
            if cur > 0.0 && cur + w > avail {
                lines += 1;
                cur = w;
            } else {
                cur += w;
            }
        }
        total += lines;
    }
    total.max(1)
}
/// 一行多格的所需高（pt/px 同单位）：max(最小行高, 各格换行行数×字号×字高
/// + 上下格内距)。cells=(文字, 格宽)，pad_x 为单侧格内距。
pub(crate) fn est_row_h(cells: &[(String, f64)], font: f64, lh: f64,
                        pad_x: f64, pad_y: f64, min_h: f64) -> f64 {
    let lines = cells.iter().map(|(t, w)| {
        est_wrap_lines(t, (w - pad_x * 2.0).max(font), font)
    }).max().unwrap_or(1);
    (lines as f64 * font * lh + pad_y * 2.0).max(min_h)
}
/// Excel 行高（pt）：模板行高 px×0.75 作最小高，长文本按列宽（Excel 单位，
/// 1 单位≈7px≈5.25pt）估算换行自动增高；格内距/字高倍数同样计入，
/// 使模板参数在 Excel 里真实生效（与预览/PDF 同口径）。
pub(crate) fn xlsx_row_ht(cells: &[(String, f64)], font_pt: f64, lh: f64,
                          pad_x_px: f64, pad_y_px: f64, min_pt: f64) -> f64 {
    let cells_pt: Vec<(String, f64)> = cells.iter()
        .map(|(t, w)| (t.clone(), w * 5.25)).collect();
    est_row_h(&cells_pt, font_pt, lh, pad_x_px * 0.75, pad_y_px * 0.75, min_pt)
        .min(409.0) // Excel 行高上限 409pt
}
/// 部门确认跨列宽度（以 Excel 原表为准，Go xlsx.go 合并区）：标签 A:B、
/// 技术 C、生产 D、采购 E:F、品质 G:H、财务 I。col_ws 为 9 列宽（任意单位），
/// 返回 6 段宽；列数不足时按等分兜底。预览/PDF/Excel 三处同口径。
pub(crate) fn dept_confirm_widths(col_ws: &[f64]) -> Vec<f64> {
    if col_ws.len() >= 9 {
        vec![
            col_ws[0] + col_ws[1], col_ws[2], col_ws[3],
            col_ws[4] + col_ws[5], col_ws[6] + col_ws[7], col_ws[8],
        ]
    } else {
        let total: f64 = col_ws.iter().sum();
        vec![total / 6.0; 6]
    }
}
/// 模板死参数（母版锁定）判定：通知单除抬头 22 外全 10、BOM 标题 18/
/// 右上 8/正文 10，字号设置对这两张不起作用，编辑器置灰注明；
/// 工单/库存单据字号照模板设置。返回锁定说明（None=可编辑）。
pub(crate) fn tpl_font_lock_note(kind: &str) -> Option<&'static str> {
    match kind {
        "notice" => Some("通知单字号按母版锁定：抬头 22 号、其余全 10 号，字号设置不生效"),
        "bom" => Some("BOM 字号按母版锁定：标题 18 号、右上 8 号、正文 10 号，字号设置不生效"),
        _ => None,
    }
}
/// 锁定字号的母版值（编辑器置灰显示）：(标签, 母版值)。
pub(crate) fn tpl_locked_font_values(kind: &str) -> Vec<(&'static str, &'static str)> {
    match kind {
        "notice" => vec![("正文字号", "10号"), ("标题字号", "22号"),
                         ("信息栏字号", "10号"), ("表头字号", "10号"),
                         ("页脚字号", "10号")],
        "bom" => vec![("正文字号", "10号"), ("标题字号", "18号"),
                      ("信息栏字号", "10号"), ("表头字号", "10号"),
                      ("页脚字号", "9号")],
        _ => Vec::new(),
    }
}
/// 每张模板真正有效的显示开关（死开关不显示）：通知单五项全有效；
/// BOM 只有编制/审核/批准，工单/库存单据只有确认/制表。
pub(crate) fn tpl_show_switches(kind: &str) -> Vec<(&'static str, &'static str)> {
    match kind {
        "notice" => vec![("show_spare", "备品"), ("show_payment", "付款"),
                         ("show_shipping", "发货"), ("show_freight", "运费"),
                         ("show_sign", "审核/制表")],
        "bom" => vec![("show_sign", "编制/审核/批准")],
        "workorder" => vec![("show_sign", "生产确认/制表")],
        _ => vec![("show_sign", "仓库确认/制表")],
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
    // 边距四键一律落库（缺失补默认），避免只改一个边距时其余在
    // Go/GPUI 两边被读成 0；字高/格内距同样补齐钳制后落库。
    let (ml, mr, mt, mb) = tpl_margins(work);
    o.insert("margin_left".into(), serde_json::json!(ml));
    o.insert("margin_right".into(), serde_json::json!(mr));
    o.insert("margin_top".into(), serde_json::json!(mt));
    o.insert("margin_bottom".into(), serde_json::json!(mb));
    o.insert("line_height".into(),
             serde_json::json!(tpl_param(work, "line_height", 1.5, 1.0, 3.0)));
    o.insert("pad_y".into(), serde_json::json!(tpl_pad_y(work)));
    o.insert("pad_x".into(), serde_json::json!(tpl_pad_x(work)));
    // Go 版 font_size/row_height/title/info/header/footer_size 为 int，
    // 写浮点（如 65.0）会导致 Go 版整库读失败，一律整数落库
    for (k, lo, hi, dflt) in [("font_size", 10.0, 20.0, 13.0),
                              ("title_size", 12.0, 48.0, 29.0),
                              ("info_size", 8.0, 24.0, 13.0),
                              ("header_size", 8.0, 24.0, 13.0),
                              ("footer_size", 8.0, 24.0, 13.0)] {
        let v = o.get(k).and_then(|x| x.as_f64()).unwrap_or(dflt);
        let v = if v.is_finite() { v.clamp(lo, hi) } else { dflt };
        o.insert(k.into(), serde_json::json!(v.round() as i64));
    }
    let rh = o.get("row_height").and_then(|x| x.as_f64()).unwrap_or(30.0);
    o.insert("row_height".into(), serde_json::json!(
        if rh.is_finite() { rh.clamp(18.0, 90.0).round() as i64 } else { 30 }));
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
            co.insert("width".into(), serde_json::json!(
                if w.is_finite() && w > 0.0 { w.max(2.0) }
                else { fnum(oc, "width") }));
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
    // 页眉/页脚边距不得超过上下边距（超过时 Excel/WPS 会把页边距顶回去，
    // 表现为改边距无效），取边距一半封顶 0.1 英寸。
    let header = inch(mt * 0.5).min(0.1);
    let footer = inch(mb * 0.5).min(0.1);
    (format!("<pageMargins left=\"{}\" right=\"{}\" top=\"{}\" bottom=\"{}\" header=\"{}\" footer=\"{}\"/><pageSetup {} orientation=\"{}\"{} />",
             inch(ml), inch(mr), inch(mt), inch(mb), header, footer,
             paper, orient, fit)
        .replace("\" />", "\"/>"),
     (w - ml - mr).max(10.0))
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
    xlsx_package_images(sheet, styles, workbook, &[])
}
/// logo 运行时从 exe/db 同目录 logo.png 读取（与种子库/字体同一口径）；
/// logo 文件绝不进公开仓库，交付 zip 内附。缺失/非 PNG 返回 None 走文字抬头。
pub(crate) fn logo_png_path() -> PathBuf {
    db_path().with_file_name("logo.png")
}
fn read_logo_png() -> Option<Vec<u8>> {
    let bytes = std::fs::read(logo_png_path()).ok()?;
    if bytes.len() > 24 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n"
        && &bytes[12..16] == b"IHDR" {
        Some(bytes)
    } else {
        None
    }
}
/// Excel 嵌入图（logo/签名）：oneCellAnchor 锚定单元格 + EMU 尺寸
/// （914400 EMU/英寸，12700 EMU/pt）。data 为 PNG/JPEG 原始字节。
pub(crate) struct XlsxImage {
    pub(crate) data: Vec<u8>,
    pub(crate) ext: &'static str, // "png" / "jpeg"
    pub(crate) col: usize,
    pub(crate) row: usize, // 0 起
    pub(crate) col_off: u64,
    pub(crate) row_off: u64,
    pub(crate) cx: u64,
    pub(crate) cy: u64,
    pub(crate) name: String,
}
fn xlsx_package_logo(sheet: &str, styles: &str, workbook: &str,
                     logo: Option<&[u8]>) -> Vec<u8> {
    // drawing 部件同 Go 版（锚 A1:B3 区）；ext 按 PNG 比例缩进合并区
    // （Go 版原样 582x120px 会压住标题与表头，宽<=2.46in、高<=0.5in）
    let images: Vec<XlsxImage> = match logo {
        Some(png) => {
            let (pw, ph) = if png.len() > 24 {
                (be32(png, 16).unwrap_or(582).max(1) as f64,
                 be32(png, 20).unwrap_or(120).max(1) as f64)
            } else { (582.0, 120.0) };
            let scale = (2_250_000.0 / pw).min(457_200.0 / ph);
            vec![XlsxImage {
                data: png.to_vec(), ext: "png", col: 0, row: 0,
                col_off: 39370, row_off: 39370,
                cx: (pw * scale) as u64, cy: (ph * scale) as u64,
                name: "logo".into(),
            }]
        }
        None => Vec::new(),
    };
    xlsx_package_images(sheet, styles, workbook, &images)
}
/// 带嵌入图的 xlsx 打包：sheet 须含 <drawing r:id="rId1"/>（有图时），
/// 每张图一个 media 部件 + drawing 锚点，结构同 Go 版 logo 嵌入。
fn xlsx_package_images(sheet: &str, styles: &str, workbook: &str,
                       images: &[XlsxImage]) -> Vec<u8> {
    let wb_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/></Relationships>";
    let root_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>";
    let mut content_types = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>");
    if images.iter().any(|i| i.ext == "png") {
        content_types.push_str("<Default Extension=\"png\" ContentType=\"image/png\"/>");
    }
    if images.iter().any(|i| i.ext == "jpeg") {
        content_types.push_str("<Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/>");
    }
    content_types.push_str(
        "<Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>");
    if !images.is_empty() {
        content_types.push_str(
            "<Override PartName=\"/xl/drawings/drawing1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.drawing+xml\"/>");
    }
    content_types.push_str("</Types>");
    let sheet_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing\" Target=\"../drawings/drawing1.xml\"/></Relationships>";
    let mut drawing = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">");
    let mut draw_rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
    for (i, img) in images.iter().enumerate() {
        drawing.push_str(&format!(
            "<xdr:oneCellAnchor><xdr:from><xdr:col>{}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>{}</xdr:rowOff></xdr:from><xdr:ext cx=\"{}\" cy=\"{}\"/><xdr:pic><xdr:nvPicPr><xdr:cNvPr id=\"{}\" name=\"{}\"/><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill><a:blip xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:embed=\"rId{}\"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic><xdr:clientData/></xdr:oneCellAnchor>",
            img.col, img.col_off, img.row, img.row_off, img.cx, img.cy,
            i + 2, xml_esc(&img.name), i + 1, img.cx, img.cy));
        draw_rels.push_str(&format!(
            "<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/image{}.{}\" />",
            i + 1, i + 1, img.ext).replace("\" />", "\"/>"));
    }
    drawing.push_str("</xdr:wsDr>");
    draw_rels.push_str("</Relationships>");
    let media_names: Vec<String> = images.iter().enumerate()
        .map(|(i, img)| format!("xl/media/image{}.{}", i + 1, img.ext)).collect();
    let mut files: Vec<(&str, &[u8])> = vec![
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", root_rels.as_bytes()),
        ("xl/workbook.xml", workbook.as_bytes()),
        ("xl/_rels/workbook.xml.rels", wb_rels.as_bytes()),
        ("xl/styles.xml", styles.as_bytes()),
        ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
    ];
    if !images.is_empty() {
        files.push(("xl/worksheets/_rels/sheet1.xml.rels", sheet_rels.as_bytes()));
        files.push(("xl/drawings/drawing1.xml", drawing.as_bytes()));
        files.push(("xl/drawings/_rels/drawing1.xml.rels", draw_rels.as_bytes()));
        for (img, name) in images.iter().zip(&media_names) {
            files.push((name.as_str(), &img.data));
        }
    }
    zip_store(&files)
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
/// 模板栏目文字/列宽/标题/表单编号/页面大小/边距/行高同步。logo 运行时读
/// exe/db 同目录 logo.png 嵌入 drawing/media 锚 A1:B3（同 Go 版）；无
/// logo.png 时 A1:B3 合并区回退文字抬头「荃鼎医疗」（同 PDF 纸面）。
/// 通用列表导出 Excel：表头粗体底色、列宽、冻结首行、筛选、无金额列。
pub(crate) fn build_list_xlsx(title: &str, heads: &[String], widths: &[f64],
                              rows: &[Vec<String>]) -> Vec<u8> {
    let mut sheet = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetPr><pageSetUpPr fitToPage=\"1\"/></sheetPr><sheetViews><sheetView workbookViewId=\"0\"><pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/></sheetView></sheetViews><sheetFormatPr defaultRowHeight=\"15\"/><cols>");
    for (i, w) in widths.iter().enumerate() {
        sheet.push_str(&format!("<col min=\"{}\" max=\"{}\" width=\"{}\" customWidth=\"1\"/>", i + 1, i + 1, w));
    }
    sheet.push_str("</cols><sheetData>");
    sheet.push_str("<row r=\"1\" ht=\"20\" customHeight=\"1\">");
    for (i, h) in heads.iter().enumerate() {
        sheet.push_str(&xlsx_cell(&format!("{}1", col_letter(i)), 1, h));
    }
    sheet.push_str("</row>");
    for (r, row) in rows.iter().enumerate() {
        // 长文本自动增高不截断（行高作最小高口径同纸面）
        let cells: Vec<(String, f64)> = row.iter().enumerate()
            .map(|(i, v)| (v.clone(), widths.get(i).copied().unwrap_or(12.0))).collect();
        let ht = xlsx_row_ht(&cells, 10.0, 1.5, 6.0, 4.0, 15.0);
        sheet.push_str(&format!("<row r=\"{}\" ht=\"{ht:.1}\" customHeight=\"1\">", r + 2));
        for (i, v) in row.iter().enumerate() {
            let head = heads.get(i).map(|h| h.as_str()).unwrap_or("");
            let ref_ = format!("{}{}", col_letter(i), r + 2);
            let is_date_head = ["日期", "到期", "时间", "交期"].iter().any(|k| head.contains(k));
            let is_num_head = ["数量", "结存", "预留", "预计可用", "版本", "行数", "最低库存", "保质期", "周期", "计划", "已完工"]
                .iter().any(|k| head.contains(k)) || head == "数量";
            if is_date_head && v.len() >= 10 && valid_date(&v[..10]) {
                let mut serial = date_serial(&v[..10]);
                let style = if v.len() >= 19 && v.as_bytes().get(13) == Some(&b':') {
                    let (h, m, sec) = (v[11..13].parse::<f64>().unwrap_or(0.0),
                                       v[14..16].parse::<f64>().unwrap_or(0.0),
                                       v[17..19].parse::<f64>().unwrap_or(0.0));
                    serial += (h * 3600.0 + m * 60.0 + sec) / 86400.0;
                    4
                } else { 3 };
                sheet.push_str(&format!("<c r=\"{ref_}\" s=\"{style}\"><v>{serial}</v></c>"));
            } else if is_num_head {
                match parse_qty(v) {
                    Some(n) if n.is_finite() => sheet.push_str(
                        &format!("<c r=\"{ref_}\" s=\"2\"><v>{n}</v></c>")),
                    _ => sheet.push_str(&xlsx_cell(&ref_, 0, v)),
                }
            } else {
                sheet.push_str(&xlsx_cell(&ref_, 0, v));
            }
        }
        sheet.push_str("</row>");
    }
    sheet.push_str("</sheetData>");
    if !heads.is_empty() {
        sheet.push_str(&format!("<autoFilter ref=\"A1:{}{}\"/>",
            col_letter(heads.len() - 1), rows.len() + 1));
    }
    sheet.push_str("<pageMargins left=\"0.3\" right=\"0.3\" top=\"0.4\" bottom=\"0.4\" header=\"0.1\" footer=\"0.1\"/><pageSetup paperSize=\"9\" orientation=\"landscape\" fitToWidth=\"1\" fitToHeight=\"0\"/></worksheet>");
    let styles = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><fonts count=\"2\"><font><sz val=\"10\"/><name val=\"微软雅黑\"/><family val=\"2\"/><charset val=\"134\"/></font><font><b/><sz val=\"10\"/><name val=\"微软雅黑\"/><family val=\"2\"/><charset val=\"134\"/></font></fonts><fills count=\"3\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill><fill><patternFill patternType=\"solid\"><fgColor rgb=\"FFF2F4F7\"/></patternFill></fill></fills><borders count=\"2\"><border/><border><left style=\"thin\"/><right style=\"thin\"/><top style=\"thin\"/><bottom style=\"thin\"/></border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><numFmts count=\"2\"><numFmt numFmtId=\"164\" formatCode=\"yyyy-mm-dd\"/><numFmt numFmtId=\"165\" formatCode=\"yyyy-mm-dd hh:mm:ss\"/></numFmts><cellXfs count=\"5\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment vertical=\"center\" wrapText=\"1\"/></xf><xf numFmtId=\"0\" fontId=\"1\" fillId=\"2\" borderId=\"1\" applyFont=\"1\" applyFill=\"1\" applyBorder=\"1\"><alignment horizontal=\"center\" vertical=\"center\"/></xf><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment horizontal=\"right\" vertical=\"center\"/></xf><xf numFmtId=\"164\" fontId=\"0\" fillId=\"0\" borderId=\"1\" applyNumberFormat=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment vertical=\"center\"/></xf><xf numFmtId=\"165\" fontId=\"0\" fillId=\"0\" borderId=\"1\" applyNumberFormat=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment vertical=\"center\"/></xf></cellXfs></styleSheet>";
    let workbook = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets><sheet name=\"{}\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>",
        xml_esc(title));
    xlsx_package(&sheet, styles, &workbook)
}
pub(crate) fn build_bom_xlsx(raw: &HashMap<String, Vec<Value>>, bom: &Value) -> Vec<u8> {
    let logo = read_logo_png();
    build_bom_xlsx_with_logo(raw, bom, logo.as_deref())
}
fn build_bom_xlsx_with_logo(raw: &HashMap<String, Vec<Value>>, bom: &Value,
                            logo: Option<&[u8]>) -> Vec<u8> {
    build_bom_xlsx_tpl(raw, bom, logo, &template_of(raw, "bom"))
}
pub(crate) fn build_bom_xlsx_tpl(raw: &HashMap<String, Vec<Value>>, bom: &Value,
                      logo: Option<&[u8]>, tpl_in: &Value) -> Vec<u8> {
    let tpl = tpl_in.clone();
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
    // 模板行高作最小高（px->pt），长文本按列宽估算换行自动增高
    let row_min = tpl_row_min_px(&tpl, 26.0) * 0.75;
    let lh = tpl_param(&tpl, "line_height", 1.5, 1.0, 3.0);
    let (pad_x, pad_y) = (tpl_pad_x(&tpl), tpl_pad_y(&tpl));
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
    let company = s(&tpl, "company");
    sh.push_str(&format!("<row r=\"1\" ht=\"13\" customHeight=\"1\">{}{}{}{}{}</row>",
        // 有 logo 时 A1:B3 为图片区留空（同 Go 版）；无 logo 回退文字抬头
        xlsx_cell("A1", 0, if logo.is_some() { "" } else { company.as_str() }),
        xlsx_cell("B1", 0, ""),
        xlsx_cell("C1", 1, &s(&tpl, "title")),
        xlsx_cell("E1", 2, "文件编号 ："), xlsx_cell("F1", 3, &s(bom, "item_code"))));
    sh.push_str(&format!("<row r=\"2\" ht=\"13\" customHeight=\"1\">{}{}</row>",
        xlsx_cell("E2", 2, "版本："), xlsx_cell("F2", 3, &ver)));
    sh.push_str(&format!("<row r=\"3\" ht=\"13\" customHeight=\"1\">{}<c r=\"F3\" s=\"10\"><v>{}</v></c></row>",
        xlsx_cell("E3", 2, "制定日期：："), serial));
    sh.push_str("<row r=\"4\" ht=\"6\" customHeight=\"1\"></row>");
    let info_cells = [
        (format!("客户名称：{}", s(bom, "customer")), widths[0] + widths[1]),
        (format!("产品编码：{}", s(bom, "item_code")), widths[2]),
        (format!("产品名称：{prod_name}"), widths[3] + widths[4] + widths[5]),
    ];
    let info_ht = xlsx_row_ht(&info_cells, 10.0, lh, pad_x, pad_y, 22.0);
    sh.push_str(&format!("<row r=\"5\" ht=\"{info_ht:.1}\" customHeight=\"1\">{}{}{}</row>",
        xlsx_cell("A5", 4, &info_cells[0].0),
        xlsx_cell("C5", 4, &info_cells[1].0),
        xlsx_cell("D5", 4, &info_cells[2].0)));
    let heads = tpl_heads(&tpl, &["序号", "物料编码", "物料名称", "单位", "单件用量", "备注"]);
    let head_cells: Vec<(String, f64)> = heads.iter().enumerate()
        .map(|(i, h)| (h.clone(), widths.get(i).copied().unwrap_or(12.0))).collect();
    let head_ht = xlsx_row_ht(&head_cells, 10.0, lh, pad_x, pad_y, 23.0);
    sh.push_str(&format!("<row r=\"6\" ht=\"{head_ht:.1}\" customHeight=\"1\">"));
    for (i, hd) in heads.iter().enumerate() {
        sh.push_str(&xlsx_cell(&format!("{}6", col_letter(i)), 5, hd));
    }
    sh.push_str("</row>");
    // 栏目参数锁定，字段顺序固定；自定义文字（旧数据）照 Go fieldVal 显示
    let cols = tpl.get("cols").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    for (i, r) in rows.iter().enumerate() {
        let rn = 7 + i;
        let vals = [r.no.clone(), r.code.clone(), r.name.clone(), r.uom.clone(),
                    r.qty_text.clone(), r.remark.clone()];
        let cells: Vec<(String, f64)> = vals.iter().enumerate().map(|(ci, v)| {
            let custom = cols.get(ci).filter(|c| s(c, "field") == "custom")
                .map(|c| s(c, "custom"));
            (custom.unwrap_or_else(|| v.clone()),
             widths.get(ci).copied().unwrap_or(12.0))
        }).collect();
        let ht = xlsx_row_ht(&cells, 10.0, lh, pad_x, pad_y, row_min);
        sh.push_str(&format!("<row r=\"{rn}\" ht=\"{ht:.1}\" customHeight=\"1\">"));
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
    let show_sign = tpl.get("show_sign").and_then(|x| x.as_bool()).unwrap_or(true);
    if show_sign {
        sh.push_str(&format!("<row r=\"{sign_row}\" ht=\"44\" customHeight=\"1\">{}{}{}</row>",
            xlsx_cell(&format!("A{sign_row}"), 8, "编制："),
            xlsx_cell(&format!("C{sign_row}"), 9, "审核："),
            xlsx_cell(&format!("D{sign_row}"), 9, "批准：")));
    }
    sh.push_str("</sheetData>");
    if show_sign {
        sh.push_str(&format!("<mergeCells count=\"5\"><mergeCell ref=\"A1:B3\"/><mergeCell ref=\"C1:D3\"/><mergeCell ref=\"A5:B5\"/><mergeCell ref=\"D5:F5\"/><mergeCell ref=\"A{sign_row}:B{sign_row}\"/></mergeCells>"));
    } else {
        sh.push_str("<mergeCells count=\"4\"><mergeCell ref=\"A1:B3\"/><mergeCell ref=\"C1:D3\"/><mergeCell ref=\"A5:B5\"/><mergeCell ref=\"D5:F5\"/></mergeCells>");
    }
    sh.push_str(&page_xml);
    // 页脚 9 号与 PDF/预览一致（母版锁定口径）
    sh.push_str(&format!("<headerFooter><oddFooter>&amp;9&amp;C第 &amp;P 页 / 共 &amp;N 页&amp;R表单编号：{}</oddFooter></headerFooter>",
                         xml_esc(&s(&tpl, "form_no"))));
    if logo.is_some() {
        sh.push_str("<drawing r:id=\"rId1\"/>");
    }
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
    xlsx_package_logo(&sh, styles, workbook, logo)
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
/// 只缩宽纵向分页（针式纸一单一张 fit 宽高）、部门确认跨列同原表、审核/制表
/// 签名图片嵌入（无图回退姓名，与预览一致）、长文本行高自动增高。
pub(crate) fn build_notice_xlsx(raw: &HashMap<String, Vec<Value>>, n: &Value) -> Vec<u8> {
    build_notice_xlsx_tpl(raw, n, &template_of(raw, "notice"))
}
pub(crate) fn build_notice_xlsx_tpl(raw: &HashMap<String, Vec<Value>>, n: &Value,
                         tpl_in: &Value) -> Vec<u8> {
    let tpl = tpl_in.clone();
    // 只缩宽、纵向自动分页；针式纸保留一单一张（宽高都缩到一页）
    let fit = if s(&tpl, "page_size").starts_with("针式") { 1 } else { 2 };
    let (page_xml, content_w) = page_setup_xml(&tpl, fit);
    let scale = {
        let sc = content_w / 200.0;
        if sc <= 0.0 { 1.0 } else { sc }
    };
    let widths = scaled_widths(&tpl,
        &[4.6, 14.9, 14.0, 25.4, 8.3, 8.7, 7.6, 9.8, 15.1],
        &[4.26, 13.71, 12.9, 23.42, 7.65, 8.06, 7.03, 9.03, 13.94], scale);
    let row_min = tpl_row_min_px(&tpl, 65.0) * 0.75;
    let lh = tpl_param(&tpl, "line_height", 1.5, 1.0, 3.0);
    let (pad_x, pad_y) = (tpl_pad_x(&tpl), tpl_pad_y(&tpl));
    let total_w: f64 = widths.iter().sum();
    let mut images: Vec<XlsxImage> = Vec::new();
    let mut sh = String::new();
    sh.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n");
    sh.push_str("<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">");
    sh.push_str("<sheetPr><pageSetUpPr fitToPage=\"1\"/></sheetPr>");
    sh.push_str("<sheetViews><sheetView workbookViewId=\"0\"/></sheetViews><sheetFormatPr defaultRowHeight=\"15\"/>");
    sh.push_str("<cols>");
    for (i, w) in widths.iter().enumerate() {
        sh.push_str(&format!("<col min=\"{}\" max=\"{}\" width=\"{}\" customWidth=\"1\"/>",
                             i + 1, i + 1, w));
    }
    sh.push_str("</cols><sheetData>");
    let title_ht = xlsx_row_ht(&[(s(&tpl, "title"), total_w)], 22.0, lh, pad_x, pad_y, 34.0);
    sh.push_str(&format!("<row r=\"1\" ht=\"{title_ht:.1}\" customHeight=\"1\">{}</row>",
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
    let info_ht = xlsx_row_ht(&[(info_text.clone(), total_w)], 10.0, lh, pad_x, pad_y, 20.0);
    sh.push_str(&format!("<row r=\"2\" ht=\"{info_ht:.1}\" customHeight=\"1\">{}</row>",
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
    let head_cells: Vec<(String, f64)> = heads.iter().enumerate()
        .map(|(i, h)| (h.clone(), widths.get(i).copied().unwrap_or(12.0))).collect();
    let head_ht = xlsx_row_ht(&head_cells, 10.0, lh, pad_x, pad_y, 32.0);
    sh.push_str(&format!("<row r=\"3\" ht=\"{head_ht:.1}\" customHeight=\"1\">"));
    for (i, hd) in heads.iter().enumerate() {
        sh.push_str(&xlsx_cell(&format!("{}3", col_letter(i)), 3, hd));
    }
    sh.push_str("</row>");
    let cols = tpl.get("cols").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    let mut rn = 4usize;
    for (i, ln) in notice_lines_of(n).iter().enumerate() {
        let texts: Vec<String> = (0..9).map(|ci| {
            let field = cols.get(ci).map(|c| s(c, "field"))
                .unwrap_or_else(|| ["no", "item_code", "item_name", "spec_desc",
                    "gel_spec", "substrate", "qty_uom", "due_date", "remark"][ci].into());
            field_val(raw, ln, &field, i, cols.get(ci))
        }).collect();
        let cells: Vec<(String, f64)> = texts.iter().enumerate()
            .map(|(ci, v)| (v.clone(), widths.get(ci).copied().unwrap_or(12.0))).collect();
        let ht = xlsx_row_ht(&cells, 10.0, lh, pad_x, pad_y, row_min);
        sh.push_str(&format!("<row r=\"{rn}\" ht=\"{ht:.1}\" customHeight=\"1\">"));
        for (ci, text) in texts.iter().enumerate() {
            let style = if [3, 8].contains(&ci) { 5 } else { 4 };
            sh.push_str(&xlsx_cell(&format!("{}{rn}", col_letter(ci)), style, text));
        }
        sh.push_str("</row>");
        rn += 1;
    }
    let show = |k: &str| tpl.get(k).and_then(|x| x.as_bool()).unwrap_or(true);
    let mut merges: Vec<String> = vec!["A1:I1".into(), "A2:I2".into()];
    if show("show_spare") {
        let spare = s(n, "spare_note");
        let spare = if spare.is_empty() { "/".to_string() } else { spare };
        let spare_cells = [
            ("备品说明：".to_string(), widths[0] + widths[1] + widths[2]),
            (spare.clone(), widths[3..].iter().sum()),
        ];
        let spare_ht = xlsx_row_ht(&spare_cells, 10.0, lh, pad_x, pad_y, 20.0);
        sh.push_str(&format!("<row r=\"{rn}\" ht=\"{spare_ht:.1}\" customHeight=\"1\">"));
        for ci in 0..9 {
            let v = match ci { 0 => "备品说明：", 3 => spare.as_str(), _ => "" };
            sh.push_str(&xlsx_cell(&format!("{}{rn}", col_letter(ci)), 5, v));
        }
        sh.push_str("</row>");
        merges.push(format!("A{rn}:C{rn}"));
        merges.push(format!("D{rn}:I{rn}"));
        rn += 1;
    }
    // 文件确认部门固定格式（跨列同 Excel 原表：A:B/C/D/E:F/G:H/I）
    let dept_ws = dept_confirm_widths(&widths);
    let dept_cells: Vec<(String, f64)> = ["文件确认部门：", "技术部：", "生产部：",
        "采购部：", "品质部：", "财务部："].iter().enumerate()
        .map(|(i, v)| (v.to_string(), dept_ws[i])).collect();
    let dept_ht = xlsx_row_ht(&dept_cells, 10.0, lh, pad_x, pad_y, 25.5);
    sh.push_str(&format!("<row r=\"{rn}\" ht=\"{dept_ht:.1}\" customHeight=\"1\">"));
    for (ci, v) in ["文件确认部门：", "", "技术部：", "生产部：", "采购部：", "",
                    "品质部：", "", "财务部："].iter().enumerate() {
        sh.push_str(&xlsx_cell(&format!("{}{rn}", col_letter(ci)), 5, v));
    }
    sh.push_str("</row>");
    merges.push(format!("A{rn}:B{}", rn + 1));
    merges.push(format!("E{rn}:F{rn}"));
    merges.push(format!("G{rn}:H{rn}"));
    rn += 1;
    let date_cells: Vec<(String, f64)> = ["", "日期：", "日期：", "日期：", "日期：", "日期"]
        .iter().enumerate().map(|(i, v)| (v.to_string(), dept_ws[i])).collect();
    let date_ht = xlsx_row_ht(&date_cells, 10.0, lh, pad_x, pad_y, 25.5);
    sh.push_str(&format!("<row r=\"{rn}\" ht=\"{date_ht:.1}\" customHeight=\"1\">"));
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
        let ht = xlsx_row_ht(&[(text.clone(), total_w)], 10.0, lh, pad_x, pad_y, 18.0);
        sh.push_str(&format!("<row r=\"{rn}\" ht=\"{ht:.1}\" customHeight=\"1\">{}</row>",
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
        // 签名图片嵌入（与预览同尺寸高 25.5pt）；无图回退姓名文字
        let auditor_sig = signature_image(raw, &s(n, "auditor"));
        let maker_sig = signature_image(raw, &s(n, "maker"));
        let has_sig = auditor_sig.is_some() || maker_sig.is_some();
        let sign_ht = if has_sig { 30.0 } else { 22.0 };
        sh.push_str(&format!("<row r=\"{rn}\" ht=\"{sign_ht}\" customHeight=\"1\">{}{}</row>",
            xlsx_cell(&format!("A{rn}"), 6, &if auditor_sig.is_some() {
                "审核：".to_string()
            } else {
                format!("审核：{}", s(n, "auditor"))
            }),
            xlsx_cell(&format!("F{rn}"), 6, &if maker_sig.is_some() {
                "制表：".to_string()
            } else {
                format!("制表：{}", s(n, "maker"))
            })));
        // 锚点：审核图在 B 列、制表图在 G 列（标签文字之后），行 rn（1 起）
        for (sig, col, label) in [(auditor_sig, 1usize, "审核签名"),
                                  (maker_sig, 6usize, "制表签名")] {
            if let Some(sig) = sig {
                let (sw, sh_pt) = sig_display_pt(sig.w, sig.h);
                images.push(XlsxImage {
                    data: sig.data, ext: sig.ext, col, row: rn - 1,
                    col_off: 0, row_off: 28575, // 2.25pt
                    cx: (sw * 12700.0) as u64, cy: (sh_pt * 12700.0) as u64,
                    name: label.into(),
                });
            }
        }
        merges.push(format!("A{rn}:E{rn}"));
        merges.push(format!("F{rn}:I{rn}"));
        rn += 1;
    }
    let foot_cells = [
        (s(&tpl, "company"), widths[0..5].iter().sum()),
        (format!("表单编号：{}", s(&tpl, "form_no")), widths[5..].iter().sum()),
    ];
    let foot_ht = xlsx_row_ht(&foot_cells, 10.0, lh, pad_x, pad_y, 20.0);
    sh.push_str(&format!("<row r=\"{rn}\" ht=\"{foot_ht:.1}\" customHeight=\"1\">{}{}</row>",
        xlsx_cell(&format!("A{rn}"), 6, &foot_cells[0].0),
        xlsx_cell(&format!("F{rn}"), 6, &foot_cells[1].0)));
    merges.push(format!("A{rn}:E{rn}"));
    merges.push(format!("F{rn}:I{rn}"));
    sh.push_str("</sheetData>");
    sh.push_str(&format!("<mergeCells count=\"{}\">", merges.len()));
    for m in &merges {
        sh.push_str(&format!("<mergeCell ref=\"{m}\"/>"));
    }
    sh.push_str("</mergeCells>");
    sh.push_str(&page_xml);
    if !images.is_empty() {
        sh.push_str("<drawing r:id=\"rId1\"/>");
    }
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
    xlsx_package_images(&sh, styles, workbook, &images)
}


/// 工单/库存单据样张数据（模板预览与样张导出共用）：第一张真实单据，
/// 无数据用示例空单，版式照模板。
pub(crate) fn generic_sample(raw: &HashMap<String, Vec<Value>>, kind: &str)
    -> (Value, Vec<Value>) {
    if kind == "workorder" {
        let w = rows_of(raw, "work_orders").first().cloned()
            .unwrap_or_else(|| serde_json::json!({
                "id": "WO-示例", "production_item": "", "qty": 200,
                "produced_qty": 0, "items": []}));
        let items = wo_items_of(&w);
        (w, items)
    } else {
        let e = rows_of(raw, "stock_entries").first().cloned()
            .unwrap_or_else(|| serde_json::json!({
                "id": "STE-示例", "purpose": "Material Receipt",
                "posting_date": today_str(), "details": []}));
        let details = e.get("details").and_then(|d| d.as_array())
            .cloned().unwrap_or_default();
        (e, details)
    }
}
/// 实际单据的明细行（工单 items / 库存单据 details）。
pub(crate) fn generic_rows_of(kind: &str, obj: &Value) -> Vec<Value> {
    if kind == "workorder" {
        wo_items_of(obj)
    } else {
        obj.get("details").and_then(|d| d.as_array()).cloned().unwrap_or_default()
    }
}
/// 工单/库存单据导出 Excel（样张）：模板页用第一张单据核对版式。
pub(crate) fn build_generic_xlsx(raw: &HashMap<String, Vec<Value>>,
                                 tpl: &Value) -> Vec<u8> {
    let kind = s(tpl, "kind");
    let (obj, rows_data) = generic_sample(raw, &kind);
    build_generic_xlsx_obj(raw, tpl, &obj, &rows_data)
}
/// 工单/库存单据导出 Excel（选中实际单据）：页面/边距/列宽/字号照模板，
/// 行高作最小高、长文本自动增高，只缩宽纵向分页。
pub(crate) fn build_generic_xlsx_obj(raw: &HashMap<String, Vec<Value>>,
                                     tpl: &Value, obj: &Value,
                                     rows_data: &[Value]) -> Vec<u8> {
    let kind = s(tpl, "kind");
    let obj = obj.clone();
    let rows_data: Vec<Value> = rows_data.to_vec();
    let cols = tpl.get("cols").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    let infos = tpl.get("infos").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    let (page_xml, content_w) = page_setup_xml(tpl, 2);
    // 列宽% -> Excel 列宽单位（内容区 mm 按约 2.1mm/单位换算后按%分配）
    let sum: f64 = cols.iter().map(|c| fnum(c, "width")).sum();
    let total_units = content_w / 2.1;
    let widths: Vec<f64> = cols.iter().map(|c| {
        if sum > 0.0 { total_units * fnum(c, "width") / 100.0 } else { 12.0 }
    }).collect();
    let pt = |k: &str, d: f64| tpl_param(tpl, k, d, 8.0, 48.0) * 0.75;
    let (fs, title_fs, info_fs, head_fs, foot_fs) = (
        pt("font_size", 13.0), pt("title_size", 29.0), pt("info_size", 13.0),
        pt("header_size", 13.0), pt("footer_size", 13.0));
    let row_min = tpl_row_min_px(tpl, 30.0) * 0.75;
    let lh = tpl_param(tpl, "line_height", 1.5, 1.0, 3.0);
    let (pad_x, pad_y) = (tpl_pad_x(tpl), tpl_pad_y(tpl));
    let total_w: f64 = widths.iter().sum();
    let ncols = cols.len().max(1);
    let last = col_letter(ncols - 1);
    let mut sh = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetPr><pageSetUpPr fitToPage=\"1\"/></sheetPr><sheetViews><sheetView workbookViewId=\"0\"/></sheetViews><sheetFormatPr defaultRowHeight=\"15\"/><cols>");
    for (i, w) in widths.iter().enumerate() {
        sh.push_str(&format!("<col min=\"{}\" max=\"{}\" width=\"{:.2}\" customWidth=\"1\"/>",
                             i + 1, i + 1, w.max(2.0)));
    }
    sh.push_str("</cols><sheetData>");
    let title_ht = xlsx_row_ht(&[(s(tpl, "title"), total_w)], title_fs, lh, pad_x, pad_y,
                               title_fs * 1.6);
    sh.push_str(&format!("<row r=\"1\" ht=\"{title_ht:.1}\" customHeight=\"1\">{}</row>",
                         xlsx_cell("A1", 1, &s(tpl, "title"))));
    let info_text = infos.iter().map(|inf| format!("{}：{}", s(inf, "label"),
        info_val(raw, &obj, &s(inf, "field"), Some(inf))))
        .collect::<Vec<_>>().join("   ");
    let info_ht = xlsx_row_ht(&[(info_text.clone(), total_w)], info_fs, lh, pad_x, pad_y, 20.0);
    sh.push_str(&format!("<row r=\"2\" ht=\"{info_ht:.1}\" customHeight=\"1\">{}</row>",
                         xlsx_cell("A2", 2, &info_text)));
    let head_cells: Vec<(String, f64)> = cols.iter().enumerate()
        .map(|(i, c)| (s(c, "header"), widths.get(i).copied().unwrap_or(12.0))).collect();
    let head_ht = xlsx_row_ht(&head_cells, head_fs, lh, pad_x, pad_y, 24.0);
    sh.push_str(&format!("<row r=\"3\" ht=\"{head_ht:.1}\" customHeight=\"1\">"));
    for (i, c) in cols.iter().enumerate() {
        sh.push_str(&xlsx_cell(&format!("{}3", col_letter(i)), 3, &s(c, "header")));
    }
    sh.push_str("</row>");
    let mut rn = 4usize;
    for (i, r) in rows_data.iter().enumerate() {
        let texts: Vec<String> = cols.iter()
            .map(|c| field_val(raw, r, &s(c, "field"), i, Some(c))).collect();
        let cells: Vec<(String, f64)> = texts.iter().enumerate()
            .map(|(ci, v)| (v.clone(), widths.get(ci).copied().unwrap_or(12.0))).collect();
        let ht = xlsx_row_ht(&cells, fs, lh, pad_x, pad_y, row_min);
        sh.push_str(&format!("<row r=\"{rn}\" ht=\"{ht:.1}\" customHeight=\"1\">"));
        for (ci, c) in cols.iter().enumerate() {
            let field = s(c, "field");
            let style = if ["item_name", "name"].contains(&field.as_str()) { 5 } else { 4 };
            sh.push_str(&xlsx_cell(&format!("{}{rn}", col_letter(ci)), style, &texts[ci]));
        }
        sh.push_str("</row>");
        rn += 1;
    }
    if tpl.get("show_sign").and_then(|x| x.as_bool()).unwrap_or(true) {
        let sign = if kind == "workorder" { "生产确认：" } else { "仓库确认：" };
        sh.push_str(&format!("<row r=\"{rn}\" ht=\"24\" customHeight=\"1\">{}{}</row>",
            xlsx_cell(&format!("A{rn}"), 6, sign),
            xlsx_cell(&format!("{}{rn}", col_letter(ncols / 2)), 6, "制表：")));
        rn += 1;
    }
    let foot_cells = [
        (s(tpl, "company"), widths[..ncols / 2].iter().sum()),
        (format!("表单编号：{}", s(tpl, "form_no")), widths[ncols / 2..].iter().sum()),
    ];
    let foot_ht = xlsx_row_ht(&foot_cells, foot_fs, lh, pad_x, pad_y, 20.0);
    sh.push_str(&format!("<row r=\"{rn}\" ht=\"{foot_ht:.1}\" customHeight=\"1\">{}{}</row>",
        xlsx_cell(&format!("A{rn}"), 7, &foot_cells[0].0),
        xlsx_cell(&format!("{}{rn}", col_letter(ncols / 2)), 7, &foot_cells[1].0)));
    sh.push_str("</sheetData>");
    sh.push_str(&format!(
        "<mergeCells count=\"2\"><mergeCell ref=\"A1:{last}1\"/><mergeCell ref=\"A2:{last}2\"/></mergeCells>"));
    sh.push_str(&page_xml);
    sh.push_str("</worksheet>");
    let font = |sz: f64, bold: bool| format!(
        "<font>{}<sz val=\"{}\"/><name val=\"微软雅黑\"/><family val=\"2\"/><charset val=\"134\"/></font>",
        if bold { "<b/>" } else { "" }, fmt_qty(sz));
    let styles = format!(concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n",
        "<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">",
        "<fonts count=\"6\">{}{}{}{}{}{}</fonts>",
        "<fills count=\"3\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill>",
        "<fill><patternFill patternType=\"solid\"><fgColor rgb=\"FFF2F4F7\"/></patternFill></fill></fills>",
        "<borders count=\"2\"><border/><border><left style=\"thin\"/><right style=\"thin\"/><top style=\"thin\"/><bottom style=\"thin\"/></border></borders>",
        "<cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>",
        "<cellXfs count=\"8\">",
        "<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/>",
        "<xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" applyFont=\"1\" applyAlignment=\"1\"><alignment horizontal=\"center\" vertical=\"center\"/></xf>",
        "<xf numFmtId=\"0\" fontId=\"2\" fillId=\"0\" borderId=\"0\" applyFont=\"1\" applyAlignment=\"1\"><alignment vertical=\"center\"/></xf>",
        "<xf numFmtId=\"0\" fontId=\"3\" fillId=\"2\" borderId=\"1\" applyFont=\"1\" applyFill=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment horizontal=\"center\" vertical=\"center\" wrapText=\"1\"/></xf>",
        "<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"1\" applyFont=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment horizontal=\"center\" vertical=\"center\" wrapText=\"1\"/></xf>",
        "<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"1\" applyFont=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment vertical=\"center\" wrapText=\"1\"/></xf>",
        "<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" applyFont=\"1\" applyAlignment=\"1\"><alignment vertical=\"center\"/></xf>",
        "<xf numFmtId=\"0\" fontId=\"4\" fillId=\"0\" borderId=\"0\" applyFont=\"1\" applyAlignment=\"1\"><alignment vertical=\"center\"/></xf>",
        "</cellXfs></styleSheet>"),
        font(fs, false), font(title_fs, true), font(info_fs, false),
        font(head_fs, true), font(foot_fs, false), font(fs, true));
    let workbook = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets><sheet name=\"Sheet1\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>";
    xlsx_package(&sh, &styles, workbook)
}
/// 工单/库存单据导出 PDF（样张）：模板页用第一张单据核对版式。
pub(crate) fn build_generic_pdf(raw: &HashMap<String, Vec<Value>>,
                                tpl: &Value) -> Vec<u8> {
    let kind = s(tpl, "kind");
    let (obj, rows_data) = generic_sample(raw, &kind);
    build_generic_pdf_obj(raw, tpl, &obj, &rows_data)
}
/// 工单/库存单据导出 PDF（选中实际单据）：页面/边距/列宽/字号/行高最小高/
/// 格内距/字高照模板，长文本增高、分页重复表头、页脚在内容区内不裁切。
pub(crate) fn build_generic_pdf_obj(raw: &HashMap<String, Vec<Value>>,
                                    tpl: &Value, obj: &Value,
                                    rows_data: &[Value]) -> Vec<u8> {
    let kind = s(tpl, "kind");
    let obj = obj.clone();
    let rows_data: Vec<Value> = rows_data.to_vec();
    let geom = page_geom(tpl);
    let font = find_pdf_font();
    let f = font.as_ref();
    let pt = |k: &str, d: f64| tpl_param(tpl, k, d, 8.0, 48.0) * 0.75;
    let (fs, title_fs, info_fs, head_fs, foot_fs) = (
        pt("font_size", 13.0), pt("title_size", 29.0), pt("info_size", 13.0),
        pt("header_size", 13.0), pt("footer_size", 13.0));
    let mut pages = vec![geom.new_page()];
    let mut y = geom.top;
    for line in wrap_text(f, &s(tpl, "title"), geom.content_w(), title_fs) {
        y = pdf_ensure(&mut pages, &geom, y, title_fs * 1.6);
        let page = pages.last_mut().unwrap();
        pdf_text_center(page, f, (geom.left + geom.right) / 2.0,
                        y + title_fs, title_fs, true, &line);
        y += title_fs * 1.6;
    }
    let infos = tpl.get("infos").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    let info_text = infos.iter().map(|inf| format!("{}：{}", s(inf, "label"),
        info_val(raw, &obj, &s(inf, "field"), Some(inf))))
        .collect::<Vec<_>>().join("    ");
    for line in wrap_text(f, &info_text, geom.content_w(), info_fs) {
        y = pdf_ensure(&mut pages, &geom, y, info_fs * 1.5);
        let page = pages.last_mut().unwrap();
        pdf_text(page, geom.left, y + info_fs, info_fs, false, &line);
        y += info_fs * 1.5;
    }
    y += 4.0;
    let cols = tpl.get("cols").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    let heads: Vec<String> = cols.iter().map(|c| s(c, "header")).collect();
    let col_ws = tpl_col_widths_pt(tpl, &geom);
    let rows: Vec<Vec<(String, bool)>> = rows_data.iter().enumerate()
        .map(|(i, r)| cols.iter().map(|c| {
            let field = s(c, "field");
            (field_val(raw, r, &field, i, Some(c)),
             !["item_name", "name"].contains(&field.as_str()))
        }).collect()).collect();
    let row_min = tpl_row_min_px(tpl, 30.0) * 0.75;
    y = pdf_table_pad_h(&mut pages, &geom, f, y, &col_ws, Some(&heads), &rows,
                      fs, head_fs, row_min, true,
                      tpl_pad_x(tpl) * 0.75,
                      tpl_pad_y(tpl) * 0.75,
                      tpl_param(tpl, "line_height", 1.5, 1.0, 3.0));
    if tpl.get("show_sign").and_then(|x| x.as_bool()).unwrap_or(true) {
        y = pdf_ensure(&mut pages, &geom, y, 32.0);
        let page = pages.last_mut().unwrap();
        pdf_text(page, geom.left + 40.0, y + 20.0, fs, false,
                 if kind == "workorder" { "生产确认：" } else { "仓库确认：" });
        pdf_text(page, geom.left + geom.content_w() / 2.0, y + 20.0, fs, false, "制表：");
        y += 32.0;
    }
    pdf_footer(&mut pages, &geom, f, y, foot_fs, &s(tpl, "company"),
               &format!("表单编号：{}", s(tpl, "form_no")));
    pdf_serialize(&pages, f, &[])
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
pub(crate) fn valid_date(d: &str) -> bool {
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
        if code.is_empty() {
            if row.iter().any(|c| !c.trim().is_empty()) {
                errs.push(format!("第{line_no}行 物料编码为空"));
            }
            continue;
        }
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
        let qty = parse_qty(&qty_text.replace(',', "")).unwrap_or(0.0);
        if !qty.is_finite() || qty <= 0.0 {
            errs.push(format!("第{line_no}行 数量 {qty_text:?} 不对，必须大于 0（可填分数如 1/25，负数/空名整批拒绝）"));
            continue;
        }
        if wh.is_empty() {
            errs.push(format!("第{line_no}行 仓库为空"));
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
        let get = |idx: usize| csv_get(row, idx);
        let or = |v: String, d: &str| if v.is_empty() { d.to_string() } else { v };
        if code.is_empty() {
            if row.iter().any(|c| !c.trim().is_empty()) {
                return Err(format!("第{}行 物料编码为空，整批未导入", i + 1));
            }
            continue;
        }
        if get(1).is_empty() {
            return Err(format!("第{}行 物料 {code} 名称为空，整批未导入", i + 1));
        }
        if find_in(&r, "items", "code", &code).is_some() {
            skipped += 1;
            continue;
        }
        // 最低库存/保质期：空=0，填了必须是有限非负数，NaN/inf 整批拒绝
        let min_stock: f64 = if get(5 + off).is_empty() { 0.0 } else {
            match parse_qty(&get(5 + off)) {
                Some(n) if n.is_finite() && n >= 0.0 => n,
                _ => return Err(format!(
                    "第{}行 物料 {code} 最低库存 {:?} 不对，必须是不小于 0 的数字，整批未导入",
                    i + 1, get(5 + off))),
            }
        };
        let shelf: i64 = if get(6 + off).is_empty() { 0 } else {
            match get(6 + off).parse::<i64>() {
                Ok(n) if n >= 0 => n,
                _ => return Err(format!(
                    "第{}行 物料 {code} 保质期 {:?} 不对，必须是不小于 0 的整数，整批未导入",
                    i + 1, get(6 + off))),
            }
        };
        let has_batch = get(7 + off) == "是"
            || get(7 + off).eq_ignore_ascii_case("true") || get(7 + off) == "1";
        let mut obj = serde_json::Map::new();
        obj.insert("code".into(), Value::String(code));
        obj.insert("name".into(), Value::String(get(1)));
        let group = or(get(2), "原材料");
        obj.insert("group".into(), Value::String(group.clone()));
        // 扩展列（旧 CSV 无此列时兼容）：8物料类别 9描述 10停用；类别空默认=组
        obj.insert("category".into(), Value::String(or(get(8 + off), &group)));
        set_opt(&mut obj, "description", &get(9 + off));
        obj.insert("uom".into(), Value::String(or(get(3), "个")));
        set_opt(&mut obj, "spec", &get(4));
        obj.insert("has_batch".into(), Value::Bool(has_batch));
        obj.insert("shelf_life_days".into(), serde_json::json!(shelf));
        obj.insert("valuation_method".into(), Value::String("Moving Average".into()));
        obj.insert("standard_rate".into(), serde_json::json!(0));
        obj.insert("min_stock".into(), serde_json::json!(min_stock));
        obj.insert("disabled".into(), Value::Bool(
            get(10 + off) == "是" || get(10 + off).eq_ignore_ascii_case("true") || get(10 + off) == "1"));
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
                                     "最低库存", "保质期天", "启用批次", "物料类别", "描述", "停用"]
                .iter().map(|x| x.to_string()).collect()];
            for it in rows_of(raw, "items") {
                out.push(vec![s(it, "code"), s(it, "name"), s(it, "group"),
                    s(it, "uom"), s(it, "spec"), fmt_qty(fnum(it, "min_stock")),
                    format!("{}", it.get("shelf_life_days")
                        .and_then(|x| x.as_i64()).unwrap_or(0)),
                    if fbool(it, "has_batch") { "是".into() } else { "否".into() },
                    s(it, "category"), s(it, "description"),
                    if fbool(it, "disabled") { "是".into() } else { "否".into() }]);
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
        "version": env!("CARGO_PKG_VERSION"), "company": company,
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
    // 强校验（v0.9.0）：结构/主键唯一非空/必填/数量有限为正，任一不过整份
    // 拒绝，调用方不落库——坏文件绝不清空当前数据
    let bad = |e: String| format!("备份文件校验未通过，未恢复（当前数据未改动）：{e}");
    let v: Value = serde_json::from_str(text)
        .map_err(|e| bad(format!("不是合法 JSON：{e}")))?;
    let obj = v.as_object()
        .ok_or_else(|| bad("不是 JSON 对象".into()))?;
    // 核心集合必须齐全（Go/GPUI 备份都写）；notices/people/customers/
    // templates/equipment 在 Go 备份里 omitempty，空时可缺省
    for k in ["items", "warehouses", "batches", "boms", "work_orders",
              "stock_entries", "ledger", "counters", "company"] {
        if !obj.contains_key(k) {
            return Err(bad(format!("缺少 {k} 集合，不是完整的荃鼎 ERP 备份")));
        }
    }
    let mut raw: HashMap<String, Vec<Value>> = HashMap::new();
    for t in TABLES {
        match obj.get(t) {
            None => { raw.insert(t.to_string(), Vec::new()); }
            Some(Value::Array(arr)) => { raw.insert(t.to_string(), arr.clone()); }
            Some(_) => return Err(bad(format!("集合 {t} 不是数组"))),
        }
    }
    let counters = obj.get("counters").and_then(|x| x.as_object()).cloned()
        .ok_or_else(|| bad("counters 不是对象".into()))?;
    let company = obj.get("company").and_then(|x| x.as_str())
        .ok_or_else(|| bad("company 不是字符串".into()))?.to_string();
    // 备份不带登录密码：文件里就算有也剥掉，恢复后重设（同 Go 口径）
    if let Some(people) = raw.get_mut("people") {
        for person in people.iter_mut() {
            if let Some(o) = person.as_object_mut() {
                o.remove("password_hash");
                o.remove("password");
            }
        }
    }
    validate_state(&raw, &counters).map_err(bad)?;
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
/// 严格读种子库：文件不存在 Ok(None)；存在但损坏/校验不过 Err 明确报错，
/// 调用方绝不拿坏种子覆盖当前数据（v0.9.0）。
pub(crate) fn read_db_raw(path: &std::path::Path)
    -> Result<Option<(HashMap<String, Vec<Value>>,
                      serde_json::Map<String, Value>, String)>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let (raw, counters, company, _) = read_db_file(path, true)
        .map_err(|e| format!("种子库 {} 已损坏：{e}", path.display()))?;
    Ok(Some((raw, counters, company)))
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
/// 低库存（结存<最低）/ 临期批次 90 天内（含已过期，结存>0，同 Go 仪表台）/
/// 设备校准保养 30 天内黄、过期红（报废除外）/ 工单进度统计。
pub(crate) fn dashboard_alerts(raw: &HashMap<String, Vec<Value>>, today: &str) -> Alerts {
    let in90 = add_days(today, 90);
    let in30 = add_days(today, 30);
    let bins = bins_with_reserved(raw);
    let mut total: HashMap<String, f64> = HashMap::new();
    for (code, _, _, actual, reserved, projected, _) in &bins {
        // 低库存扣预留：按预计可用判断；预留行 actual=0 时 projected 为负，同样计入
        let _ = (actual, reserved);
        *total.entry(code.clone()).or_default() += projected;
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
        if !batch.is_empty() && !expiry.is_empty() && expiry.as_str() <= in90.as_str()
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
// 导出目录可选：exe/db 同目录 qd_erp_settings.json 的 export_dir 字段记住
// 用户选择（设置 UI 调 set_export_dir），无字段/空/读失败回默认 export/。
// 相对路径按 exe/db 同目录解析，绝对路径原样用。
pub(crate) fn settings_path() -> PathBuf {
    db_path().with_file_name("qd_erp_settings.json")
}
fn read_settings_from(path: &std::path::Path) -> serde_json::Map<String, Value> {
    std::fs::read_to_string(path).ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}
/// settings 里配置的导出目录（未配置 None）；相对路径已按 exe/db 目录解析。
pub(crate) fn configured_export_dir() -> Option<PathBuf> {
    let base = db_path().parent().map(|d| d.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));
    configured_export_dir_from(&settings_path(), &base)
}
fn configured_export_dir_from(settings: &std::path::Path, base: &std::path::Path)
    -> Option<PathBuf> {
    let raw = read_settings_from(settings).get("export_dir")?
        .as_str()?.trim().to_string();
    if raw.is_empty() {
        return None;
    }
    let p = PathBuf::from(&raw);
    if p.is_absolute() {
        Some(p)
    } else {
        Some(base.join(&p))
    }
}
pub(crate) fn export_dir() -> PathBuf {
    let dir = configured_export_dir().unwrap_or_else(|| {
        db_path().parent().map(|p| p.join("export"))
            .unwrap_or_else(|| PathBuf::from("export"))
    });
    let _ = std::fs::create_dir_all(&dir);
    dir
}
/// 记住导出目录选择：写 qd_erp_settings.json 的 export_dir（保留其它字段），
/// 并建目录。传空路径 = 清除配置恢复默认 export/。返回生效目录。
pub(crate) fn set_export_dir(path: &std::path::Path) -> Result<PathBuf, String> {
    set_export_dir_at(&settings_path(), path)?;
    Ok(export_dir())
}
fn set_export_dir_at(settings_file: &std::path::Path, path: &std::path::Path)
    -> Result<(), String> {
    let mut settings = read_settings_from(settings_file);
    if path.as_os_str().is_empty() {
        settings.remove("export_dir");
    } else {
        std::fs::create_dir_all(path)
            .map_err(|e| format!("创建导出目录 {} 失败：{e}", path.display()))?;
        settings.insert("export_dir".into(),
                        Value::String(path.display().to_string()));
    }
    let text = serde_json::to_string_pretty(&Value::Object(settings))
        .map_err(|e| format!("序列化设置失败：{e}"))?;
    std::fs::write(settings_file, text)
        .map_err(|e| format!("写入 {} 失败：{e}", settings_file.display()))
}
pub(crate) fn export_file_path(name: &str) -> PathBuf {
    let safe: String = name.chars().map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
    export_dir().join(safe)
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
// Windows 系统微软雅黑 msyh.ttc/ttf、宋体 simsun.ttc，只嵌入用字子集
// （subset_font 重映射 glyph，CIDFontType2+ToUnicode 文本可提取，导出
// 通常 <500KB；子集失败回退整字体）；都找不到时用 PDF 标准 CID 字体
// STSong-Light（阅读器替代宋体）。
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
    /// 嵌入图（BOM logo/签名，idx 对应 pdf_serialize 的 images 下标，
    /// 资源名 /Im{idx+1}），x/y 为左上角（页面坐标 y 向下），w/h 为 pt。
    Image { x: f64, y: f64, w: f64, h: f64, idx: usize },
}
/// 解码后的 RGB 图 + 可选 alpha（SMask），供 PDF Image XObject。
pub(crate) struct PdfImage {
    pub(crate) w: u32,
    pub(crate) h: u32,
    pub(crate) rgb: Vec<u8>,
    alpha: Option<Vec<u8>>,
    /// JPEG 签名直嵌（DCTDecode）：(原始字节, 色彩空间名)，rgb 为空。
    jpeg: Option<(Vec<u8>, &'static str)>,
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
    margin_b_pt: f64,
}
fn page_geom(tpl: &Value) -> PageGeom {
    let (w_mm, h_mm) = page_dims(&s(tpl, "page_size"));
    let (ml, mr, mt, mb) = tpl_margins(tpl);
    let pt = 72.0 / 25.4;
    PageGeom {
        w: w_mm * pt, h: h_mm * pt, left: ml * pt, right: (w_mm - mr) * pt,
        top: mt * pt, bottom: (h_mm - mb) * pt, margin_b_pt: mb * pt,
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
/// pad_x/pad_y 为 pt（模板 px×0.75），lh 为字高倍数：格内距与字高
/// 设置在 PDF 里真实生效（文字内缩、行高随之变化）。
/// 行高模板值作最小高，长文本自动增高；单行高过整页时按行拆段跨页，
/// 每段重复表头，文字不截断、不溢出页边（v0.10.0）。
#[allow(clippy::too_many_arguments)]
fn pdf_table_pad(pages: &mut Vec<PdfPage>, geom: &PageGeom, font: Option<&PdfFont>,
             y: f64, col_ws: &[f64], header: Option<&[String]>,
             rows: &[Vec<(String, bool)>], size: f64, row_min_h: f64,
             header_fill: bool, pad_x: f64, pad_y: f64, lh_mult: f64) -> f64 {
    pdf_table_pad_h(pages, geom, font, y, col_ws, header, rows, size, size,
                    row_min_h, header_fill, pad_x, pad_y, lh_mult)
}
#[allow(clippy::too_many_arguments)]
fn pdf_table_pad_h(pages: &mut Vec<PdfPage>, geom: &PageGeom, font: Option<&PdfFont>,
             mut y: f64, col_ws: &[f64], header: Option<&[String]>,
             rows: &[Vec<(String, bool)>], size: f64, header_size: f64,
             row_min_h: f64, header_fill: bool, pad_x: f64, pad_y: f64,
             lh_mult: f64) -> f64 {
    let wrap_cells = |cells: &[(String, bool)], fs: f64| -> Vec<(Vec<String>, bool)> {
        cells.iter().enumerate().map(|(i, (text, center))| {
            (wrap_text(font, text,
                       (col_ws.get(i).copied().unwrap_or(50.0) - pad_x * 2.0).max(8.0),
                       fs),
             *center)
        }).collect()
    };
    let lines_h = |n: usize, fs: f64, min_h: f64| -> f64 {
        (n as f64 * fs * lh_mult + pad_y * 2.0).max(min_h)
    };
    let draw_lines = |page: &mut PdfPage, y: f64,
                      cells: &[(Vec<String>, bool)], h: f64, fs: f64,
                      bold: bool, fill: bool| {
        let mut x = geom.left;
        for (i, (lines, center)) in cells.iter().enumerate() {
            let w = col_ws.get(i).copied().unwrap_or(50.0);
            page.ops.push(PdfOp::Rect {
                x, y, w, h,
                fill: if fill { Some((0.949, 0.957, 0.969)) } else { None },
            });
            let lh = fs * lh_mult;
            let start_y = y + (h - lines.len() as f64 * lh) / 2.0 + fs;
            for (li, line) in lines.iter().enumerate() {
                let ly = start_y + li as f64 * lh;
                if *center {
                    pdf_text_center(page, font, x + w / 2.0, ly, fs, bold, line);
                } else {
                    pdf_text(page, x + pad_x, ly, fs, bold, line);
                }
            }
            x += w;
        }
    };
    let header_wrapped: Option<Vec<(Vec<String>, bool)>> = header.map(|hs| {
        wrap_cells(&hs.iter().map(|h| (h.clone(), true)).collect::<Vec<_>>(),
                   header_size)
    });
    let header_h = header_wrapped.as_ref().map(|c| {
        lines_h(c.iter().map(|(l, _)| l.len()).max().unwrap_or(1),
                header_size, 24.0)
    }).unwrap_or(0.0);
    let draw_header = |pages: &mut Vec<PdfPage>, y: f64| {
        if let Some(hc) = &header_wrapped {
            let page = pages.last_mut().unwrap();
            draw_lines(page, y, hc, header_h, header_size, true, header_fill);
        }
    };
    if header_wrapped.is_some() {
        if y + header_h > geom.bottom && y > geom.top {
            pages.push(geom.new_page());
            y = geom.top;
        }
        draw_header(pages, y);
        y += header_h;
    }
    // 整页可用高（扣表头）决定单段最多行数
    let page_avail = (geom.bottom - geom.top - header_h).max(40.0);
    let max_lines = (((page_avail - pad_y * 2.0) / (size * lh_mult)).floor() as usize)
        .max(1);
    for row in rows {
        let wrapped = wrap_cells(row, size);
        let total_lines = wrapped.iter().map(|(l, _)| l.len()).max().unwrap_or(1);
        let mut offset = 0usize;
        loop {
            let chunk_lines = (total_lines - offset).min(max_lines);
            let h = if offset == 0 && total_lines <= max_lines {
                lines_h(total_lines, size, row_min_h)
            } else {
                lines_h(chunk_lines, size, 0.0)
            };
            if y + h > geom.bottom && y > geom.top + header_h {
                pages.push(geom.new_page());
                y = geom.top;
                draw_header(pages, y);
                y += header_h;
            }
            let chunk: Vec<(Vec<String>, bool)> = wrapped.iter().map(|(lines, c)| {
                let seg: Vec<String> = lines.iter().skip(offset)
                    .take(chunk_lines).cloned().collect();
                (if seg.is_empty() { vec![String::new()] } else { seg }, *c)
            }).collect();
            let page = pages.last_mut().unwrap();
            draw_lines(page, y, &chunk, h, size, false, false);
            y += h;
            offset += chunk_lines;
            if offset >= total_lines {
                break;
            }
        }
    }
    y
}
/// PDF 分页守卫：need 高放不下就换页，返回新 y（页脚/签名不落边距被裁）。
fn pdf_ensure(pages: &mut Vec<PdfPage>, geom: &PageGeom, y: f64, need: f64) -> f64 {
    if y + need > geom.bottom && y > geom.top {
        pages.push(geom.new_page());
        geom.top
    } else {
        y
    }
}
/// PDF 页脚（公司左、表单编号右）：贴内容区底边内侧绘制，
/// 下边距为 0 时也不落到纸边被裁；内容占满时先换页。
fn pdf_footer(pages: &mut Vec<PdfPage>, geom: &PageGeom, font: Option<&PdfFont>,
              y: f64, size: f64, left: &str, right: &str) {
    let y = pdf_ensure(pages, geom, y, size + 10.0);
    let foot_y = (geom.bottom - 4.0).max(y + size + 4.0)
        .min(geom.h - 6.0);
    // 长公司名换行左对齐、表单编号右对齐同基线（右文优先不重叠时）
    let page = pages.last_mut().unwrap();
    let right_w = text_width(font, right, size);
    let left_lines = wrap_text(font, left,
                               (geom.content_w() - right_w - 12.0).max(40.0), size);
    for (i, line) in left_lines.iter().enumerate() {
        pdf_text(page, geom.left, foot_y - (left_lines.len() - 1 - i) as f64 * size * 1.3,
                 size, false, line);
    }
    pdf_text_right(page, font, geom.right, foot_y, size, false, right);
}
// ---------- zlib/deflate（自写，零依赖）：压缩字体/图片流，解 PNG IDAT ----------
fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in data.chunks(5552) {
        for &x in chunk {
            a += x as u32;
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}
struct BitWriter {
    out: Vec<u8>,
    acc: u32,
    nbits: u32,
}
impl BitWriter {
    fn new() -> Self { BitWriter { out: Vec::new(), acc: 0, nbits: 0 } }
    fn bits(&mut self, val: u32, n: u32) {
        self.acc |= val << self.nbits;
        self.nbits += n;
        while self.nbits >= 8 {
            self.out.push((self.acc & 0xFF) as u8);
            self.acc >>= 8;
            self.nbits -= 8;
        }
    }
    /// Huffman 码按高位先行写入（与普通字段低位先行相反），故先位反转。
    fn huff(&mut self, code: u32, n: u32) {
        self.bits(code.reverse_bits() >> (32 - n), n);
    }
    fn finish(mut self) -> Vec<u8> {
        if self.nbits > 0 {
            self.out.push((self.acc & 0xFF) as u8);
        }
        self.out
    }
}
const LEN_BASE: [usize; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19,
    23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LEN_EXTRA: [u32; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2,
    3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DIST_BASE: [usize; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65,
    97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145,
    8193, 12289, 16385, 24577];
const DIST_EXTRA: [u32; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6,
    6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
fn fixed_lit_code(sym: usize) -> (u32, u32) {
    // RFC1951 固定码长：0-143:8, 144-255:9, 256-279:7, 280-287:8
    match sym {
        0..=143 => (0x30 + sym as u32, 8),
        144..=255 => (0x190 + (sym - 144) as u32, 9),
        256..=279 => ((sym - 256) as u32, 7),
        _ => (0xC0 + (sym - 280) as u32, 8),
    }
}
/// zlib 压缩：单固定 Huffman 块 + LZ77 哈希链贪心匹配（够字体/图片流用）。
fn zlib_compress(data: &[u8]) -> Vec<u8> {
    let mut bw = BitWriter::new();
    bw.bits(0b011, 3); // BFINAL=1, BTYPE=01（低位先行）
    let n = data.len();
    const HASH_BITS: u32 = 15;
    let hash = |i: usize| -> usize {
        let v = (data[i] as u32) << 16 | (data[i + 1] as u32) << 8
            | data[i + 2] as u32;
        ((v.wrapping_mul(0x9E3779B1)) >> (32 - HASH_BITS)) as usize
    };
    let mut head = vec![usize::MAX; 1 << HASH_BITS];
    let mut prev = vec![usize::MAX; n];
    let insert = |head: &mut Vec<usize>, prev: &mut Vec<usize>, i: usize| {
        if i + 2 < n {
            let h = hash(i);
            prev[i] = head[h];
            head[h] = i;
        }
    };
    let mut i = 0usize;
    while i < n {
        let (mut best_len, mut best_dist) = (0usize, 0usize);
        if i + 2 < n {
            let mut cand = head[hash(i)];
            let mut chain = 0;
            while cand != usize::MAX && i - cand <= 32768 && chain < 64 {
                let max_len = (n - i).min(258);
                let mut len = 0;
                while len < max_len && data[cand + len] == data[i + len] {
                    len += 1;
                }
                if len >= 3 && len > best_len {
                    best_len = len;
                    best_dist = i - cand;
                    if len >= 258 {
                        break;
                    }
                }
                cand = prev[cand];
                chain += 1;
            }
        }
        if best_len >= 3 {
            let li = LEN_BASE.iter().rposition(|b| *b <= best_len).unwrap();
            let (code, bits) = fixed_lit_code(257 + li);
            bw.huff(code, bits);
            if LEN_EXTRA[li] > 0 {
                bw.bits((best_len - LEN_BASE[li]) as u32, LEN_EXTRA[li]);
            }
            let di = DIST_BASE.iter().rposition(|b| *b <= best_dist).unwrap();
            bw.huff(di as u32, 5);
            if DIST_EXTRA[di] > 0 {
                bw.bits((best_dist - DIST_BASE[di]) as u32, DIST_EXTRA[di]);
            }
            for j in i..i + best_len {
                insert(&mut head, &mut prev, j);
            }
            i += best_len;
        } else {
            let (code, bits) = fixed_lit_code(data[i] as usize);
            bw.huff(code, bits);
            insert(&mut head, &mut prev, i);
            i += 1;
        }
    }
    let (code, bits) = fixed_lit_code(256);
    bw.huff(code, bits);
    let mut out = vec![0x78u8, 0x9C];
    out.extend_from_slice(&bw.finish());
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}
struct BitReader<'a> {
    data: &'a [u8],
    pos: usize, // 位位置
}
impl BitReader<'_> {
    fn bits(&mut self, n: u32) -> Option<u32> {
        let mut v = 0u32;
        for k in 0..n {
            let byte = *self.data.get(self.pos / 8)?;
            let bit = (byte >> (self.pos % 8)) & 1;
            v |= (bit as u32) << k;
            self.pos += 1;
        }
        Some(v)
    }
    fn align_byte(&mut self) {
        self.pos = (self.pos + 7) / 8 * 8;
    }
}
struct Huffman {
    map: HashMap<(u32, u32), u16>, // (码长, 码) -> 符号
    max_len: u32,
}
impl Huffman {
    fn new(lengths: &[u8]) -> Option<Huffman> {
        let max_len = *lengths.iter().max()? as u32;
        if max_len == 0 || max_len > 15 {
            return None;
        }
        let mut bl_count = [0u32; 16];
        for &l in lengths {
            if l > 0 {
                bl_count[l as usize] += 1;
            }
        }
        let mut next_code = [0u32; 16];
        let mut code = 0u32;
        for bits in 1..16 {
            code = (code + bl_count[bits - 1]) << 1;
            next_code[bits] = code;
        }
        let mut map = HashMap::new();
        for (sym, &l) in lengths.iter().enumerate() {
            if l > 0 {
                let c = next_code[l as usize];
                next_code[l as usize] += 1;
                map.insert((l as u32, c), sym as u16);
            }
        }
        Some(Huffman { map, max_len })
    }
    fn decode(&self, br: &mut BitReader) -> Option<u16> {
        let (mut code, mut len) = (0u32, 0u32);
        loop {
            code = (code << 1) | br.bits(1)?;
            len += 1;
            if let Some(s) = self.map.get(&(len, code)) {
                return Some(*s);
            }
            if len >= self.max_len {
                return None;
            }
        }
    }
}
/// zlib 解压（PNG IDAT 用）；校验头方法位，不验 adler（PNG 另有 chunk CRC）。
fn zlib_decompress(data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 2 || data[0] & 0x0F != 8 {
        return None;
    }
    let mut br = BitReader { data: &data[2..], pos: 0 };
    let mut out: Vec<u8> = Vec::new();
    loop {
        let bfinal = br.bits(1)?;
        match br.bits(2)? {
            0 => {
                br.align_byte();
                let len = br.bits(16)? as usize;
                let _nlen = br.bits(16)?;
                for _ in 0..len {
                    out.push(br.bits(8)? as u8);
                }
            }
            btype @ (1 | 2) => {
                let (lit, dist) = if btype == 1 {
                    let mut ll = [8u8; 288];
                    for x in &mut ll[144..256] { *x = 9; }
                    for x in &mut ll[256..280] { *x = 7; }
                    (Huffman::new(&ll)?, Huffman::new(&[5u8; 30])?)
                } else {
                    let hlit = br.bits(5)? as usize + 257;
                    let hdist = br.bits(5)? as usize + 1;
                    let hclen = br.bits(4)? as usize + 4;
                    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10,
                        5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                    let mut cl = [0u8; 19];
                    for &idx in ORDER.iter().take(hclen) {
                        cl[idx] = br.bits(3)? as u8;
                    }
                    let clh = Huffman::new(&cl)?;
                    let mut lengths = vec![0u8; hlit + hdist];
                    let mut i = 0;
                    while i < lengths.len() {
                        match clh.decode(&mut br)? {
                            s @ 0..=15 => {
                                lengths[i] = s as u8;
                                i += 1;
                            }
                            16 => {
                                if i == 0 {
                                    return None;
                                }
                                let prev = lengths[i - 1];
                                let rep = 3 + br.bits(2)? as usize;
                                for _ in 0..rep {
                                    *lengths.get_mut(i)? = prev;
                                    i += 1;
                                }
                            }
                            17 => i += 3 + br.bits(3)? as usize,
                            18 => i += 11 + br.bits(7)? as usize,
                            _ => return None,
                        }
                    }
                    if i > lengths.len() {
                        return None;
                    }
                    (Huffman::new(&lengths[..hlit])?,
                     Huffman::new(&lengths[hlit..])?)
                };
                loop {
                    match lit.decode(&mut br)? {
                        s @ 0..=255 => out.push(s as u8),
                        256 => break,
                        s @ 257..=285 => {
                            let li = (s - 257) as usize;
                            let len = LEN_BASE[li]
                                + br.bits(LEN_EXTRA[li])? as usize;
                            let di = dist.decode(&mut br)? as usize;
                            if di >= 30 {
                                return None;
                            }
                            let d = DIST_BASE[di]
                                + br.bits(DIST_EXTRA[di])? as usize;
                            if d > out.len() {
                                return None;
                            }
                            let start = out.len() - d;
                            for k in 0..len {
                                let b = out[start + k];
                                out.push(b);
                            }
                        }
                        _ => return None,
                    }
                    if out.len() > 64 * 1024 * 1024 {
                        return None;
                    }
                }
            }
            _ => return None,
        }
        if bfinal == 1 {
            break;
        }
    }
    Some(out)
}
/// PNG 解码（8/16 位、灰/灰A/RGB/RGBA/调色板、非隔行）-> RGB + 可选 alpha。
/// 不支持的格式返回 None，调用方回退文字抬头，绝不让导出失败。
pub(crate) fn decode_png(bytes: &[u8]) -> Option<PdfImage> {
    if bytes.len() < 8 || &bytes[0..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let (mut w, mut h, mut depth, mut ctype, mut interlace) = (0u32, 0u32, 0u8, 0u8, 0u8);
    let mut palette: Vec<u8> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();
    let mut idat: Vec<u8> = Vec::new();
    let mut pos = 8usize;
    while pos + 12 <= bytes.len() {
        let len = be32(bytes, pos)? as usize;
        let tag = bytes.get(pos + 4..pos + 8)?;
        let data = bytes.get(pos + 8..pos + 8 + len)?;
        match tag {
            b"IHDR" => {
                w = be32(data, 0)?;
                h = be32(data, 4)?;
                depth = *data.get(8)?;
                ctype = *data.get(9)?;
                interlace = *data.get(12)?;
            }
            b"PLTE" => palette = data.to_vec(),
            b"tRNS" => trns = data.to_vec(),
            b"IDAT" => idat.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
        pos += 12 + len;
    }
    let channels: usize = match ctype {
        0 => 1, 2 => 3, 3 => 1, 4 => 2, 6 => 4, _ => return None,
    };
    if w == 0 || h == 0 || (w as u64) * (h as u64) > 16_000_000
        || interlace != 0 || !(depth == 8 || depth == 16)
        || (ctype == 3 && depth != 8) {
        return None;
    }
    let bps = (depth / 8) as usize; // 每样本字节
    let bpp = channels * bps; // 过滤器像素字节距
    let stride = w as usize * bpp;
    let raw = zlib_decompress(&idat)?;
    if raw.len() < (stride + 1) * h as usize {
        return None;
    }
    // 去过滤（Sub/Up/Average/Paeth）
    let mut img = vec![0u8; stride * h as usize];
    for y in 0..h as usize {
        let filter = raw[y * (stride + 1)];
        let row = &raw[y * (stride + 1) + 1..(y + 1) * (stride + 1)];
        for x in 0..stride {
            let a = if x >= bpp { img[y * stride + x - bpp] } else { 0 };
            let b = if y > 0 { img[(y - 1) * stride + x] } else { 0 };
            let c = if x >= bpp && y > 0 {
                img[(y - 1) * stride + x - bpp]
            } else {
                0
            };
            let pred = match filter {
                0 => 0,
                1 => a,
                2 => b,
                3 => ((a as u16 + b as u16) / 2) as u8,
                4 => {
                    let p = a as i32 + b as i32 - c as i32;
                    let (pa, pb, pc) = ((p - a as i32).abs(),
                                        (p - b as i32).abs(),
                                        (p - c as i32).abs());
                    if pa <= pb && pa <= pc { a }
                    else if pb <= pc { b } else { c }
                }
                _ => return None,
            };
            img[y * stride + x] = row[x].wrapping_add(pred);
        }
    }
    // 样本取高字节（16 位）后转 RGB/alpha
    let sample = |px: usize, ch: usize| -> u8 { img[px * bpp + ch * bps] };
    let npix = (w * h) as usize;
    let mut rgb = vec![0u8; npix * 3];
    let mut alpha = vec![255u8; npix];
    let mut has_alpha = false;
    for px in 0..npix {
        let (r, g, b, a) = match ctype {
            0 => { let v = sample(px, 0); (v, v, v, 255) }
            2 => (sample(px, 0), sample(px, 1), sample(px, 2), 255),
            3 => {
                let idx = sample(px, 0) as usize;
                let p = palette.get(idx * 3..idx * 3 + 3)?;
                (p[0], p[1], p[2], trns.get(idx).copied().unwrap_or(255))
            }
            4 => { let v = sample(px, 0); (v, v, v, sample(px, 1)) }
            _ => (sample(px, 0), sample(px, 1), sample(px, 2), sample(px, 3)),
        };
        rgb[px * 3..px * 3 + 3].copy_from_slice(&[r, g, b]);
        alpha[px] = a;
        if a != 255 {
            has_alpha = true;
        }
    }
    Some(PdfImage { w, h, rgb, alpha: if has_alpha { Some(alpha) } else { None }, jpeg: None })
}
// ---------- 签名图片（v0.10.0：预览/Excel/PDF 三处一致） ----------
// people.signature 为 data URI（SVG/PNG/JPG）。预览 GPUI 直接显示原图；
// Excel 嵌 PNG/JPEG media，PDF 嵌 Image XObject（JPEG 直嵌 DCTDecode）。
// SVG 签名（种子 7 人均为路径 SVG）自写路径栅格化转 PNG/RGBA，
// 填充色取 class 样式/fill 属性，fill-rule evenodd/nonzero 都支持。
pub(crate) struct SigImage {
    pub(crate) data: Vec<u8>,       // Excel media 字节（PNG/JPEG）
    pub(crate) ext: &'static str,   // "png" / "jpeg"
    pub(crate) w: u32,
    pub(crate) h: u32,
    pub(crate) pdf: PdfImage,
}
/// 签名显示尺寸（pt）：高 25.5pt（预览 34px）、宽封顶 112.5pt（预览 150px），
/// Excel/PDF 与预览同尺寸。
pub(crate) fn sig_display_pt(w: u32, h: u32) -> (f64, f64) {
    let aspect = w.max(1) as f64 / h.max(1) as f64;
    let mut sh = 25.5;
    let mut sw = sh * aspect;
    if sw > 112.5 {
        sw = 112.5;
        sh = sw / aspect;
    }
    (sw, sh)
}
fn b64_decode(b64: &str) -> Option<Vec<u8>> {
    let mut vals: Vec<u8> = Vec::new();
    for ch in b64.bytes() {
        let v = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'a'..=b'z' => ch - b'a' + 26,
            b'0'..=b'9' => ch - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b'\n' | b'\r' | b' ' => continue,
            _ => return None,
        };
        vals.push(v);
    }
    let mut out: Vec<u8> = Vec::new();
    for chunk in vals.chunks(4) {
        if chunk.len() < 2 {
            return None;
        }
        let n = chunk.iter().fold(0u32, |a, v| (a << 6) | *v as u32)
            << (6 * (4 - chunk.len()));
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    if out.is_empty() { None } else { Some(out) }
}
fn jpeg_dims(bytes: &[u8]) -> Option<(u32, u32, &'static str)> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }
    let mut pos = 2usize;
    while pos + 4 <= bytes.len() {
        if bytes[pos] != 0xFF {
            return None;
        }
        let marker = bytes[pos + 1];
        if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
            let h = be16(bytes, pos + 5)? as u32;
            let w = be16(bytes, pos + 7)? as u32;
            let comps = *bytes.get(pos + 9)?;
            let cs = match comps {
                1 => "DeviceGray",
                4 => "DeviceCMYK",
                _ => "DeviceRGB",
            };
            return Some((w, h, cs));
        }
        let len = be16(bytes, pos + 2)? as usize;
        if len < 2 {
            return None;
        }
        pos += 2 + len;
    }
    None
}
fn encode_png_rgba(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let chunk = |tag: &[u8; 4], data: &[u8]| -> Vec<u8> {
        let mut out = (data.len() as u32).to_be_bytes().to_vec();
        out.extend_from_slice(tag);
        out.extend_from_slice(data);
        let mut crc_data = tag.to_vec();
        crc_data.extend_from_slice(data);
        out.extend_from_slice(&crc32(&crc_data).to_be_bytes());
        out
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    let stride = w as usize * 4;
    let mut raw = Vec::with_capacity((stride + 1) * h as usize);
    for y in 0..h as usize {
        raw.push(0);
        raw.extend_from_slice(&rgba[y * stride..(y + 1) * stride]);
    }
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend_from_slice(&chunk(b"IHDR", &ihdr));
    png.extend_from_slice(&chunk(b"IDAT", &zlib_compress(&raw)));
    png.extend_from_slice(&chunk(b"IEND", &[]));
    png
}
type Mat = [f64; 6]; // a b c d e f: x'=a*x+c*y+e, y'=b*x+d*y+f
fn mat_mul(m: Mat, n: Mat) -> Mat {
    [m[0] * n[0] + m[2] * n[1], m[1] * n[0] + m[3] * n[1],
     m[0] * n[2] + m[2] * n[3], m[1] * n[2] + m[3] * n[3],
     m[0] * n[4] + m[2] * n[5] + m[4], m[1] * n[4] + m[3] * n[5] + m[5]]
}
fn mat_pt(m: Mat, x: f64, y: f64) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}
fn parse_svg_transform(s: &str) -> Mat {
    let mut out: Mat = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut rest = s;
    while let Some(open) = rest.find('(') {
        let name = rest[..open].trim().rsplit(|c: char| c.is_whitespace() || c == ')')
            .next().unwrap_or("");
        let Some(close) = rest[open..].find(')') else { break };
        let nums: Vec<f64> = rest[open + 1..open + close]
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|x| !x.is_empty())
            .filter_map(|x| x.parse().ok()).collect();
        let m: Mat = match (name, nums.len()) {
            ("matrix", 6) => [nums[0], nums[1], nums[2], nums[3], nums[4], nums[5]],
            ("translate", 1) => [1.0, 0.0, 0.0, 1.0, nums[0], 0.0],
            ("translate", 2) => [1.0, 0.0, 0.0, 1.0, nums[0], nums[1]],
            ("scale", 1) => [nums[0], 0.0, 0.0, nums[0], 0.0, 0.0],
            ("scale", 2) => [nums[0], 0.0, 0.0, nums[1], 0.0, 0.0],
            ("rotate", 1) => {
                let r = nums[0].to_radians();
                [r.cos(), r.sin(), -r.sin(), r.cos(), 0.0, 0.0]
            }
            _ => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        };
        out = mat_mul(out, m);
        rest = &rest[open + close + 1..];
    }
    out
}
fn svg_attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    for quote in ['"', '\''] {
        let pat = format!("{name}={quote}");
        if let Some(pos) = tag.find(&pat) {
            // 属性名前须是空白，避免 d 误匹配 id 等
            if pos == 0 || tag.as_bytes()[pos - 1].is_ascii_whitespace() {
                let start = pos + pat.len();
                if let Some(end) = tag[start..].find(quote) {
                    return Some(&tag[start..start + end]);
                }
            }
        }
    }
    None
}
fn parse_svg_color(v: &str) -> Option<Option<(u8, u8, u8)>> {
    let v = v.trim().to_lowercase();
    if v == "none" || v == "transparent" {
        return Some(None);
    }
    if v == "white" || v == "#fff" || v == "#ffffff" {
        return Some(Some((255, 255, 255)));
    }
    if v == "black" || v == "#000" || v == "#000000" {
        return Some(Some((0, 0, 0)));
    }
    if let Some(hex) = v.strip_prefix('#') {
        if hex.len() == 6 {
            let n = u32::from_str_radix(hex, 16).ok()?;
            return Some(Some(((n >> 16) as u8, (n >> 8) as u8, n as u8)));
        }
        if hex.len() == 3 {
            let n = u32::from_str_radix(hex, 16).ok()?;
            let (r, g, b) = ((n >> 8) & 15, (n >> 4) & 15, n & 15);
            return Some(Some(((r * 17) as u8, (g * 17) as u8, (b * 17) as u8)));
        }
    }
    None
}
/// SVG 路径 -> 多边形子路径（曲线展平），坐标已应用 transform。
fn svg_path_polys(d: &str, mat: Mat) -> Vec<Vec<(f64, f64)>> {
    // 词法：命令字母与数字
    #[derive(Clone, Copy)]
    enum Tok { Cmd(char), Num(f64) }
    let mut toks: Vec<Tok> = Vec::new();
    let bytes = d.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i] as char;
        if c.is_ascii_alphabetic() {
            toks.push(Tok::Cmd(c));
            i += 1;
        } else if c.is_ascii_digit() || c == '.' || c == '-' || c == '+' {
            let start = i;
            if c == '-' || c == '+' { i += 1; }
            let mut seen_dot = false;
            let mut seen_exp = false;
            while i < bytes.len() {
                let ch = bytes[i] as char;
                if ch.is_ascii_digit() {
                    i += 1;
                } else if ch == '.' && !seen_dot && !seen_exp {
                    seen_dot = true;
                    i += 1;
                } else if (ch == 'e' || ch == 'E') && !seen_exp && i > start {
                    seen_exp = true;
                    i += 1;
                    if i < bytes.len() && (bytes[i] == b'-' || bytes[i] == b'+') {
                        i += 1;
                    }
                } else {
                    break;
                }
            }
            if let Ok(n) = d[start..i].parse::<f64>() {
                toks.push(Tok::Num(n));
            }
        } else {
            i += 1;
        }
    }
    let mut polys: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut cur_poly: Vec<(f64, f64)> = Vec::new();
    let (mut cx, mut cy) = (0.0f64, 0.0f64); // 当前点
    let (mut sx, mut sy) = (0.0f64, 0.0f64); // 子路径起点
    let (mut pcx, mut pcy) = (0.0f64, 0.0f64); // 上一控制点
    let mut prev_cmd = ' ';
    let mut cmd = ' ';
    let mut idx = 0usize;
    let push_pt = |poly: &mut Vec<(f64, f64)>, x: f64, y: f64| {
        let p = mat_pt(mat, x, y);
        if poly.last().map(|q| (q.0 - p.0).abs() > 1e-9 || (q.1 - p.1).abs() > 1e-9)
            .unwrap_or(true) {
            poly.push(p);
        }
    };
    while idx < toks.len() {
        if let Tok::Cmd(c) = toks[idx] {
            cmd = c;
            idx += 1;
            if cmd == 'Z' || cmd == 'z' {
                if cur_poly.len() > 2 {
                    polys.push(std::mem::take(&mut cur_poly));
                } else {
                    cur_poly.clear();
                }
                cx = sx;
                cy = sy;
                prev_cmd = cmd;
                continue;
            }
        }
        // 取一组参数
        let rel = cmd.is_ascii_lowercase();
        let up = cmd.to_ascii_uppercase();
        let need = match up {
            'M' | 'L' | 'T' => 2,
            'H' | 'V' => 1,
            'C' => 6,
            'S' | 'Q' => 4,
            'A' => 7,
            _ => 0,
        };
        if need == 0 || idx + need > toks.len() {
            break;
        }
        let mut args = [0.0f64; 7];
        let mut ok = true;
        for (k, a) in args.iter_mut().enumerate().take(need) {
            match toks[idx + k] {
                Tok::Num(n) => *a = n,
                Tok::Cmd(_) => { ok = false; break; }
            }
        }
        if !ok {
            break;
        }
        idx += need;
        let abs = |x: f64, y: f64, cx: f64, cy: f64| {
            if rel { (cx + x, cy + y) } else { (x, y) }
        };
        match up {
            'M' => {
                if cur_poly.len() > 2 {
                    polys.push(std::mem::take(&mut cur_poly));
                } else {
                    cur_poly.clear();
                }
                let (x, y) = abs(args[0], args[1], cx, cy);
                cx = x; cy = y; sx = x; sy = y;
                push_pt(&mut cur_poly, x, y);
                // 后续坐标对按 L 处理
                cmd = if rel { 'l' } else { 'L' };
            }
            'L' => {
                let (x, y) = abs(args[0], args[1], cx, cy);
                push_pt(&mut cur_poly, x, y);
                cx = x; cy = y;
            }
            'H' => {
                let x = if rel { cx + args[0] } else { args[0] };
                push_pt(&mut cur_poly, x, cy);
                cx = x;
            }
            'V' => {
                let y = if rel { cy + args[0] } else { args[0] };
                push_pt(&mut cur_poly, cx, y);
                cy = y;
            }
            'C' | 'S' => {
                let (c1x, c1y) = if up == 'C' {
                    abs(args[0], args[1], cx, cy)
                } else if prev_cmd.to_ascii_uppercase() == 'C'
                    || prev_cmd.to_ascii_uppercase() == 'S' {
                    (2.0 * cx - pcx, 2.0 * cy - pcy)
                } else {
                    (cx, cy)
                };
                let (c2x, c2y, x, y) = if up == 'C' {
                    let (a, b) = abs(args[2], args[3], cx, cy);
                    let (e, f) = abs(args[4], args[5], cx, cy);
                    (a, b, e, f)
                } else {
                    let (a, b) = abs(args[0], args[1], cx, cy);
                    let (e, f) = abs(args[2], args[3], cx, cy);
                    (a, b, e, f)
                };
                for step in 1..=24 {
                    let t = step as f64 / 24.0;
                    let u = 1.0 - t;
                    let px = u * u * u * cx + 3.0 * u * u * t * c1x
                        + 3.0 * u * t * t * c2x + t * t * t * x;
                    let py = u * u * u * cy + 3.0 * u * u * t * c1y
                        + 3.0 * u * t * t * c2y + t * t * t * y;
                    push_pt(&mut cur_poly, px, py);
                }
                pcx = c2x; pcy = c2y;
                cx = x; cy = y;
            }
            'Q' | 'T' => {
                let (qx, qy, x, y) = if up == 'Q' {
                    let (a, b) = abs(args[0], args[1], cx, cy);
                    let (e, f) = abs(args[2], args[3], cx, cy);
                    (a, b, e, f)
                } else {
                    let (e, f) = abs(args[0], args[1], cx, cy);
                    let (a, b) = if prev_cmd.to_ascii_uppercase() == 'Q'
                        || prev_cmd.to_ascii_uppercase() == 'T' {
                        (2.0 * cx - pcx, 2.0 * cy - pcy)
                    } else {
                        (cx, cy)
                    };
                    (a, b, e, f)
                };
                for step in 1..=16 {
                    let t = step as f64 / 16.0;
                    let u = 1.0 - t;
                    push_pt(&mut cur_poly,
                            u * u * cx + 2.0 * u * t * qx + t * t * x,
                            u * u * cy + 2.0 * u * t * qy + t * t * y);
                }
                pcx = qx; pcy = qy;
                cx = x; cy = y;
            }
            'A' => {
                // 椭圆弧端点参数化 -> 中心参数化展平（忽略旋转的近似足够签名用）
                let (x, y) = abs(args[5], args[6], cx, cy);
                let (rx, ry) = (args[0].abs().max(0.01), args[1].abs().max(0.01));
                let large = args[3] != 0.0;
                let sweep = args[4] != 0.0;
                let (dx, dy) = ((cx - x) / 2.0, (cy - y) / 2.0);
                let lam = dx * dx / (rx * rx) + dy * dy / (ry * ry);
                let (rx, ry) = if lam > 1.0 {
                    (rx * lam.sqrt(), ry * lam.sqrt())
                } else { (rx, ry) };
                let num = (rx * rx * ry * ry - rx * rx * dy * dy
                    - ry * ry * dx * dx).max(0.0);
                let den = rx * rx * dy * dy + ry * ry * dx * dx;
                let co = if den > 0.0 { (num / den).sqrt() } else { 0.0 };
                let sign = if large == sweep { -1.0 } else { 1.0 };
                let ccx = sign * co * rx * dy / ry + (cx + x) / 2.0;
                let ccy = -sign * co * ry * dx / rx + (cy + y) / 2.0;
                let a1 = ((cy - ccy) / ry).atan2((cx - ccx) / rx);
                let a2 = ((y - ccy) / ry).atan2((x - ccx) / rx);
                let mut da = a2 - a1;
                if sweep && da < 0.0 { da += std::f64::consts::TAU; }
                if !sweep && da > 0.0 { da -= std::f64::consts::TAU; }
                for step in 1..=24 {
                    let a = a1 + da * step as f64 / 24.0;
                    push_pt(&mut cur_poly, ccx + rx * a.cos(), ccy + ry * a.sin());
                }
                cx = x; cy = y;
            }
            _ => {}
        }
        prev_cmd = cmd;
    }
    if cur_poly.len() > 2 {
        polys.push(cur_poly);
    }
    polys
}
/// SVG 签名栅格化：viewBox 映射到高 128px 位图，2x2 超采样抗锯齿。
/// 返回 (w, h, RGBA)。无路径/解析失败返回 None（调用方回退姓名文字）。
fn rasterize_svg(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let text = String::from_utf8_lossy(bytes).to_string();
    // 去注释与 metadata（内含编辑器私有数据，可能有伪标签）
    let mut clean = String::new();
    let mut rest = text.as_str();
    loop {
        let meta = rest.find("<metadata");
        let comment = rest.find("<!--");
        let (pos, end_pat) = match (meta, comment) {
            (Some(a), Some(b)) if a < b => (a, "</metadata>"),
            (Some(a), None) => (a, "</metadata>"),
            (_, Some(b)) => (b, "-->"),
            (None, None) => break,
        };
        clean.push_str(&rest[..pos]);
        match rest[pos..].find(end_pat) {
            Some(e) => rest = &rest[pos + e + end_pat.len()..],
            None => {
                // 自闭合 <metadata/>
                match rest[pos..].find("/>") {
                    Some(e) => rest = &rest[pos + e + 2..],
                    None => break,
                }
            }
        }
    }
    clean.push_str(rest);
    // viewBox
    let svg_tag_end = clean.find("<svg")?;
    let svg_tag = &clean[svg_tag_end..clean[svg_tag_end..].find('>')? + svg_tag_end];
    let (vx, vy, vw, vh) = match svg_attr(svg_tag, "viewBox") {
        Some(vb) => {
            let nums: Vec<f64> = vb.split(|c: char| c == ',' || c.is_whitespace())
                .filter(|x| !x.is_empty()).filter_map(|x| x.parse().ok()).collect();
            if nums.len() == 4 && nums[2] > 0.0 && nums[3] > 0.0 {
                (nums[0], nums[1], nums[2], nums[3])
            } else {
                return None;
            }
        }
        None => {
            let num = |k: &str| svg_attr(svg_tag, k)
                .and_then(|v| v.trim_end_matches("mm").trim_end_matches("px")
                    .parse::<f64>().ok());
            (0.0, 0.0, num("width")?, num("height")?)
        }
    };
    // class 样式 fill
    let mut class_fill: HashMap<String, Option<(u8, u8, u8)>> = HashMap::new();
    let mut scan = clean.as_str();
    while let Some(pos) = scan.find('{') {
        let before = &scan[..pos];
        if let Some(dot) = before.rfind('.') {
            let name: String = before[dot + 1..].chars()
                .take_while(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            if let Some(close) = scan[pos..].find('}') {
                let body = &scan[pos..pos + close];
                if let Some(fp) = body.find("fill:") {
                    let val: String = body[fp + 5..].chars()
                        .take_while(|c| *c != ';' && *c != '}').collect();
                    if let Some(c) = parse_svg_color(&val) {
                        class_fill.insert(name, c);
                    }
                }
            }
        }
        scan = &scan[pos + 1..];
    }
    let svg_even_odd = clean.contains("fill-rule:evenodd")
        || clean.contains("fill-rule: evenodd");
    // 目标位图
    let th = 128u32;
    let tw = ((th as f64 * vw / vh).round() as u32).clamp(16, 640);
    let scale_x = tw as f64 / vw;
    let scale_y = th as f64 / vh;
    let mut rgba = vec![0u8; (tw * th * 4) as usize];
    // 顺序扫描 g/path，维护 transform 栈
    let mut mat_stack: Vec<Mat> = vec![[1.0, 0.0, 0.0, 1.0, 0.0, 0.0]];
    let mut pos = 0usize;
    let mut painted = false;
    while pos < clean.len() {
        let Some(lt) = clean[pos..].find('<') else { break };
        let start = pos + lt;
        let Some(gt) = clean[start..].find('>') else { break };
        let tag = &clean[start..start + gt + 1];
        pos = start + gt + 1;
        if tag.starts_with("</g") {
            if mat_stack.len() > 1 {
                mat_stack.pop();
            }
            continue;
        }
        if tag.starts_with("<g") && (tag.as_bytes().get(2).map(|b| b.is_ascii_whitespace() || *b == b'>').unwrap_or(false)) {
            if tag.ends_with("/>") {
                continue;
            }
            let cur = *mat_stack.last().unwrap();
            let m = svg_attr(tag, "transform").map(parse_svg_transform)
                .unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
            mat_stack.push(mat_mul(cur, m));
            continue;
        }
        if !tag.starts_with("<path") {
            continue;
        }
        let Some(d) = svg_attr(tag, "d") else { continue };
        // 填充色：fill 属性 > style > class > 默认黑；fill:none 跳过
        let mut fill: Option<Option<(u8, u8, u8)>> = None;
        if let Some(f) = svg_attr(tag, "fill") {
            fill = parse_svg_color(f);
        }
        if fill.is_none() {
            if let Some(style) = svg_attr(tag, "style") {
                if let Some(fp) = style.find("fill:") {
                    let val: String = style[fp + 5..].chars()
                        .take_while(|c| *c != ';').collect();
                    fill = parse_svg_color(&val);
                }
            }
        }
        if fill.is_none() {
            if let Some(class) = svg_attr(tag, "class") {
                for name in class.split_whitespace() {
                    if let Some(c) = class_fill.get(name) {
                        fill = Some(*c);
                        break;
                    }
                }
            }
        }
        let Some(color) = fill.unwrap_or(Some((0, 0, 0))) else { continue };
        let even_odd = svg_even_odd
            || svg_attr(tag, "fill-rule").map(|v| v.contains("evenodd")).unwrap_or(false);
        let cur = *mat_stack.last().unwrap();
        let m = svg_attr(tag, "transform").map(parse_svg_transform)
            .map(|pm| mat_mul(cur, pm)).unwrap_or(cur);
        let polys = svg_path_polys(d, m);
        if polys.is_empty() {
            continue;
        }
        // 映射到像素坐标
        let polys_px: Vec<Vec<(f64, f64)>> = polys.iter().map(|poly| {
            poly.iter().map(|(x, y)| ((x - vx) * scale_x, (y - vy) * scale_y)).collect()
        }).collect();
        // 扫描线填充（2x2 超采样）
        const SS: i32 = 2;
        let mut cover = vec![0u8; (tw * th) as usize];
        for sy in 0..th as i32 * SS {
            let y = (sy as f64 + 0.5) / SS as f64;
            // 交点 (x, 方向)
            let mut hits: Vec<(f64, i32)> = Vec::new();
            for poly in &polys_px {
                let n = poly.len();
                for i in 0..n {
                    let (x1, y1) = poly[i];
                    let (x2, y2) = poly[(i + 1) % n];
                    if (y1 <= y && y2 > y) || (y2 <= y && y1 > y) {
                        let x = x1 + (y - y1) / (y2 - y1) * (x2 - x1);
                        hits.push((x, if y2 > y1 { 1 } else { -1 }));
                    }
                }
            }
            if hits.is_empty() {
                continue;
            }
            hits.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            let py = (sy / SS) as usize;
            let mut winding = 0i32;
            for w in hits.windows(2) {
                winding += w[0].1;
                let inside = if even_odd { winding % 2 != 0 } else { winding != 0 };
                if !inside {
                    continue;
                }
                let x_from = w[0].0.max(0.0);
                let x_to = w[1].0.min(tw as f64);
                if x_to <= x_from {
                    continue;
                }
                for sx in 0..tw as i32 * SS {
                    let x = (sx as f64 + 0.5) / SS as f64;
                    if x >= x_from && x < x_to {
                        let px = (sx / SS) as usize;
                        let idx = py * tw as usize + px;
                        if cover[idx] < (SS * SS) as u8 {
                            cover[idx] += 1;
                        }
                    }
                }
            }
        }
        for (i, cov) in cover.iter().enumerate() {
            if *cov == 0 {
                continue;
            }
            painted = true;
            let a = *cov as f64 / (SS * SS) as f64;
            let base = i * 4;
            let old_a = rgba[base + 3] as f64 / 255.0;
            let new_a = a + old_a * (1.0 - a);
            if new_a <= 0.0 {
                continue;
            }
            for ch in 0..3 {
                let src = [color.0, color.1, color.2][ch] as f64;
                let dst = rgba[base + ch] as f64;
                rgba[base + ch] = ((src * a + dst * old_a * (1.0 - a)) / new_a)
                    .round().clamp(0.0, 255.0) as u8;
            }
            rgba[base + 3] = (new_a * 255.0).round() as u8;
        }
    }
    if painted { Some((tw, th, rgba)) } else { None }
}
/// 按姓名取签名图片（Excel/PDF 用）：SVG 栅格化 PNG、PNG 原样、JPG 原样；
/// 无签名/格式不支持返回 None，调用方回退显示姓名（与预览一致）。
pub(crate) fn signature_image(raw: &HashMap<String, Vec<Value>>, name: &str)
    -> Option<SigImage> {
    if name.trim().is_empty() {
        return None;
    }
    let sig = rows_of(raw, "people").iter()
        .find(|p| s(p, "name") == name)
        .map(|p| s(p, "signature")).unwrap_or_default();
    let (head, b64) = sig.split_once(',')?;
    if !head.starts_with("data:") || !head.ends_with(";base64") {
        return None;
    }
    let mime = head.trim_start_matches("data:").trim_end_matches(";base64");
    let bytes = b64_decode(b64)?;
    match mime {
        "image/svg+xml" => {
            let (w, h, rgba) = rasterize_svg(&bytes)?;
            let png = encode_png_rgba(w, h, &rgba);
            let pdf = decode_png(&png)?;
            Some(SigImage { data: png, ext: "png", w, h, pdf })
        }
        "image/png" => {
            let pdf = decode_png(&bytes)?;
            Some(SigImage { data: bytes, ext: "png", w: pdf.w, h: pdf.h, pdf })
        }
        "image/jpeg" | "image/jpg" => {
            let (w, h, cs) = jpeg_dims(&bytes)?;
            let pdf = PdfImage {
                w, h, rgb: Vec::new(), alpha: None,
                jpeg: Some((bytes.clone(), cs)),
            };
            Some(SigImage { data: bytes, ext: "jpeg", w, h, pdf })
        }
        _ => None,
    }
}
/// TrueType 子集化：只保留用到的 glyph（+ .notdef + composite 依赖闭包），
/// glyph 重映射为紧凑新 id，重建 glyf/loca/head/hhea/maxp/hmtx/cmap(format12)/
/// post(3.0)/name，OS/2 与 hinting 表（prep/fpgm/cvt /gasp）原样带入，
/// GSUB/GPOS/GDEF/DSIG/竖排表丢弃。返回 (子集字体, 旧gid->新gid)。
/// 任一步解析不一致返回 None，调用方回退整字体嵌入，导出永不因它失败。
fn subset_font(f: &PdfFont, used: &[(u16, u32)])
    -> Option<(Vec<u8>, HashMap<u16, u16>)> {
    let bytes = &f.data; // parse_pdf_font 已抽成单 TTF（base=0）
    if be32(bytes, 0)? != 0x00010000 && &bytes[0..4] != b"true" {
        return None;
    }
    let num_tables = be16(bytes, 4)? as usize;
    let mut tables: HashMap<String, (usize, usize)> = HashMap::new();
    for i in 0..num_tables {
        let o = 12 + i * 16;
        let tag = String::from_utf8_lossy(bytes.get(o..o + 4)?).to_string();
        tables.insert(tag, (be32(bytes, o + 8)? as usize,
                            be32(bytes, o + 12)? as usize));
    }
    let table = |tag: &str| -> Option<&[u8]> {
        let (o, l) = tables.get(tag)?;
        bytes.get(*o..*o + *l)
    };
    let head = table("head")?;
    let hhea = table("hhea")?;
    let maxp = table("maxp")?;
    let hmtx = table("hmtx")?;
    let glyf = table("glyf")?;
    let loca = table("loca")?;
    if head.len() < 54 || hhea.len() < 36 || maxp.len() < 6 {
        return None;
    }
    let num_glyphs = be16(maxp, 4)? as usize;
    let num_h = be16(hhea, 34)? as usize;
    if num_glyphs == 0 || num_h == 0 || num_h > num_glyphs {
        return None;
    }
    let loc_format = bei16(head, 50)?;
    let mut offsets: Vec<usize> = Vec::with_capacity(num_glyphs + 1);
    for i in 0..=num_glyphs {
        let off = match loc_format {
            0 => be16(loca, i * 2)? as usize * 2,
            1 => be32(loca, i * 4)? as usize,
            _ => return None,
        };
        if off > glyf.len() {
            return None;
        }
        offsets.push(off);
    }
    let glyph = |gid: u16| -> Option<&[u8]> {
        let i = gid as usize;
        if i >= num_glyphs || offsets[i] > offsets[i + 1] {
            return None;
        }
        glyf.get(offsets[i]..offsets[i + 1])
    };
    // composite 组件定位：返回 (组件gid 在 glyph 内的偏移, 组件gid)
    let components = |g: &[u8]| -> Option<Vec<(usize, u16)>> {
        if g.len() < 10 || bei16(g, 0)? >= 0 {
            return Some(Vec::new());
        }
        let mut out = Vec::new();
        let mut p = 10usize;
        loop {
            let flags = be16(g, p)?;
            let comp = be16(g, p + 2)?;
            out.push((p + 2, comp));
            p += 4;
            p += if flags & 0x0001 != 0 { 4 } else { 2 }; // 参数
            if flags & 0x0008 != 0 {
                p += 2; // scale
            } else if flags & 0x0040 != 0 {
                p += 4; // x/y scale
            } else if flags & 0x0080 != 0 {
                p += 8; // 2x2
            }
            if flags & 0x0020 == 0 {
                break; // 无 MORE_COMPONENTS
            }
            if p > g.len() {
                return None;
            }
        }
        Some(out)
    };
    // 闭包：用字 + .notdef + composite 依赖（递归）
    let mut keep: HashSet<u16> = HashSet::new();
    let mut stack: Vec<u16> = vec![0];
    stack.extend(used.iter().map(|(g, _)| *g));
    while let Some(gid) = stack.pop() {
        if (gid as usize) >= num_glyphs {
            return None;
        }
        if keep.insert(gid) {
            for (_, comp) in components(glyph(gid)?)? {
                stack.push(comp);
            }
        }
    }
    let mut old_ids: Vec<u16> = keep.into_iter().collect();
    old_ids.sort_unstable();
    let remap: HashMap<u16, u16> = old_ids.iter().enumerate()
        .map(|(new, old)| (*old, new as u16)).collect();
    let n = old_ids.len();
    // glyf + loca（长格式，每 glyph 4 字节对齐；composite 组件 gid 改新 id）
    let mut new_glyf: Vec<u8> = Vec::new();
    let mut new_loca: Vec<u8> = Vec::new();
    for old in &old_ids {
        new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());
        let mut g = glyph(*old)?.to_vec();
        for (off, comp) in components(&g)? {
            let new_comp = *remap.get(&comp)?;
            g[off..off + 2].copy_from_slice(&new_comp.to_be_bytes());
        }
        new_glyf.extend_from_slice(&g);
        while new_glyf.len() % 4 != 0 {
            new_glyf.push(0);
        }
    }
    new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());
    // hmtx：全部 glyph 全度量（advance + lsb），hhea.numberOfHMetrics=n
    let advance = |gid: u16| -> Option<u16> {
        let i = (gid as usize).min(num_h - 1);
        be16(hmtx, i * 4)
    };
    let lsb = |gid: u16| -> Option<i16> {
        let i = gid as usize;
        if i < num_h {
            bei16(hmtx, i * 4 + 2)
        } else {
            bei16(hmtx, num_h * 4 + (i - num_h) * 2)
        }
    };
    let mut new_hmtx: Vec<u8> = Vec::new();
    let mut max_adv = 0u16;
    for old in &old_ids {
        let adv = advance(*old)?;
        max_adv = max_adv.max(adv);
        new_hmtx.extend_from_slice(&adv.to_be_bytes());
        new_hmtx.extend_from_slice(&lsb(*old)?.to_be_bytes());
    }
    // cmap format12：码点 -> 新 gid，连续段合并
    let mut pairs: Vec<(u32, u16)> = used.iter()
        .filter_map(|(g, cp)| remap.get(g).map(|ng| (*cp, *ng)))
        .collect();
    pairs.sort_unstable();
    pairs.dedup();
    let mut groups: Vec<(u32, u32, u32)> = Vec::new(); // start,end,startGid
    for (cp, ng) in pairs {
        match groups.last_mut() {
            Some((start, end, sg)) if cp == *end + 1
                && ng as u32 == *sg + (cp - *start) => {
                *end = cp;
            }
            _ => groups.push((cp, cp, ng as u32)),
        }
    }
    let mut cmap: Vec<u8> = Vec::new();
    cmap.extend_from_slice(&0u16.to_be_bytes()); // version
    cmap.extend_from_slice(&2u16.to_be_bytes()); // numTables
    for (platform, encoding) in [(0u16, 4u16), (3, 10)] {
        cmap.extend_from_slice(&platform.to_be_bytes());
        cmap.extend_from_slice(&encoding.to_be_bytes());
        cmap.extend_from_slice(&20u32.to_be_bytes()); // 子表偏移
    }
    cmap.extend_from_slice(&12u16.to_be_bytes()); // format
    cmap.extend_from_slice(&0u16.to_be_bytes()); // reserved
    cmap.extend_from_slice(&((16 + groups.len() * 12) as u32).to_be_bytes());
    cmap.extend_from_slice(&0u32.to_be_bytes()); // language
    cmap.extend_from_slice(&(groups.len() as u32).to_be_bytes());
    for (start, end, sg) in &groups {
        cmap.extend_from_slice(&start.to_be_bytes());
        cmap.extend_from_slice(&end.to_be_bytes());
        cmap.extend_from_slice(&sg.to_be_bytes());
    }
    // head/hhea/maxp 拷贝改字段
    let mut new_head = head[..54].to_vec();
    new_head[8..12].copy_from_slice(&[0, 0, 0, 0]); // checkSumAdjustment 后填
    new_head[50..52].copy_from_slice(&1i16.to_be_bytes()); // loca 长格式
    let mut new_hhea = hhea[..36].to_vec();
    new_hhea[10..12].copy_from_slice(&max_adv.to_be_bytes());
    new_hhea[34..36].copy_from_slice(&(n as u16).to_be_bytes());
    let mut new_maxp = if maxp.len() >= 32 {
        maxp[..32].to_vec()
    } else {
        let mut m = vec![0u8; 32];
        m[0..4].copy_from_slice(&0x00010000u32.to_be_bytes());
        m[14..16].copy_from_slice(&1u16.to_be_bytes()); // maxZones
        m
    };
    new_maxp[4..6].copy_from_slice(&(n as u16).to_be_bytes());
    // post 3.0（无 glyph 名）+ 最小 name 表
    let mut post = vec![0u8; 32];
    post[0..4].copy_from_slice(&0x00030000u32.to_be_bytes());
    if let Some(old_post) = table("post") {
        if old_post.len() >= 16 {
            post[4..16].copy_from_slice(&old_post[4..16]); // italic/underline/fixed
        }
    }
    let name = {
        let strs: [(u16, &str); 4] = [(1, &f.name), (2, "Regular"),
                                      (4, &f.name), (6, &f.name)];
        let mut storage: Vec<u8> = Vec::new();
        let mut records: Vec<u8> = Vec::new();
        for (id, text) in strs {
            let utf16: Vec<u8> = text.encode_utf16()
                .flat_map(|u| u.to_be_bytes()).collect();
            for v in [3u16, 1, 0x409, id, utf16.len() as u16,
                      storage.len() as u16] {
                records.extend_from_slice(&v.to_be_bytes());
            }
            storage.extend_from_slice(&utf16);
        }
        let mut out: Vec<u8> = Vec::new();
        out.extend_from_slice(&0u16.to_be_bytes());
        out.extend_from_slice(&4u16.to_be_bytes());
        out.extend_from_slice(&((6 + records.len()) as u16).to_be_bytes());
        out.extend_from_slice(&records);
        out.extend_from_slice(&storage);
        out
    };
    let mut out_tables: Vec<(&str, Vec<u8>)> = vec![
        ("cmap", cmap), ("glyf", new_glyf), ("head", new_head),
        ("hhea", new_hhea), ("hmtx", new_hmtx), ("loca", new_loca),
        ("maxp", new_maxp), ("name", name), ("post", post),
    ];
    for tag in ["OS/2", "cvt ", "fpgm", "prep", "gasp"] {
        if let Some(t) = table(tag) {
            out_tables.push((tag, t.to_vec()));
        }
    }
    out_tables.sort_by_key(|(tag, _)| *tag);
    // 组装 sfnt：目录 + 4 对齐表体 + 校验和 + checkSumAdjustment
    let checksum = |data: &[u8]| -> u32 {
        let mut sum = 0u32;
        for chunk in data.chunks(4) {
            let mut word = [0u8; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            sum = sum.wrapping_add(u32::from_be_bytes(word));
        }
        sum
    };
    let nt = out_tables.len();
    let entry_selector = (usize::BITS - nt.leading_zeros() - 1) as u16;
    let search_range = 16u16 << entry_selector;
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(&0x00010000u32.to_be_bytes());
    out.extend_from_slice(&(nt as u16).to_be_bytes());
    out.extend_from_slice(&search_range.to_be_bytes());
    out.extend_from_slice(&entry_selector.to_be_bytes());
    out.extend_from_slice(&(16 * nt as u16 - search_range).to_be_bytes());
    let dir_len = 12 + nt * 16;
    out.resize(dir_len, 0);
    let mut head_dir_pos = 0usize;
    let mut head_off = 0usize;
    for (i, (tag, data)) in out_tables.iter().enumerate() {
        while out.len() % 4 != 0 {
            out.push(0);
        }
        let off = out.len();
        if *tag == "head" {
            head_dir_pos = 12 + i * 16;
            head_off = off;
        }
        out.extend_from_slice(data);
        let d = 12 + i * 16;
        out[d..d + 4].copy_from_slice(tag.as_bytes());
        out[d + 4..d + 8].copy_from_slice(&checksum(data).to_be_bytes());
        out[d + 8..d + 12].copy_from_slice(&(off as u32).to_be_bytes());
        out[d + 12..d + 16].copy_from_slice(&(data.len() as u32).to_be_bytes());
    }
    let _ = head_dir_pos;
    let adjustment = 0xB1B0AFBAu32.wrapping_sub(checksum(&out));
    out[head_off + 8..head_off + 12]
        .copy_from_slice(&adjustment.to_be_bytes());
    Some((out, remap))
}
fn pdf_serialize(pages: &[PdfPage], font: Option<&PdfFont>,
                 images: &[PdfImage]) -> Vec<u8> {
    // 收集用字（旧 gid, 码点）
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
    // 字体子集化：成功则内容流/ToUnicode/W 全用新 gid，BaseFont 加子集前缀；
    // 失败回退整字体 + 旧 gid（原行为）。字体流 FlateDecode 压缩。
    let subset = font.and_then(|f| subset_font(f, &used));
    let remap: HashMap<u16, u16> = subset.as_ref()
        .map(|(_, m)| m.clone()).unwrap_or_default();
    let new_gid = |old: u16| -> u16 {
        if subset.is_some() {
            remap.get(&old).copied().unwrap_or(0)
        } else {
            old
        }
    };
    let encode = |text: &str| -> String {
        match font {
            Some(f) => text.chars().map(|c| {
                let old = f.cmap.get(&(c as u32)).copied().unwrap_or(0);
                format!("{:04X}", new_gid(old))
            }).collect(),
            None => text.encode_utf16().map(|u| format!("{u:04X}")).collect(),
        }
    };
    let mut objects: Vec<Vec<u8>> = Vec::new();
    let n_pages = pages.len();
    // 1 catalog, 2 pages, 3 font, 4 cidfont, 5 descriptor, 6 fontfile, 7 tounicode,
    // 8.. page/content 交替，其后图片 XObject（+ SMask）
    let page_ids: Vec<usize> = (0..n_pages).map(|i| 8 + i * 2).collect();
    // 图片 XObject 依次排在页面对象之后；带 alpha 的图紧跟 SMask 对象，
    // 先算每张图的起始对象号。
    let mut image_ids: Vec<usize> = Vec::new();
    let mut next_id = 8 + n_pages * 2;
    for img in images {
        image_ids.push(next_id);
        next_id += if img.alpha.is_some() { 2 } else { 1 };
    }
    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objects.push(format!("<< /Type /Pages /Kids [{}] /Count {} >>",
        page_ids.iter().map(|i| format!("{i} 0 R")).collect::<Vec<_>>().join(" "),
        n_pages).into_bytes());
    match font {
        Some(f) => {
            let base_name = if subset.is_some() {
                format!("QDSEOT+{}", f.name)
            } else {
                f.name.clone()
            };
            objects.push(format!(
                "<< /Type /Font /Subtype /Type0 /BaseFont /{} /Encoding /Identity-H /DescendantFonts [4 0 R] /ToUnicode 7 0 R >>",
                base_name).into_bytes());
            let w_arr: Vec<String> = used.iter().map(|(g, _)| {
                format!("{} [{}]", new_gid(*g),
                        f.widths.get(*g as usize).copied().unwrap_or(1000.0) as i32)
            }).collect();
            objects.push(format!(
                "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor 5 0 R /DW 1000 /W [{}] >>",
                base_name, w_arr.join(" ")).into_bytes());
            objects.push(format!(
                "<< /Type /FontDescriptor /FontName /{} /Flags 4 /FontBBox [{} {} {} {}] /Ascent {} /Descent {} /CapHeight 700 /StemV 80 /FontFile2 6 0 R >>",
                base_name, f.bbox[0], f.bbox[1], f.bbox[2], f.bbox[3],
                f.ascent, f.descent).into_bytes());
            let font_data: &[u8] = match &subset {
                Some((data, _)) => data,
                None => &f.data,
            };
            let compressed = zlib_compress(font_data);
            let mut ff = format!(
                "<< /Length {} /Length1 {} /Filter /FlateDecode >>\nstream\n",
                compressed.len(), font_data.len()).into_bytes();
            ff.extend_from_slice(&compressed);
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
                    cmap.push_str(&format!("<{:04X}> <{}>\n", new_gid(*g), uni));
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
        let xobject = if images.is_empty() {
            String::new()
        } else {
            format!(" /XObject << {} >>", image_ids.iter().enumerate()
                .map(|(i, id)| format!("/Im{} {} 0 R", i + 1, id))
                .collect::<Vec<_>>().join(" "))
        };
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.2} {:.2}] /Resources << /Font << /F1 3 0 R >>{} >> /Contents {} 0 R >>",
            page.w, page.h, xobject, content_id).into_bytes());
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
                PdfOp::Image { x, y, w, h, idx } => {
                    if *idx < images.len() {
                        content.push_str(&format!(
                            "q {:.2} 0 0 {:.2} {:.2} {:.2} cm /Im{} Do Q\n",
                            w, h, x, page.h - y - h, idx + 1));
                    }
                }
            }
        }
        objects.push(format!("<< /Length {} >>\nstream\n{}endstream",
                             content.len(), content).into_bytes());
    }
    for (ii, img) in images.iter().enumerate() {
        if let Some((jpeg, cs)) = &img.jpeg {
            let mut obj = format!(
                "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /{} /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
                img.w, img.h, cs, jpeg.len()).into_bytes();
            obj.extend_from_slice(jpeg);
            obj.extend_from_slice(b"\nendstream");
            objects.push(obj);
            continue;
        }
        let rgb_z = zlib_compress(&img.rgb);
        let smask = if img.alpha.is_some() {
            format!(" /SMask {} 0 R", image_ids[ii] + 1)
        } else {
            String::new()
        };
        let mut obj = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length {}{} >>\nstream\n",
            img.w, img.h, rgb_z.len(), smask).into_bytes();
        obj.extend_from_slice(&rgb_z);
        obj.extend_from_slice(b"\nendstream");
        objects.push(obj);
        if let Some(alpha) = &img.alpha {
            let alpha_z = zlib_compress(alpha);
            let mut obj = format!(
                "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
                img.w, img.h, alpha_z.len()).into_bytes();
            obj.extend_from_slice(&alpha_z);
            obj.extend_from_slice(b"\nendstream");
            objects.push(obj);
        }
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
    build_notice_pdf_tpl(raw, n, &template_of(raw, "notice"))
}
pub(crate) fn build_notice_pdf_tpl(raw: &HashMap<String, Vec<Value>>, n: &Value,
                        tpl_in: &Value) -> Vec<u8> {
    let tpl = tpl_in.clone();
    let geom = page_geom(&tpl);
    let font = find_pdf_font();
    let f = font.as_ref();
    let mut pages = vec![geom.new_page()];
    let mut y = geom.top;
    // 标题 22（长标题换行不溢出）
    for line in wrap_text(f, &s(&tpl, "title"), geom.content_w(), 22.0) {
        y = pdf_ensure(&mut pages, &geom, y, 34.0);
        let page = pages.last_mut().unwrap();
        pdf_text_center(page, f, (geom.left + geom.right) / 2.0, y + 22.0,
                        22.0, true, &line);
        y += 34.0;
    }
    // 信息栏 10
    let infos = tpl.get("infos").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    let info_text = infos.iter().map(|inf| format!("{}：{}", s(inf, "label"),
        info_val(raw, n, &s(inf, "field"), Some(inf))))
        .collect::<Vec<_>>().join("    ");
    for line in wrap_text(f, &info_text, geom.content_w(), 10.0) {
        y = pdf_ensure(&mut pages, &geom, y, 15.0);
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
    let row_min = tpl_row_min_px(&tpl, 65.0) * 0.75;
    let pad_x = tpl_pad_x(&tpl) * 0.75;
    let pad_y = tpl_pad_y(&tpl) * 0.75;
    let lh = tpl_param(&tpl, "line_height", 1.5, 1.0, 3.0);
    y = pdf_table_pad(&mut pages, &geom, f, y, &col_ws, Some(&heads), &rows,
                  10.0, row_min, false, pad_x, pad_y, lh);
    let show = |k: &str| tpl.get(k).and_then(|x| x.as_bool()).unwrap_or(true);
    if show("show_spare") && col_ws.len() >= 4 {
        let w3: f64 = col_ws.iter().take(3).sum();
        let rest: f64 = col_ws.iter().skip(3).sum();
        let spare = s(n, "spare_note");
        let spare = if spare.is_empty() { "/".to_string() } else { spare };
        y = pdf_table_pad(&mut pages, &geom, f, y, &[w3, rest], None,
                      &[vec![("备品说明：".into(), false), (spare, false)]],
                      10.0, 20.0, false, pad_x, pad_y, lh);
    }
    // 文件确认部门固定格式两行（跨列宽度以 Excel 原表为准，同预览/Excel）
    if col_ws.len() >= 2 {
        let ws = dept_confirm_widths(&col_ws);
        y = pdf_table_pad(&mut pages, &geom, f, y, &ws, None, &[
            vec![("文件确认部门：".into(), true), ("技术部：".into(), false),
                 ("生产部：".into(), false), ("采购部：".into(), false),
                 ("品质部：".into(), false), ("财务部：".into(), false)],
            vec![("".into(), true), ("日期：".into(), false), ("日期：".into(), false),
                 ("日期：".into(), false), ("日期：".into(), false),
                 ("日期".into(), false)],
        ], 10.0, 25.5, false, pad_x, pad_y, lh);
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
            y = pdf_ensure(&mut pages, &geom, y, 18.0);
            let page = pages.last_mut().unwrap();
            pdf_text(page, geom.left, y + 12.0, 10.0, false, &wl);
            y += 18.0;
        }
    }
    // 审核/制表签名图片（与预览/Excel 同尺寸）；无图回退姓名
    let mut sig_images: Vec<PdfImage> = Vec::new();
    if show("show_sign") {
        let auditor_sig = signature_image(raw, &s(n, "auditor"));
        let maker_sig = signature_image(raw, &s(n, "maker"));
        let has_sig = auditor_sig.is_some() || maker_sig.is_some();
        y = pdf_ensure(&mut pages, &geom, y, if has_sig { 38.0 } else { 30.0 });
        y += 8.0;
        let label_w = text_width(f, "审核：", 10.0);
        for (sig, x, label, name) in [
            (auditor_sig, geom.left + 40.0, "审核：", s(n, "auditor")),
            (maker_sig, geom.left + geom.content_w() / 2.0, "制表：", s(n, "maker")),
        ] {
            let page = pages.last_mut().unwrap();
            match sig {
                Some(sig) => {
                    pdf_text(page, x, y + 18.0, 10.0, false, label);
                    let (sw, sh_pt) = sig_display_pt(sig.w, sig.h);
                    page.ops.push(PdfOp::Image {
                        x: x + label_w + 4.0, y: y + 2.0, w: sw, h: sh_pt,
                        idx: sig_images.len(),
                    });
                    sig_images.push(sig.pdf);
                }
                None => {
                    pdf_text(page, x, y + 12.0, 10.0, false,
                             &format!("{label}{name}"));
                }
            }
        }
        y += if has_sig { 30.0 } else { 24.0 };
    }
    // 针式纸一单一张：内容超一页时整单等比缩到一页（同 Excel fit 宽高），
    // 页脚在缩放后按原尺寸贴内容区底边。
    if s(&tpl, "page_size").starts_with("针式") && pages.len() > 1 {
        let content_h = (geom.bottom - geom.top).max(40.0);
        let total_h = (pages.len() - 1) as f64 * content_h + (y - geom.top);
        // 预留页脚高，缩放后页脚仍在同一页
        let scale = ((content_h - 24.0).max(40.0) / total_h).min(1.0);
        let mut merged = geom.new_page();
        for (pi, page) in pages.iter().enumerate() {
            let y_off = pi as f64 * content_h;
            for op in &page.ops {
                let tx = |x: f64| geom.left + (x - geom.left) * scale;
                let ty = |yy: f64| geom.top + (yy + y_off - geom.top) * scale;
                merged.ops.push(match op {
                    PdfOp::Text { x, y, size, bold, text } => PdfOp::Text {
                        x: tx(*x), y: ty(*y), size: size * scale,
                        bold: *bold, text: text.clone(),
                    },
                    PdfOp::Line { x1, y1, x2, y2, w } => PdfOp::Line {
                        x1: tx(*x1), y1: ty(*y1), x2: tx(*x2), y2: ty(*y2),
                        w: w * scale,
                    },
                    PdfOp::Rect { x, y, w, h, fill } => PdfOp::Rect {
                        x: tx(*x), y: ty(*y), w: w * scale, h: h * scale,
                        fill: *fill,
                    },
                    PdfOp::Image { x, y, w, h, idx } => PdfOp::Image {
                        x: tx(*x), y: ty(*y), w: w * scale, h: h * scale,
                        idx: *idx,
                    },
                });
            }
        }
        pages = vec![merged];
        y = geom.top + total_h * scale;
    }
    pdf_footer(&mut pages, &geom, f, y, 10.0, &s(&tpl, "company"),
               &format!("表单编号：{}", s(&tpl, "form_no")));
    pdf_serialize(&pages, f, &sig_images)
}
/// BOM PDF：母版标题18/右上8/正文10，页脚第x页/共y页+表单编号，页面照模板。
/// logo 运行时读 exe/db 同目录 logo.png（自写 PNG 解码嵌 Image XObject +
/// alpha SMask，左上同 Excel A1:B3 区）；无 logo/解码失败回退文字抬头。
pub(crate) fn build_bom_pdf(raw: &HashMap<String, Vec<Value>>, bom: &Value) -> Vec<u8> {
    let logo = read_logo_png();
    build_bom_pdf_with_logo(raw, bom, logo.as_deref())
}
fn build_bom_pdf_with_logo(raw: &HashMap<String, Vec<Value>>, bom: &Value,
                           logo_png: Option<&[u8]>) -> Vec<u8> {
    build_bom_pdf_tpl(raw, bom, logo_png, &template_of(raw, "bom"))
}
fn build_bom_pdf_tpl(raw: &HashMap<String, Vec<Value>>, bom: &Value,
                     logo_png: Option<&[u8]>, tpl_in: &Value) -> Vec<u8> {
    let logo_img = logo_png.and_then(decode_png);
    let tpl = tpl_in.clone();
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
        if let Some(img) = &logo_img {
            // 左上 logo：高 30pt 按原图比例，宽封顶内容宽 34%（窄纸不压标题）
            let aspect = img.w as f64 / img.h.max(1) as f64;
            let mut lh = 30.0;
            let mut lw = lh * aspect;
            let max_w = geom.content_w() * 0.34;
            if lw > max_w {
                lw = max_w;
                lh = lw / aspect;
            }
            page.ops.push(PdfOp::Image {
                x: geom.left, y: y + (36.0 - lh) / 2.0, w: lw, h: lh, idx: 0,
            });
        } else {
            // 无 logo 回退模板公司抬头（同预览/Excel），长抬头换行
            for (i, line) in wrap_text(f, &s(&tpl, "company"),
                                       geom.content_w() * 0.32, 15.0)
                .iter().enumerate() {
                pdf_text(page, geom.left, y + 16.0 + i as f64 * 18.0,
                         15.0, true, line);
            }
        }
        for (i, line) in wrap_text(f, &s(&tpl, "title"),
                                   geom.content_w() * 0.40, 18.0)
            .iter().enumerate() {
            pdf_text_center(page, f, (geom.left + geom.right) / 2.0,
                            y + 22.0 + i as f64 * 22.0, 18.0, true, line);
        }
        let date = s(bom, "created_at").chars().take(10).collect::<String>()
            .replace('-', "/");
        let mut ry = y + 10.0;
        for line in [
            format!("文件编号 ：{}", s(bom, "item_code")),
            format!("版本：{:.1}", fnum(bom, "version")),
            format!("制定日期：{date}"),
        ] {
            for wl in wrap_text(f, &line, geom.content_w() * 0.30, 8.0) {
                pdf_text_right(page, f, geom.right, ry, 8.0, true, &wl);
                ry += 11.0;
            }
        }
        page.ops.push(PdfOp::Line {
            x1: geom.left, y1: y + 38.0, x2: geom.right, y2: y + 38.0, w: 1.2,
        });
    }
    y += 46.0;
    {
        // 信息栏三段各自换行增高，长客户/产品名不与相邻段重叠
        let cw = geom.content_w();
        let segs = [
            (0.0, 0.38, format!("客户名称：{}", s(bom, "customer"))),
            (0.38, 0.24, format!("产品编码：{}", s(bom, "item_code"))),
            (0.62, 0.38, format!("产品名称：{prod_name}")),
        ];
        let mut max_lines = 1usize;
        let page = pages.last_mut().unwrap();
        for (fx, fw, text) in &segs {
            let lines = wrap_text(f, text, cw * fw - 6.0, 10.0);
            max_lines = max_lines.max(lines.len());
            for (i, line) in lines.iter().enumerate() {
                pdf_text(page, geom.left + cw * fx, y + 10.0 + i as f64 * 14.0,
                         10.0, true, line);
            }
        }
        y += 10.0 + max_lines as f64 * 14.0;
    }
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
    let row_min = tpl_row_min_px(&tpl, 26.0) * 0.75;
    // 页脚预留在内容区内：表格底边上收 16pt，页脚不落下边距被裁
    let mut tgeom = PageGeom {
        w: geom.w, h: geom.h, left: geom.left, right: geom.right,
        top: geom.top, bottom: geom.bottom - 16.0,
        margin_b_pt: geom.margin_b_pt,
    };
    if tgeom.bottom < tgeom.top + 60.0 {
        tgeom.bottom = geom.bottom;
    }
    y = pdf_table_pad(&mut pages, &tgeom, f, y, &col_ws, Some(&heads), &rows,
                  10.0, row_min, true,
                  tpl_pad_x(&tpl) * 0.75,
                  tpl_pad_y(&tpl) * 0.75,
                  tpl_param(&tpl, "line_height", 1.5, 1.0, 3.0));
    if tpl.get("show_sign").and_then(|x| x.as_bool()).unwrap_or(true) {
        y = pdf_ensure(&mut pages, &tgeom, y, 44.0);
        let page = pages.last_mut().unwrap();
        let cw = geom.content_w();
        pdf_text(page, geom.left, y + 26.0, 10.0, false, "编制：");
        pdf_text_center(page, f, geom.left + cw / 2.0, y + 26.0, 10.0, false, "审核：");
        pdf_text_center(page, f, geom.left + cw * 0.82, y + 26.0, 10.0, false, "批准：");
    }
    let total = pages.len();
    for (i, page) in pages.iter_mut().enumerate() {
        // 页脚贴内容区底边内侧（下边距为 0 也不落纸边被裁）
        let foot_y = (geom.bottom - 4.0).min(geom.h - 6.0);
        pdf_text_center(page, f, (geom.left + geom.right) / 2.0,
                        foot_y, 9.0, false,
                        &format!("第 {} 页 / 共 {} 页", i + 1, total));
        pdf_text_right(page, f, geom.right, foot_y, 9.0, false,
                       &format!("表单编号：{}", s(&tpl, "form_no")));
    }
    pdf_serialize(&pages, f, &logo_img.into_iter().collect::<Vec<_>>())
}

// ---------- 启动：预置补齐 + 重置登录密码 flag（Go Store.load） ----------
pub(crate) fn startup_prepare(data: Data) -> (Data, String) {
    if !data.error.is_empty() {
        return (data, String::new());
    }
    let flag = db_path().with_file_name("重置登录密码.flag");
    let flag_pending = flag.exists();
    let (seed, seed_err) = match read_db_raw(&seed_db_path()) {
        Ok(s) => (s, String::new()),
        Err(e) => (None, e),
    };
    let mut raw = data.raw.clone();
    let mut counters = data.counters.clone();
    let mut changed = false;
    let mut notes: Vec<String> = Vec::new();
    if !seed_err.is_empty() {
        // 种子损坏明确提示，绝不拿坏种子补齐/覆盖当前数据
        notes.push(format!("{seed_err}；预置补齐已跳过，当前数据未改动"));
    }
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
        return (data, notes.join("；"));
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

/// 工单搜索文本：工单号/产品编码/名称/状态/通知单号/仓库（不限 50 张）。
pub(crate) fn wo_search_text(raw: &HashMap<String, Vec<Value>>, w: &Value) -> String {
    let prod_name = find_in(raw, "items", "code", &s(w, "production_item"))
        .map(|v| s(v, "name")).unwrap_or_default();
    format!("{} {} {} {} {} {} {} {}",
        s(w, "id"), s(w, "production_item"), prod_name,
        s(w, "status"), status_cn(&s(w, "status")),
        s(w, "notice_id"), s(w, "wip_warehouse"), s(w, "fg_warehouse"))
        .to_lowercase()
}
/// 库存单据搜索文本：单号/类型/日期/状态/工单号/备注/明细物料/批次/仓库。
pub(crate) fn se_search_text(raw: &HashMap<String, Vec<Value>>, e: &Value) -> String {
    let mut hay = format!("{} {} {} {} {} {} {}",
        s(e, "id"), s(e, "purpose"), purpose_cn(&s(e, "purpose")),
        s(e, "posting_date"), status_cn(&s(e, "status")),
        s(e, "work_order_id"), s(e, "remarks"));
    if let Some(details) = e.get("details").and_then(|d| d.as_array()) {
        for d in details {
            let name = find_in(raw, "items", "code", &s(d, "item_code"))
                .map(|v| s(v, "name")).unwrap_or_default();
            hay.push_str(&format!(" {} {} {} {} {}",
                s(d, "item_code"), name, s(d, "batch_no"),
                s(d, "source_warehouse"), s(d, "target_warehouse")));
        }
    }
    hay.to_lowercase()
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
    pub(crate) fn write_export_guarded(&mut self, name: &str, data: &[u8]) -> Result<PathBuf, String> {
        let path = export_file_path(name);
        if path.exists() && self.pending_export != name {
            self.pending_export = name.to_string();
            return Err(format!("导出文件 {} 已存在，未覆盖；确认覆盖请再点一次同一导出按钮", path.display()));
        }
        self.pending_export.clear();
        write_export_file(name, data)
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
        match self.write_export_guarded(&name, &data) {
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
        match self.write_export_guarded(&name, &data) {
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
    /// 导出选中工单（实际单据按工单模板出纸，非样张第一张）。
    pub(crate) fn export_work_order(&mut self, id: &str, pdf: bool) {
        if !self.perm_ok("export", "导出") { return; }
        let Some(w) = find_in(&self.data.raw, "work_orders", "id", id).cloned()
        else {
            self.notice = format!("工单 {id} 不存在");
            return;
        };
        let tpl = template_of(&self.data.raw, "workorder");
        let rows = generic_rows_of("workorder", &w);
        let (name, data) = if pdf {
            (format!("WorkOrder_{id}.pdf"),
             build_generic_pdf_obj(&self.data.raw, &tpl, &w, &rows))
        } else {
            (format!("WorkOrder_{id}.xlsx"),
             build_generic_xlsx_obj(&self.data.raw, &tpl, &w, &rows))
        };
        match self.write_export_guarded(&name, &data) {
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
    /// 导出选中库存单据（实际单据按库存单据模板出纸，非样张第一张）。
    pub(crate) fn export_stock_entry(&mut self, id: &str, pdf: bool) {
        if !self.perm_ok("export", "导出") { return; }
        let Some(e) = find_in(&self.data.raw, "stock_entries", "id", id).cloned()
        else {
            self.notice = format!("库存单据 {id} 不存在");
            return;
        };
        let tpl = template_of(&self.data.raw, "stockentry");
        let rows = generic_rows_of("stockentry", &e);
        let (name, data) = if pdf {
            (format!("StockEntry_{id}.pdf"),
             build_generic_pdf_obj(&self.data.raw, &tpl, &e, &rows))
        } else {
            (format!("StockEntry_{id}.xlsx"),
             build_generic_xlsx_obj(&self.data.raw, &tpl, &e, &rows))
        };
        match self.write_export_guarded(&name, &data) {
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
    /// 工单独立页（v0.10.0）：上栏全部工单搜索清单（不限 50 张、虚拟滚动），
    /// 下栏选中工单实际纸面 + 详情/领料/完工 + 导出；无通知单也能进。
    pub(crate) fn render_work_orders(&mut self, cx: &mut Context<Self>)
        -> gpui::AnyElement {
        let q = self.search.trim().to_lowercase();
        let mut wos: Vec<Value> = rows_of(&self.data.raw, "work_orders").to_vec();
        wos.reverse();
        let total_count = wos.len();
        let rows: Vec<Value> = wos.iter()
            .filter(|w| q.is_empty()
                || wo_search_text(&self.data.raw, w).contains(&q))
            .cloned().collect();
        if !rows.iter().any(|w| s(w, "id") == self.wo_sel) {
            self.wo_sel = rows.first().map(|w| s(w, "id")).unwrap_or_default();
        }
        let sel = self.wo_sel.clone();
        let current = rows.iter().find(|w| s(w, "id") == sel).cloned();
        let allowed = self.has_perm("workorders");
        let btn_bg = if allowed { 0x0f766e } else { 0xb9c6d8 };
        let mut root = div().flex().flex_col().gap_3().size_full()
            .child(div().flex().items_center().gap_3()
                .child(div().text_xl().font_weight(gpui::FontWeight::BOLD)
                    .child("工单"))
                .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(format!(
                    "{total_count} 张 · 上栏清单点行看下栏纸面；无通知单也可独立新建、领料、完工")))
                .child(self.bom_btn("wo-new".into(), "＋ 独立新建工单".into(),
                    btn_bg, 0xffffff)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_wo_new();
                        window.focus(&this.focus, cx);
                        cx.notify();
                    }))));
        if !self.notice.is_empty() {
            root = root.child(div().text_sm().text_color(rgb(0x166534))
                .child(self.notice.clone()));
        }
        root = root.child(self.input_box(Field::Search, "搜索",
            &self.search.clone(),
            "搜索工单号 / 产品编码 / 产品名称 / 状态 / 通知单号 / 仓库", cx));
        let cols: Vec<(&str, f32)> = vec![
            ("#", 44.), ("工单号", 190.), ("产品编码", 160.), ("产品名称", 260.),
            ("计划", 90.), ("已完工", 90.), ("状态", 90.), ("通知单号", 180.),
            ("仓库", 140.),
        ];
        let cell = |text: String, w: f32| div().w(px(w)).flex_none().pr_2()
            .whitespace_nowrap().overflow_hidden().text_ellipsis().child(text);
        let rows_data: Vec<Vec<String>> = rows.iter().enumerate().map(|(i, w)| {
            vec![
                format!("{}", i + 1), s(w, "id"), s(w, "production_item"),
                self.item_of(&s(w, "production_item"))
                    .map(|v| s(&v, "name")).unwrap_or_default(),
                fmt_qty(fnum(w, "qty")), fmt_qty(fnum(w, "produced_qty")),
                status_cn(&s(w, "status")),
                if s(w, "notice_id").is_empty() {
                    "—（独立工单）".into()
                } else {
                    s(w, "notice_id")
                },
                s(w, "wip_warehouse"),
            ]
        }).collect();
        let ids: Vec<String> = rows.iter().map(|w| s(w, "id")).collect();
        let rows_rc = Rc::new(rows_data);
        let ids_rc = Rc::new(ids);
        let total = rows_rc.len();
        let entity: Entity<Self> = cx.entity();
        root = root.child(
            div().flex().flex_col().rounded_lg().bg(rgb(0xffffff)).border_1()
                .border_color(rgb(0xe2e8f2)).p_3().gap_2()
                .child(div().flex().px_3().py_2().rounded_md().bg(rgb(0xe8eef7))
                    .text_sm().font_weight(gpui::FontWeight::BOLD).overflow_hidden()
                    .children(cols.iter().map(|(name, w)| cell(name.to_string(), *w))))
                .child(uniform_list("wo-list", total, move |range, _window, _cx| {
                    range.map(|r| {
                        let row = &rows_rc[r];
                        let id = ids_rc[r].clone();
                        let entity = entity.clone();
                        div().id(SharedString::from(format!("wo-row-{r}")))
                            .flex().items_center().px_3().h(px(32.)).overflow_hidden()
                            .border_b_1().border_color(rgb(0xeef2f7)).cursor_pointer()
                            .bg(if id == sel { rgb(0xeaf2fc) }
                                else if r % 2 == 0 { rgb(0xffffff) }
                                else { rgb(0xf7fafc) })
                            .text_sm()
                            .on_click(move |_, window, cx| {
                                let id = id.clone();
                                entity.update(cx, |this, cx| {
                                    this.wo_sel = id;
                                    cx.notify();
                                });
                                window.refresh();
                            })
                            .children(row.iter().zip(cols.iter())
                                .map(|(text, (_, w))| cell(text.clone(), *w)))
                    }).collect()
                }).h(px(150.))));
        match current {
            None => {
                root = root.child(div().rounded_lg().bg(rgb(0xffffff)).border_1()
                    .border_color(rgb(0xe2e8f2)).p_6().flex().justify_center()
                    .child(div().text_color(rgb(0x5b6b7f)).child(
                        if total_count == 0 {
                            "暂无工单，点「独立新建工单」直接开工单（不需要先建生产通知单）"
                        } else {
                            "没有符合搜索的工单，换个关键词试试"
                        })));
            }
            Some(w) => {
                let id = s(&w, "id");
                let mut bar = div().flex().items_center().gap_2().flex_wrap()
                    .child(div().font_weight(gpui::FontWeight::BOLD).child(id.clone()))
                    .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(format!(
                        "{} · 计划 {} · 已完工 {} · {}",
                        self.item_of(&s(&w, "production_item"))
                            .map(|v| s(&v, "name")).unwrap_or_default(),
                        fmt_qty(fnum(&w, "qty")),
                        fmt_qty(fnum(&w, "produced_qty")),
                        status_cn(&s(&w, "status")))));
                let id_detail = id.clone();
                bar = bar.child(self.bom_btn("wo-detail".into(),
                    "详情/领料/完工".into(), 0x2563eb, 0xffffff)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_wo_detail(&id_detail);
                        window.focus(&this.focus, cx);
                        cx.notify();
                    })));
                let id_xlsx = id.clone();
                bar = bar.child(self.bom_btn("wo-export-xlsx".into(),
                    "导出选中 Excel".into(), 0xe8eef7, 0x17233a)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.export_work_order(&id_xlsx, false);
                        cx.notify();
                    })));
                let id_pdf = id.clone();
                bar = bar.child(self.bom_btn("wo-export-pdf".into(),
                    "导出选中 PDF".into(), 0xe8eef7, 0x17233a)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.export_work_order(&id_pdf, true);
                        cx.notify();
                    })));
                let tpl = template_of(&self.data.raw, "workorder");
                let paper_rows = generic_rows_of("workorder", &w);
                root = root.child(div().flex().flex_col().gap_2().flex_1()
                    .overflow_hidden()
                    .child(bar)
                    .child(div().id("wo-lower").flex_1().overflow_y_scroll()
                        .flex().flex_col().gap_3()
                        .child(self.paper_zoom_bar(cx))
                        .child(div().id("wo-paper-wrap").bg(rgb(0xe8edf2))
                            .rounded_lg().p_4().overflow_x_scroll()
                            .child(self.render_generic_paper_obj(
                                &tpl, &w, &paper_rows, false)))));
            }
        }
        root.into_any_element()
    }
    /// 库存单据页（v0.10.0 上下两栏）：上栏全部单据搜索清单（虚拟滚动），
    /// 下栏选中单据实际纸面 + 明细/冲销 + 导出；入库/出库/调拨新建保留。
    pub(crate) fn render_stock_entries(&mut self, cx: &mut Context<Self>)
        -> gpui::AnyElement {
        let q = self.search.trim().to_lowercase();
        let mut entries: Vec<Value> =
            rows_of(&self.data.raw, "stock_entries").to_vec();
        entries.reverse();
        let total_count = entries.len();
        let rows: Vec<Value> = entries.iter()
            .filter(|e| q.is_empty()
                || se_search_text(&self.data.raw, e).contains(&q))
            .cloned().collect();
        if !rows.iter().any(|e| s(e, "id") == self.se_sel) {
            self.se_sel = rows.first().map(|e| s(e, "id")).unwrap_or_default();
        }
        let sel = self.se_sel.clone();
        let current = rows.iter().find(|e| s(e, "id") == sel).cloned();
        let allowed = self.has_perm("stockentries");
        let mut head = div().flex().items_center().gap_3()
            .child(div().text_xl().font_weight(gpui::FontWeight::BOLD)
                .child("库存单据"))
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(format!(
                "{total_count} 张 · 上栏清单点行看下栏纸面，明细/冲销在下栏工具条")));
        for (purpose, label, color) in [
            ("Material Receipt", "＋ 入库", 0x2563ebu32),
            ("Material Issue", "＋ 出库", 0x0f766e),
            ("Material Transfer", "＋ 调拨", 0x475569),
        ] {
            head = head.child(self.bom_btn(format!("se-new-{purpose}"),
                label.into(), if allowed { color } else { 0xb9c6d8 }, 0xffffff)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_se_form(purpose);
                    window.focus(&this.focus, cx);
                    cx.notify();
                })));
        }
        let mut root = div().flex().flex_col().gap_3().size_full().child(head);
        if !self.notice.is_empty() {
            root = root.child(div().text_sm().text_color(rgb(0x166534))
                .child(self.notice.clone()));
        }
        root = root.child(self.input_box(Field::Search, "搜索",
            &self.search.clone(),
            "搜索单号 / 类型 / 日期 / 状态 / 工单号 / 备注 / 物料 / 批次 / 仓库", cx));
        let cols: Vec<(&str, f32)> = vec![
            ("#", 44.), ("单号", 210.), ("类型", 110.), ("日期", 110.),
            ("状态", 90.), ("明细行", 80.), ("工单", 190.), ("备注", 260.),
        ];
        let cell = |text: String, w: f32| div().w(px(w)).flex_none().pr_2()
            .whitespace_nowrap().overflow_hidden().text_ellipsis().child(text);
        let rows_data: Vec<Vec<String>> = rows.iter().enumerate().map(|(i, e)| {
            vec![
                format!("{}", i + 1), s(e, "id"),
                purpose_cn(&s(e, "purpose")), s(e, "posting_date"),
                status_cn(&s(e, "status")),
                e.get("details").and_then(|d| d.as_array())
                    .map(|a| a.len().to_string()).unwrap_or_default(),
                s(e, "work_order_id"), s(e, "remarks"),
            ]
        }).collect();
        let ids: Vec<String> = rows.iter().map(|e| s(e, "id")).collect();
        let rows_rc = Rc::new(rows_data);
        let ids_rc = Rc::new(ids);
        let total = rows_rc.len();
        let entity: Entity<Self> = cx.entity();
        root = root.child(
            div().flex().flex_col().rounded_lg().bg(rgb(0xffffff)).border_1()
                .border_color(rgb(0xe2e8f2)).p_3().gap_2()
                .child(div().flex().px_3().py_2().rounded_md().bg(rgb(0xe8eef7))
                    .text_sm().font_weight(gpui::FontWeight::BOLD).overflow_hidden()
                    .children(cols.iter().map(|(name, w)| cell(name.to_string(), *w))))
                .child(uniform_list("se-list", total, move |range, _window, _cx| {
                    range.map(|r| {
                        let row = &rows_rc[r];
                        let id = ids_rc[r].clone();
                        let entity = entity.clone();
                        div().id(SharedString::from(format!("se-row-{r}")))
                            .flex().items_center().px_3().h(px(32.)).overflow_hidden()
                            .border_b_1().border_color(rgb(0xeef2f7)).cursor_pointer()
                            .bg(if id == sel { rgb(0xeaf2fc) }
                                else if r % 2 == 0 { rgb(0xffffff) }
                                else { rgb(0xf7fafc) })
                            .text_sm()
                            .on_click(move |_, window, cx| {
                                let id = id.clone();
                                entity.update(cx, |this, cx| {
                                    this.se_sel = id;
                                    cx.notify();
                                });
                                window.refresh();
                            })
                            .children(row.iter().zip(cols.iter())
                                .map(|(text, (_, w))| cell(text.clone(), *w)))
                    }).collect()
                }).h(px(150.))));
        match current {
            None => {
                root = root.child(div().rounded_lg().bg(rgb(0xffffff)).border_1()
                    .border_color(rgb(0xe2e8f2)).p_6().flex().justify_center()
                    .child(div().text_color(rgb(0x5b6b7f)).child(
                        if total_count == 0 {
                            "暂无库存单据，点上方「入库 / 出库 / 调拨」新建"
                        } else {
                            "没有符合搜索的库存单据，换个关键词试试"
                        })));
            }
            Some(e) => {
                let id = s(&e, "id");
                let mut bar = div().flex().items_center().gap_2().flex_wrap()
                    .child(div().font_weight(gpui::FontWeight::BOLD).child(id.clone()))
                    .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(format!(
                        "{} · {} · {}",
                        purpose_cn(&s(&e, "purpose")), s(&e, "posting_date"),
                        status_cn(&s(&e, "status")))));
                let id_detail = id.clone();
                bar = bar.child(self.bom_btn("se-detail".into(),
                    "明细/冲销".into(), 0x2563eb, 0xffffff)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.se_detail = Some(id_detail.clone());
                        this.se_confirm_reverse = false;
                        this.focus_field = Field::Dead;
                        this.marked_range = None;
                        window.focus(&this.focus, cx);
                        cx.notify();
                    })));
                let id_xlsx = id.clone();
                bar = bar.child(self.bom_btn("se-export-xlsx".into(),
                    "导出选中 Excel".into(), 0xe8eef7, 0x17233a)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.export_stock_entry(&id_xlsx, false);
                        cx.notify();
                    })));
                let id_pdf = id.clone();
                bar = bar.child(self.bom_btn("se-export-pdf".into(),
                    "导出选中 PDF".into(), 0xe8eef7, 0x17233a)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.export_stock_entry(&id_pdf, true);
                        cx.notify();
                    })));
                let tpl = template_of(&self.data.raw, "stockentry");
                let paper_rows = generic_rows_of("stockentry", &e);
                root = root.child(div().flex().flex_col().gap_2().flex_1()
                    .overflow_hidden()
                    .child(bar)
                    .child(div().id("se-lower").flex_1().overflow_y_scroll()
                        .flex().flex_col().gap_3()
                        .child(self.paper_zoom_bar(cx))
                        .child(div().id("se-paper-wrap").bg(rgb(0xe8edf2))
                            .rounded_lg().p_4().overflow_x_scroll()
                            .child(self.render_generic_paper_obj(
                                &tpl, &e, &paper_rows, false)))));
            }
        }
        root.into_any_element()
    }
    pub(crate) fn export_module_xlsx(&mut self) { self.export_module_xlsx_mode(false); }
    pub(crate) fn export_selected_xlsx(&mut self) { self.export_module_xlsx_mode(true); }
    fn export_module_xlsx_mode(&mut self, selected_only: bool) {
        if !self.perm_ok("export", "导出") { return; }
        let Some(module) = self.current_module().cloned() else { return };
        let heads: Vec<String> = module.cols.iter().map(|(n, _)| n.to_string()).collect();
        let widths: Vec<f64> = module.cols.iter().map(|(_, w)| (*w as f64 / 7.0).max(10.0)).collect();
        let sel_prefix = format!("{}|{}|{}|", self.nav, self.basic_tab, self.equip_tab);
        let (rows, scope): (Vec<Vec<String>>, &str) = if selected_only {
            let keys: Vec<String> = self.selected_keys.iter()
                .filter(|k| k.starts_with(&sel_prefix))
                .map(|k| k[sel_prefix.len()..].to_string()).collect();
            if keys.is_empty() { self.notice = "尚未勾选记录，请先勾选要导出的行".into(); return; }
            (module.rows.iter().filter(|r| keys.contains(&r.key)).map(|r| r.cells.clone()).collect(), "选中")
        } else if self.nav == 9 {
            // 台账 Excel 全量（页面只显示最近500条，导出不受页面限制；搜索筛选不影响全量口径并在按钮明示）
            let rows = rows_of(&self.data.raw, "ledger").iter().rev().map(|v| {
                let name = find_in(&self.data.raw, "items", "code", &s(v, "item_code"))
                    .map(|x| s(x, "name")).unwrap_or_default();
                vec![s(v, "posting_time"), s(v, "item_code"), name, s(v, "warehouse"),
                     s(v, "batch_no"), qty(v, "actual_qty"), qty(v, "qty_after_transaction"), s(v, "voucher_no")]
            }).collect();
            (rows, "全部")
        } else {
            (self.filtered.iter().filter_map(|i| module.rows.get(*i)).map(|r| r.cells.clone()).collect(), "筛选")
        };
        let bytes = build_list_xlsx(module.title, &heads, &widths, &rows);
        let name = format!("{}_{}.xlsx", module.title.replace(['/', ' '], "_"), scope);
        match self.write_export_guarded(&name, &bytes) {
            Ok(path) => self.notice = format!("已导出{} Excel 到 {}（{} 行）", scope, path.display(), rows.len()),
            Err(e) => self.notice = e,
        }
    }
    pub(crate) fn export_csv_file(&mut self, kind: &str) {
        if !self.perm_ok("export", "导出") { return; }
        let data = export_csv(&self.data.raw, kind);
        match self.write_export_guarded(kind, data.as_bytes()) {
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
        let name = format!("qd_erp_backup_v{}_{stamp}.json", env!("CARGO_PKG_VERSION"));
        match self.write_export_guarded(&name, text.as_bytes()) {
            Ok(path) => self.notice = format!(
                "备份 v{} 已保存到 {}（不含登录密码哈希，恢复后强制设管理员密码、原会话失效）", env!("CARGO_PKG_VERSION"), path.display()),
            Err(e) => self.notice = e,
        }
    }
    fn do_restore(&mut self) {
        if !self.perm_ok("model", "模型与设置") { return; }
        let Some(text) = self.read_path_file() else { return };
        match restore_backup(&text) {
            Ok((raw, counters, company)) => {
                if let Err(e) = snapshot_before_destructive("restore") {
                    self.notice = e; self.settings_confirm.clear(); return;
                }
                match self.persist_company(raw, counters, &company) {
                    Ok(_) => self.invalidate_session_for_admin_setup(
                        "备份已恢复（操作前快照已留 backup/pre_restore_*.db）；原会话已失效，请设置管理员密码后进入"),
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
        let seed = match read_db_raw(&seed_db_path()) {
            Ok(s) => s,
            Err(e) => {
                self.notice = format!("{e}；已取消清空，当前数据未改动");
                self.settings_confirm.clear();
                return;
            }
        };
        let seed_raw = seed.as_ref().map(|(r, _, _)| r);
        let (raw, counters) = cleared_state(&self.data.raw, seed_raw);
        let company = self.data.company.clone();
        if let Err(e) = snapshot_before_destructive("clear") {
            self.notice = e; self.settings_confirm.clear(); return;
        }
        match self.persist_company(raw, counters, &company) {
            Ok(_) => self.invalidate_session_for_admin_setup(if seed_raw.is_some() {
                "已清空（操作前快照已留 backup/pre_clear_*.db；保留默认仓库/模板/种子设备，预置物料与签名人员下次启动自动补回）；请设置管理员密码后进入"
            } else {
                "已清空（操作前快照已留；保留默认仓库/模板与现有设备，预置物料与签名人员下次启动自动补回）；请设置管理员密码后进入"
            }),
            Err(e) if e != "EXTERNAL_CHANGED" =>
                self.notice = format!("清空保存失败：{e}"),
            _ => {}
        }
        self.settings_confirm.clear();
    }
    fn do_demo(&mut self) {
        if !self.perm_ok("model", "模型与设置") { return; }
        match read_db_raw(&seed_db_path()) {
            Err(e) => self.notice = format!(
                "{e}；恢复演示已取消，当前数据未被覆盖"),
            Ok(Some((raw, counters, company))) => {
                let company = if company.is_empty() {
                    "东莞市荃鼎医疗用品有限公司".to_string()
                } else { company };
                if let Err(e) = snapshot_before_destructive("demo") {
                    self.notice = e; self.settings_confirm.clear(); return;
                }
                match self.persist_company(raw, counters, &company) {
                    Ok(_) => self.invalidate_session_for_admin_setup(
                        "演示数据（种子库）已恢复（操作前快照已留 backup/pre_demo_*.db）；原会话已失效，请设置管理员密码后进入"),
                    Err(e) if e != "EXTERNAL_CHANGED" =>
                        self.notice = format!("恢复演示保存失败：{e}"),
                    _ => {}
                }
            }
            Ok(None) => self.notice = format!(
                "未找到种子库 {}，无法恢复演示数据（交付 zip 内附 qd_erp_seed.db，请与 exe 同目录）",
                seed_db_path().display()),
        }
        self.settings_confirm.clear();
    }
    fn do_import_items(&mut self) {
        if !self.perm_ok("model", "模型与设置（导入）") { return; }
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
        if !self.perm_ok("model", "模型与设置（导入）") { return; }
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
    pub(crate) fn render_dashboard(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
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
                .child(div().child(format!("{code} {name} 预计可用 {} {uom}（已扣预留），最低 {}",
                                           fmt_qty(*q), fmt_qty(*min)))));
        }
        if alerts.low.len() > 30 {
            todo = todo.child(div().text_sm().text_color(rgb(0x92400e)).child(format!(
                "低库存另有 {} 条未显示（共 {} 条），请到库存结存查看预计可用", alerts.low.len() - 30, alerts.low.len())));
        }
        for (code, name, batch, wh, q, expiry, expired) in alerts.expiring.iter().take(30) {
            todo = todo.child(div().flex().items_center().gap_2().text_sm()
                .child(pill(if *expired { "已过期" } else { "临期" }, *expired))
                .child(div().child(format!(
                    "{code} {name} 批次 {batch}（{wh}）{}，到期 {expiry}",
                    fmt_qty(*q)))));
        }
        if alerts.expiring.len() > 30 {
            todo = todo.child(div().text_sm().text_color(rgb(0x92400e)).child(format!(
                "临期/过期批次另有 {} 条未显示（共 {} 条）", alerts.expiring.len() - 30, alerts.expiring.len())));
        }
        for (code, name, kind, date, expired) in alerts.equip.iter().take(30) {
            todo = todo.child(div().flex().items_center().gap_2().text_sm()
                .child(pill(if *expired { "已过期" } else { "临期" }, *expired))
                .child(div().child(format!("设备 {code} {name} {kind}到期 {date}"))));
        }
        if alerts.equip.len() > 30 {
            todo = todo.child(div().text_sm().text_color(rgb(0x92400e)).child(format!(
                "设备到期另有 {} 项未显示（共 {} 项），请到设备管理查看", alerts.equip.len() - 30, alerts.equip.len())));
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
            .child(div().flex().items_center().gap_3()
                .child(div().text_xl().font_weight(gpui::FontWeight::BOLD).child("仪表台"))
                .when(self.has_perm("stockentries"), |d| d.child(
                    self.bom_btn("dash-new-se".into(), "＋库存单据".into(), 0x2563eb, 0xffffff)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.nav = NAV_SE; this.open_se_form("Material Receipt");
                            window.focus(&this.focus, cx); cx.notify();
                        }))))
                .when(self.has_perm("workorders"), |d| d.child(
                    self.bom_btn("dash-new-notice".into(), "＋新建生产通知单".into(), 0x0f766e, 0xffffff)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.nav = 5; this.open_notice_new();
                            window.focus(&this.focus, cx); cx.notify();
                        }))))
                .when(self.has_perm("items"), |d| d.child(
                    self.bom_btn("dash-new-item".into(), "＋新建物料".into(), 0xe8eef7, 0x17233a)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.nav = 1; this.refilter(); this.open_form(None);
                            window.focus(&this.focus, cx); cx.notify();
                        })))))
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
            .child({
                let missing: Vec<(String, String)> = rows_of(raw, "equipment").iter()
                    .filter(|e| s(e, "status") != "报废"
                        && s(e, "next_calibration").is_empty() && s(e, "next_maint").is_empty())
                    .map(|e| (s(e, "code"), s(e, "name"))).collect();
                let mut eq = div().flex().flex_col().gap_2().rounded_lg()
                    .bg(rgb(0xfffbeb)).border_1().border_color(rgb(0xf59e0b)).p_4()
                    .child(div().flex().items_center().gap_3()
                        .child(div().font_weight(gpui::FontWeight::BOLD).text_lg()
                            .child(format!("设备校验预警（校准/保养 30 天内到期 {} 项）", alerts.equip.len())))
                        .child(div().id("dash-equip-go").px_3().py_1().rounded_md()
                            .bg(rgb(0x2563eb)).text_color(rgb(0xffffff)).cursor_pointer()
                            .text_sm().child("去设备管理")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.nav = NAV_EQUIP;
                                this.search.clear();
                                this.refilter();
                                window.focus(&this.focus, cx);
                                cx.notify();
                            }))));
                if alerts.equip.is_empty() {
                    eq = eq.child(div().text_color(rgb(0x166534))
                        .child("30 天内没有设备校准/保养到期"));
                }
                for (code, name, kind, date, expired) in alerts.equip.iter().take(30) {
                    eq = eq.child(div().flex().items_center().gap_2().text_sm()
                        .child(pill(if *expired { "已过期" } else { "30天内到期" }, *expired))
                        .child(div().child(format!("{code} {name} · {kind}到期 {date}"))));
                }
                if alerts.equip.len() > 30 {
                    eq = eq.child(div().text_sm().text_color(rgb(0x92400e)).child(format!(
                        "另有 {} 项设备到期未显示（共 {} 项）", alerts.equip.len() - 30, alerts.equip.len())));
                }
                if !missing.is_empty() {
                    eq = eq.child(div().text_sm().text_color(rgb(0x92400e)).child(format!(
                        "另有 {} 台设备无上次校准/保养日期，预警无法启动，请到设备管理补填：{}{}",
                        missing.len(),
                        missing.iter().take(10).map(|(c, n)| format!("{c} {n}"))
                            .collect::<Vec<_>>().join("、"),
                        if missing.len() > 10 { format!("……另有 {} 台未列出", missing.len() - 10) } else { String::new() })));
                }
                eq
            })
            .child(wh_panel)
            .child(todo)
            .child(recent)
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(format!(
                "与 Go 版共用数据库 {}。GPUI v0.11.0 全模块可写：主数据/批次/库存单据/BOM/通知单/工单/表单模板，Excel 与 PDF 导出打印、CSV 导入导出、备份恢复、仪表台预警（临期 90 天、设备到期 30 天）。",
                self.data.db_path)))
    }
}

impl Erp {
    fn tpl_load(&mut self, work: Value) {
        let (ml, mr, mt, mb) = tpl_margins(&work);
        let num = |k: &str, d: f64| {
            // 显式 0 显示 0（可清零），键缺失才显示默认值
            match work.get(k).and_then(|x| x.as_f64()) {
                Some(v) if v.is_finite() => fmt_qty(v),
                _ => fmt_qty(d),
            }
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
        texts[14] = fmt_qty(tpl_pad_y(&work));
        texts[15] = fmt_qty(tpl_pad_x(&work));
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
            // 清空=清零删除键（保存时按默认/钳制落库），不保留旧值；填 0 显式保存 0
            if v.trim().is_empty() {
                o.remove(k);
                return;
            }
            if let Ok(n) = v.trim().parse::<f64>() {
                if n.is_finite() {
                    o.insert(k.into(), serde_json::json!(n));
                }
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
                    if !n.is_finite() { return; }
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
    pub(crate) fn tpl_save_action(&mut self) {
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

    /// 样张导出：用编辑中（未保存）模板参数导出当前模板样张，
    /// 改边距/字号后不用先保存就能在 Excel/PDF 里核对效果。
    fn tpl_export_sample(&mut self, pdf: bool) {
        if !self.perm_ok("export", "导出") { return; }
        let Some(work) = self.tpl_work.clone() else { return };
        let raw = &self.data.raw;
        let kind = s(&work, "kind");
        let (name, data) = match (kind.as_str(), pdf) {
            ("notice", false) => {
                let n = rows_of(raw, "notices").first().cloned().unwrap_or_default();
                ("TemplateSample_Notice.xlsx".to_string(),
                 build_notice_xlsx_tpl(raw, &n, &work))
            }
            ("notice", true) => {
                let n = rows_of(raw, "notices").first().cloned().unwrap_or_default();
                ("TemplateSample_Notice.pdf".to_string(),
                 build_notice_pdf_tpl(raw, &n, &work))
            }
            ("bom", false) => {
                let bom = rows_of(raw, "boms").iter()
                    .find(|b| fbool(b, "is_default"))
                    .or_else(|| rows_of(raw, "boms").first()).cloned()
                    .unwrap_or_default();
                ("TemplateSample_BOM.xlsx".to_string(),
                 build_bom_xlsx_tpl(raw, &bom, read_logo_png().as_deref(), &work))
            }
            ("bom", true) => {
                let bom = rows_of(raw, "boms").iter()
                    .find(|b| fbool(b, "is_default"))
                    .or_else(|| rows_of(raw, "boms").first()).cloned()
                    .unwrap_or_default();
                ("TemplateSample_BOM.pdf".to_string(),
                 build_bom_pdf_tpl(raw, &bom, read_logo_png().as_deref(), &work))
            }
            (_, false) => (format!("TemplateSample_{kind}.xlsx"),
                           build_generic_xlsx(raw, &work)),
            (_, true) => (format!("TemplateSample_{kind}.pdf"),
                          build_generic_pdf(raw, &work)),
        };
        match self.write_export_guarded(&name, &data) {
            Ok(path) => {
                self.notice = format!(
                    "样张已导出到 {}（{} KB，未保存的参数也已生效）{}",
                    path.display(), data.len() / 1024,
                    if pdf { "，已调用系统阅读器打开" } else { "" });
                if pdf { open_system(&path); }
            }
            Err(e) => self.notice = e,
        }
    }
    /// 工单/库存单据通用纸面（模板预览，字号照模板设置）
    /// 模板页样张纸面（第一张单据核对版式，正式单据走 render_generic_paper_obj）。
    fn render_generic_paper(&self, tpl: &Value) -> gpui::AnyElement {
        let kind = s(tpl, "kind");
        let (obj, rows_data) = generic_sample(&self.data.raw, &kind);
        self.render_generic_paper_obj(tpl, &obj, &rows_data, true)
    }
    /// 工单/库存单据实际单据纸面（选中单据按模板出纸，非样张第一张）；
    /// guide=true 为模板编辑标尺。行高作最小高，长文本增高不截断。
    fn render_generic_paper_obj(&self, tpl: &Value, obj: &Value,
                                rows_data: &[Value], guide: bool)
        -> gpui::AnyElement {
        let kind = s(tpl, "kind");
        let obj = obj.clone();
        let rows_data: Vec<Value> = rows_data.to_vec();
        let geom = paper_geom(tpl, self.paper_zoom);
        let zoom = geom.zoom;
        // 工单/库存单据字号照模板设置（通知单/BOM 按母版固定，见工具栏说明）
        let fs = tpl_param(tpl, "font_size", 13.0, 8.0, 24.0) as f32 * zoom;
        let title_fs = tpl_param(tpl, "title_size", 29.0, 12.0, 48.0) as f32 * zoom;
        let info_fs = tpl_param(tpl, "info_size", 13.0, 8.0, 24.0) as f32 * zoom;
        let head_fs = tpl_param(tpl, "header_size", 13.0, 8.0, 24.0) as f32 * zoom;
        let foot_fs = tpl_param(tpl, "footer_size", 13.0, 8.0, 24.0) as f32 * zoom;
        let row_h = tpl_row_min_px(tpl, 30.0) as f32 * zoom;
        let pad_x = tpl_pad_x(tpl) as f32 * zoom;
        let pad_y = tpl_pad_y(tpl) as f32 * zoom;
        let lh = tpl_param(tpl, "line_height", 1.5, 1.0, 3.0) as f32;
        let cols = tpl.get("cols").and_then(|c| c.as_array()).cloned().unwrap_or_default();
        let infos = tpl.get("infos").and_then(|c| c.as_array()).cloned().unwrap_or_default();
        let cell = |text: String, w: f32, center: bool, h: f32| {
            let mut d = div().w(px(w)).flex_none().min_h(px(h))
                .px(px(pad_x)).py(px(pad_y)).line_height(px(fs * lh))
                .flex().items_center().border_r_1().border_color(rgb(0x333333))
                .whitespace_normal();
            if center { d = d.justify_center().text_center(); }
            d.child(text)
        };
        let row_h_of = |texts: &[String], ws: &[f32], font_px: f32,
                        min_h: f32| -> f32 {
            let cells: Vec<(String, f64)> = texts.iter().cloned()
                .zip(ws.iter().map(|w| *w as f64)).collect();
            est_row_h(&cells, font_px as f64, lh as f64,
                      pad_x as f64, pad_y as f64, min_h as f64) as f32
        };
        let pcts: Vec<f64> = cols.iter().map(|c| fnum(c, "width")).collect();
        let widths = geom.col_widths(&pcts);
        let mut paper = div().flex_1().w(px(geom.content_w()))
            .flex().flex_col().text_color(rgb(0x111111))
            .text_size(px(fs))
            .child(div().flex().justify_center()
                .child(div().text_size(px(title_fs)).text_center()
                    .font_weight(gpui::FontWeight::BOLD).child(s(tpl, "title"))))
            .child(div().flex().flex_wrap().gap_x_6().gap_y_1().py_2()
                .text_size(px(info_fs))
                .children(infos.iter().map(|inf| {
                    div().max_w(px(geom.content_w()))
                        .child(format!("{}：{}", s(inf, "label"),
                        info_val(&self.data.raw, &obj, &s(inf, "field"), Some(inf))))
                })));
        let head_h = row_h_of(
            &cols.iter().map(|c| s(c, "header")).collect::<Vec<_>>(),
            &widths, head_fs, 36. * zoom);
        let mut head = div().flex().border_1().border_color(rgb(0x333333))
            .text_size(px(head_fs))
            .font_weight(gpui::FontWeight::BOLD);
        for (ci, c) in cols.iter().enumerate() {
            head = head.child(cell(s(c, "header"), widths[ci], true, head_h));
        }
        paper = paper.child(head);
        if rows_data.is_empty() {
            paper = paper.child(div().py_4().text_color(rgb(0x5b6b7f))
                .child("本单暂无明细行"));
        }
        for (i, r) in rows_data.iter().enumerate() {
            let texts: Vec<(String, bool)> = cols.iter().map(|c| {
                let field = s(c, "field");
                (field_val(&self.data.raw, r, &field, i, Some(c)),
                 !["item_name", "name"].contains(&field.as_str()))
            }).collect();
            let rh = row_h_of(
                &texts.iter().map(|x| x.0.clone()).collect::<Vec<_>>(),
                &widths, fs, row_h);
            let mut row = div().flex().border_l_1().border_r_1().border_b_1()
                .border_color(rgb(0x333333));
            for (ci, (text, center)) in texts.into_iter().enumerate() {
                row = row.child(cell(text, widths[ci], center, rh));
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
        paper = paper.child(div().flex_1())
            .child(div().flex().justify_between().gap_3().pt_6()
            .text_size(px(foot_fs))
            .child(div().flex_1().child(s(tpl, "company")))
            .child(div().flex_none()
                .child(format!("表单编号：{}", s(tpl, "form_no")))));
        paper_shell(&geom, guide, paper)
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
                    .child(div().child(match s(t, "kind").as_str() {
                        "notice" => format!("字号母版锁定（抬头22/其余10）/ 行高{}",
                            fmt_qty(fnum(t, "row_height"))),
                        "bom" => format!("字号母版锁定（标题18/右上8/正文10）/ 行高{}",
                            fmt_qty(fnum(t, "row_height"))),
                        _ => format!("字号 {} / 行高 {}",
                            fmt_qty(fnum(t, "font_size")),
                            fmt_qty(fnum(t, "row_height"))),
                    }))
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
                    })))
                .child(self.bom_btn("tpl-sample-xlsx".into(),
                                    "导出样张 Excel".into(), 0xe8eef7, 0x17233a)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.tpl_export_sample(false);
                        cx.notify();
                    })))
                .child(self.bom_btn("tpl-sample-pdf".into(),
                                    "导出样张 PDF".into(), 0xe8eef7, 0x17233a)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.tpl_export_sample(true);
                        cx.notify();
                    }))));
        bar = bar.child(div().flex().items_end().gap_2().flex_wrap()
            .child(div().font_weight(gpui::FontWeight::BOLD).child("② 页面"))
            .child(div().flex().flex_col().gap_1()
                .child(div().text_sm().text_color(rgb(0x5b6b7f)).child("页面大小（下拉选择）"))
                .child(self.bom_btn("tpl-page-size".into(),
                    format!("{} ▾", s(&work, "page_size")), 0xe8eef7, 0x17233a)
                    .on_click(cx.listener(|this, _, _, cx| {
                    let options = PAGE_SIZES.iter()
                                            .map(|(n, _, _)| (n.to_string(), n.to_string())).collect();
                                        this.open_dropdown("选择页面大小", options, |this, v| {
                                            if let Some(w) = &mut this.tpl_work {
                                                if let Some(o) = w.as_object_mut() {
                                                    o.insert("page_size".into(), Value::String(v));
                                                }
                                            }
                                        });
                    cx.notify();
                    }))))
            .children({
                // 死参数置灰锁定：通知单/BOM 字号按母版，不可编辑（点它进死区，
                // 绝不写背景搜索框）；工单/库存单据字号照常可编辑。
                let kind = s(&work, "kind");
                let mut items: Vec<gpui::AnyElement> = Vec::new();
                if let Some(note) = tpl_font_lock_note(&kind) {
                    for (label, val) in tpl_locked_font_values(&kind) {
                        items.push(div().flex().flex_col().gap_1()
                            .child(div().text_sm().text_color(rgb(0x9aa8ba))
                                .child(format!("{label}（锁定）")))
                            .child(div().id(SharedString::from(
                                    format!("tpl-locked-{label}")))
                                .w(px(80.)).h(px(32.)).px_2().flex().items_center()
                                .rounded_md().bg(rgb(0xf1f5f9))
                                .text_sm().text_color(rgb(0x9aa8ba))
                                .child(val.to_string())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.focus_field = Field::Dead;
                                    this.marked_range = None;
                                    cx.notify();
                                })))
                            .into_any_element());
                    }
                    items.push(div().text_sm().text_color(rgb(0x9aa8ba))
                        .child(note.to_string()).into_any_element());
                } else {
                    items.push(inp(self, 3, "正文字号px", 80., cx)
                        .into_any_element());
                    items.push(inp(self, 10, "标题字号", 80., cx)
                        .into_any_element());
                    items.push(inp(self, 11, "信息栏字号", 90., cx)
                        .into_any_element());
                    items.push(inp(self, 12, "表头字号", 80., cx)
                        .into_any_element());
                    items.push(inp(self, 13, "页脚字号", 80., cx)
                        .into_any_element());
                }
                items
            })
            .child(inp(self, 4, "行高px（最小高）", 110., cx))
            .child(inp(self, 5, "字高倍数", 80., cx))
            .child(inp(self, 14, "格内上下距（可0）", 110., cx))
            .child(inp(self, 15, "格内左右距（可0）", 110., cx)));
        bar = bar.child(div().flex().items_end().gap_2().flex_wrap()
            .child(div().font_weight(gpui::FontWeight::BOLD).child("③ 页边距(mm)"))
            .child(inp(self, 6, "上", 70., cx))
            .child(inp(self, 7, "下", 70., cx))
            .child(inp(self, 8, "左", 70., cx))
            .child(inp(self, 9, "右", 70., cx))
            .child(div().text_sm().text_color(rgb(0x1d4ed8)).child({
                let (ml, mr, mt, mb) = tpl_margins(&work);
                let (pw, ph) = page_dims(&s(&work, "page_size"));
                format!("内容区 {}×{}mm（页 {}×{} − 边距 上{} 下{} 左{} 右{}，边距可填 0），下栏蓝虚线为内容区；列宽总和不超 100% 内容区；行高作最小高，长文本预览/Excel/PDF 自动增高不截断",
                    fmt_qty((pw - ml - mr).max(10.0)),
                    fmt_qty((ph - mt - mb).max(10.0)),
                    fmt_qty(pw), fmt_qty(ph),
                    fmt_qty(mt), fmt_qty(mb), fmt_qty(ml), fmt_qty(mr))
            })));
        let mut show_row = div().flex().items_center().gap_2().flex_wrap()
            .child(div().font_weight(gpui::FontWeight::BOLD).child("④ 显示区块"));
        // 只显示本模板真正有效的开关（死开关不显示）
        for (key, label) in tpl_show_switches(&s(&work, "kind")) {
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
                "GPUI 版 v0.11.0：工单独立入口、工单/库存单据选中单据纸面与导出、签名图片进 Excel/PDF、模板死参数锁定、长文本增高与分页修复；全模块可写，表单模板编辑、通知单/BOM Excel 导出与 PDF 打印（export/ 目录，PDF 调用系统阅读器打开打印）、CSV 导入导出、备份恢复、仪表台预警、预置补齐。"));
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
                "填写完整路径或点「浏览」选择文件。物料 CSV 列：物料编码,物料名称,物料组,单位,规格,最低库存,保质期天,启用批次(是/否)[,物料类别,描述,停用]，编码已存在自动跳过，空编码/空名称/负数整批拒绝。期初库存 CSV 列：物料编码,仓库,批号,生产日期,到期日,数量（数量可分数如 1/25，批号/日期可空），整批校验、任一行错整批不导入并报行号，成功生成入库单据可整单冲销。导入权限同 Go 版为「模型与设置」。"))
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
                .child(self.bom_btn("exp-items".into(), "物料全部/模板 CSV".into(),
                                    0xe8eef7, 0x17233a)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.export_csv_file("items.csv");
                        cx.notify();
                    })))
                .child(self.bom_btn("exp-bin".into(), "结存全部 CSV".into(),
                                    0xe8eef7, 0x17233a)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.export_csv_file("bin.csv");
                        cx.notify();
                    })))
                .child(self.bom_btn("exp-ledger".into(), "台账全部 CSV".into(),
                                    0xe8eef7, 0x17233a)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.export_csv_file("ledger.csv");
                        cx.notify();
                    })))
                .child(self.bom_btn("exp-wo".into(), "工单全部 CSV".into(),
                                    0xe8eef7, 0x17233a)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.export_csv_file("work-orders.csv");
                        cx.notify();
                    })))));
        // 备份恢复
        let mut backup = panel("数据与备份")
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(
                "数据文件 qd_erp.db 与 exe 同目录，拷贝整个文件夹即可迁移/备份；每天自动在 backup/ 留一份（每日保留30份）；恢复/清空/演示前强制快照 pre_*.db（保留10份），快照失败中止操作。下载备份为 JSON（文件名含版本号 v0.11.0）且不含登录密码哈希，恢复后原会话失效并强制设管理员密码。忘记全部密码：exe 同目录放空文件「重置登录密码.flag」，下次启动清空全部登录密码并删除该文件。"))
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
                    .child("用上方路径的备份文件覆盖当前全部数据？操作前强制快照到 backup/pre_restore_*.db；恢复后原会话失效并强制设管理员密码。"))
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
                    "清空全部数据？操作前强制快照到 backup/pre_clear_*.db（保留10份）；保留默认仓库/模板/种子设备，且预置物料与签名人员下次启动会自动补回（停用预置物料不会被删）。"
                } else {
                    "恢复演示数据（种子库）？当前数据将被覆盖，操作前强制快照到 backup/pre_demo_*.db；恢复后原会话失效并强制设管理员密码。"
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

// ---------- v0.8.0 补齐任务 A 测试：logo / 临期90天 / 导出目录 / 字体子集 ----------
#[cfg(test)]
mod tests_v080a {
    use super::*;

    fn contains(hay: &[u8], needle: &[u8]) -> bool {
        hay.windows(needle.len()).any(|w| w == needle)
    }
    /// 合成 RGBA PNG（4x2，行0 filter0、行1 filter1 Sub），alpha 非全不透明。
    fn synthetic_png() -> Vec<u8> {
        let px: [[u8; 4]; 8] = [
            [255, 0, 0, 255], [0, 255, 0, 128], [0, 0, 255, 255], [10, 20, 30, 0],
            [200, 100, 50, 255], [1, 2, 3, 4], [90, 80, 70, 60], [0, 0, 0, 255],
        ];
        let mut raw: Vec<u8> = vec![0];
        for p in &px[0..4] {
            raw.extend_from_slice(p);
        }
        raw.push(1); // Sub
        for (i, p) in px[4..8].iter().enumerate() {
            for ch in 0..4 {
                let left = if i == 0 { 0 } else { px[4 + i - 1][ch] };
                raw.push(p[ch].wrapping_sub(left));
            }
        }
        let chunk = |tag: &[u8; 4], data: &[u8]| -> Vec<u8> {
            let mut out = (data.len() as u32).to_be_bytes().to_vec();
            out.extend_from_slice(tag);
            out.extend_from_slice(data);
            let mut crc_data = tag.to_vec();
            crc_data.extend_from_slice(data);
            out.extend_from_slice(&crc32(&crc_data).to_be_bytes());
            out
        };
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&4u32.to_be_bytes());
        ihdr.extend_from_slice(&2u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend_from_slice(&chunk(b"IHDR", &ihdr));
        png.extend_from_slice(&chunk(b"IDAT", &zlib_compress(&raw)));
        png.extend_from_slice(&chunk(b"IEND", &[]));
        png
    }
    fn bom_fixture() -> (HashMap<String, Vec<Value>>, Value) {
        let mut raw: HashMap<String, Vec<Value>> = HashMap::new();
        raw.insert("items".into(), vec![
            serde_json::json!({"code":"P1","name":"除颤电极","uom":"片"}),
            serde_json::json!({"code":"RM1","name":"导电凝胶","uom":"kg"}),
        ]);
        let bom = serde_json::json!({
            "id":"BOM-P1","item_code":"P1","customer":"测试客户","version":1,
            "qty":1,"created_at":"2026-12-31",
            "items":[{"item_code":"RM1","qty":0.04,"uom":"kg","remark":""}],
        });
        (raw, bom)
    }

    #[test]
    fn zlib_roundtrip() {
        let mut seed = 0x12345678u32;
        let random: Vec<u8> = (0..50_000).map(|_| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 24) as u8
        }).collect();
        for data in [Vec::new(), b"a".to_vec(), vec![7u8; 100_000],
                     "荃鼎医疗 BOM物料清单 ".repeat(2000).into_bytes(), random] {
            let z = zlib_compress(&data);
            assert_eq!(zlib_decompress(&z).unwrap(), data,
                       "往返 len={}", data.len());
        }
        // 重复数据应显著压缩
        assert!(zlib_compress(&vec![7u8; 100_000]).len() < 2_000);
    }

    #[test]
    fn png_decode_rgba_filters() {
        let img = decode_png(&synthetic_png()).expect("合成 PNG 应可解");
        assert_eq!((img.w, img.h), (4, 2));
        assert_eq!(&img.rgb[0..3], &[255, 0, 0]);
        assert_eq!(&img.rgb[12..15], &[200, 100, 50], "Sub 过滤行还原");
        let alpha = img.alpha.expect("alpha 非全不透明应有 SMask 数据");
        assert_eq!(alpha[1], 128);
        assert_eq!(alpha[3], 0);
        assert!(decode_png(b"not a png").is_none());
    }

    #[test]
    fn bom_xlsx_logo_and_fallback() {
        let (raw, bom) = bom_fixture();
        let png = synthetic_png();
        let with = build_bom_xlsx_with_logo(&raw, &bom, Some(&png));
        assert!(contains(&with, b"xl/media/image1.png"), "应嵌 media");
        assert!(contains(&with, b"xl/drawings/drawing1.xml"));
        assert!(contains(&with, b"<drawing r:id=\"rId1\"/>"));
        assert!(contains(&with, &png), "PNG 原样嵌入");
        let without = build_bom_xlsx_with_logo(&raw, &bom, None);
        assert!(!contains(&without, b"xl/media/image1.png"));
        assert!(contains(&without, "荃鼎医疗".as_bytes()), "无 logo 文字抬头");
    }

    #[test]
    fn alerts_expiring_90d_equip_30d() {
        let mut raw: HashMap<String, Vec<Value>> = HashMap::new();
        raw.insert("items".into(), vec![
            serde_json::json!({"code":"EXP","name":"临期料","uom":"个"}),
        ]);
        raw.insert("batches".into(), vec![
            serde_json::json!({"id":"B60","item_code":"EXP","expiry_date":"2027-03-01"}),
            serde_json::json!({"id":"B120","item_code":"EXP","expiry_date":"2027-04-30"}),
        ]);
        raw.insert("ledger".into(), vec![
            serde_json::json!({"item_code":"EXP","warehouse":"原材料仓","batch_no":"B60","actual_qty":5}),
            serde_json::json!({"item_code":"EXP","warehouse":"原材料仓","batch_no":"B120","actual_qty":5}),
        ]);
        raw.insert("equipment".into(), vec![
            serde_json::json!({"code":"E60","name":"60天设备","status":"在用","next_calibration":"2027-03-01"}),
            serde_json::json!({"code":"E20","name":"20天设备","status":"在用","next_calibration":"2027-01-20"}),
        ]);
        let a = dashboard_alerts(&raw, "2026-12-31");
        assert_eq!(a.expiring.len(), 1, "60天临期报、120天不报: {:?}", a.expiring);
        assert_eq!(a.expiring[0].2, "B60");
        assert_eq!(a.equip.len(), 1, "设备仍30天: {:?}", a.equip);
        assert_eq!(a.equip[0].0, "E20");
    }

    #[test]
    fn export_dir_settings_roundtrip() {
        let dir = std::env::temp_dir()
            .join(format!("qd_v080a_settings_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let settings = dir.join("qd_erp_settings.json");
        std::fs::write(&settings, "{\"other\":1}").unwrap();
        assert!(configured_export_dir_from(&settings, &dir).is_none());
        let chosen = dir.join("chosen");
        set_export_dir_at(&settings, &chosen).unwrap();
        assert!(chosen.is_dir(), "选择目录应被创建");
        assert_eq!(configured_export_dir_from(&settings, &dir), Some(chosen));
        assert_eq!(read_settings_from(&settings).get("other"),
                   Some(&serde_json::json!(1)), "其它字段保留");
        // 相对路径按 base 解析；空路径清除恢复默认
        std::fs::write(&settings, "{\"export_dir\":\"rel_out\"}").unwrap();
        assert_eq!(configured_export_dir_from(&settings, &dir),
                   Some(dir.join("rel_out")));
        set_export_dir_at(&settings, std::path::Path::new("")).unwrap();
        assert!(configured_export_dir_from(&settings, &dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pdf_font_subset_size_and_text() {
        let font_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("harmony.ttf");
        let Ok(bytes) = std::fs::read(&font_path) else {
            return; // 仓库无字体文件时跳过（运行时字体不进仓库同理）
        };
        let font = parse_pdf_font(&bytes, "HarmonyOS-Sans").expect("解析鸿蒙");
        let text = "荃鼎医疗 BOM物料清单 除颤电极 导电凝胶 编制 审核 批准 \
                    文件编号 版本 制定日期 客户名称 产品编码 序号 单位 单件用量 备注";
        let mut used: Vec<(u16, u32)> = Vec::new();
        let mut seen = HashSet::new();
        for c in text.chars() {
            if let Some(g) = font.cmap.get(&(c as u32)) {
                if seen.insert(*g) {
                    used.push((*g, c as u32));
                }
            }
        }
        assert!(used.len() > 30);
        let (subset, remap) = subset_font(&font, &used).expect("子集化应成功");
        assert!(subset.len() < 200_000,
                "子集 {} 字节（整字体 {}）", subset.len(), font.data.len());
        // 子集可被同一解析器读回：cmap 码点 -> 新 gid，glyph 数紧凑
        let sub_font = parse_pdf_font(&subset, "sub").expect("子集可解析");
        for (old, cp) in &used {
            assert_eq!(sub_font.cmap.get(cp), remap.get(old),
                       "码点 U+{cp:04X} 映射");
        }
        assert!(sub_font.widths.len() < used.len() * 4 + 16,
                "glyph 数 {} 应紧凑（含 composite 依赖）", sub_font.widths.len());
        // 整 PDF：<500KB、子集前缀、ToUnicode 含新 gid -> 码点（文本可提取）
        let page = PdfPage { w: 842.0, h: 595.0, ops: vec![PdfOp::Text {
            x: 40.0, y: 60.0, size: 12.0, bold: false, text: text.to_string(),
        }] };
        let pdf = pdf_serialize(&[page], Some(&font), &[]);
        assert!(pdf.len() < 500_000, "PDF {} 字节应 <500KB", pdf.len());
        assert!(contains(&pdf, b"QDSEOT+HarmonyOS-Sans"));
        let (old0, cp0) = used[0];
        let expect = format!("<{:04X}> <{:04X}>", remap[&old0], cp0);
        assert!(contains(&pdf, expect.as_bytes()), "ToUnicode 应含 {expect}");
        // composite glyph 依赖闭包（DejaVu 的 é/ü/ñ 为组合字形，缺失则跳过）
        let dejavu = std::path::Path::new(
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf");
        if let Ok(db) = std::fs::read(dejavu) {
            if let Some(df) = parse_pdf_font(&db, "DejaVuSans") {
                let dused: Vec<(u16, u32)> = "éüñ".chars()
                    .filter_map(|c| df.cmap.get(&(c as u32))
                        .map(|g| (*g, c as u32)))
                    .collect();
                assert_eq!(dused.len(), 3);
                let (dsub, dremap) = subset_font(&df, &dused)
                    .expect("composite 子集化应成功");
                let dparsed = parse_pdf_font(&dsub, "dsub")
                    .expect("composite 子集可解析");
                for (old, cp) in &dused {
                    assert_eq!(dparsed.cmap.get(cp), dremap.get(old));
                }
                assert!(dparsed.widths.len() > dused.len() + 1,
                        "应含 composite 依赖 glyph，实际 {}",
                        dparsed.widths.len());
            }
        }
    }

    #[test]
    fn bom_pdf_logo_image_and_size() {
        let (raw, bom) = bom_fixture();
        let png = synthetic_png();
        let pdf = build_bom_pdf_with_logo(&raw, &bom, Some(&png));
        assert_eq!(&pdf[0..4], b"%PDF");
        assert!(contains(&pdf, b"/Subtype /Image"), "应嵌 logo 图片");
        assert!(contains(&pdf, b"/SMask"), "alpha 应走 SMask");
        assert!(contains(&pdf, b"/Im1 Do"));
        assert!(pdf.len() < 500_000, "BOM PDF {} 字节应 <500KB", pdf.len());
        let plain = build_bom_pdf_with_logo(&raw, &bom, None);
        assert!(!contains(&plain, b"/Subtype /Image"), "无 logo 不嵌图");
        assert!(plain.len() < 500_000);
    }


    #[test]
    fn margins_all_templates_preview_export() {
        // 逐字段缺省：只改左距，其余不许变 0（真机「边距无效」根因之一）
        let partial = serde_json::json!({"margin_left": 20});
        assert_eq!(tpl_margins(&partial), (20.0, 5.0, 5.0, 10.0));
        assert_eq!(tpl_margins(&serde_json::json!({})), (5.0, 5.0, 5.0, 10.0));
        assert_eq!(tpl_margins(&serde_json::json!({"margin_left": 99})).0, 40.0,
                   "上限钳 40");
        // 四张模板：自定义边距 -> Excel pageMargins 英寸值 + 内容宽，
        // 页眉/页脚边距不超上下边距
        let mut raw: HashMap<String, Vec<Value>> = HashMap::new();
        raw.insert("templates".into(), default_templates());
        for kind in ["notice", "workorder", "stockentry", "bom"] {
            let mut tpl = template_of(&raw, kind);
            {
                let o = tpl.as_object_mut().unwrap();
                o.insert("margin_left".into(), serde_json::json!(20));
                o.insert("margin_right".into(), serde_json::json!(15));
                o.insert("margin_top".into(), serde_json::json!(12));
                o.insert("margin_bottom".into(), serde_json::json!(18));
            }
            let (xml, content_w) = page_setup_xml(&tpl, 2);
            let (pw, _) = page_dims(&s(&tpl, "page_size"));
            assert!((content_w - (pw - 35.0)).abs() < 1e-9, "{kind} 内容宽");
            assert!(xml.contains(&format!("left=\"{}\"", 20.0 / 25.4)), "{kind} {xml}");
            assert!(xml.contains(&format!("top=\"{}\"", 12.0 / 25.4)), "{kind} {xml}");
            assert!(xml.contains("header=\"0.1\""), "{kind} 页眉封顶 {xml}");
            // 保存后四键落库（Go 共用库读到同一边距）
            let saved = save_template(&mut raw, &tpl).unwrap();
            assert_eq!(tpl_margins(&saved), (20.0, 15.0, 12.0, 18.0), "{kind} 落库");
            assert!(saved.get("line_height").is_some()
                    && saved.get("pad_x").is_some(), "{kind} 参数补齐落库");
        }
        // 通知单 Excel/PDF：边距改大后列宽缩放 + PDF 表格左界右移
        let (mut raw2, bom) = bom_fixture();
        raw2.insert("templates".into(), default_templates());
        let notice = serde_json::json!({
            "id": "N1", "customer": "测试客户", "order_no": "QDW1",
            "salesman": "", "date": "2026-12-31", "spare_note": "/",
            "payment": ["货到付款"], "shipping": "快递", "freight": "我司承担",
            "lines": [{"item_code": "P1", "spec_desc": "规格", "gel_spec": "",
                       "substrate": "", "qty": 200, "uom": "片",
                       "due_date": "2026-12-31", "remark": ""}]});
        let mut tpl = template_of(&raw2, "notice");
        tpl.as_object_mut().unwrap().insert(
            "page_size".into(), Value::String("针式241二等分(241×140)".into()));
        let xlsx_a = build_notice_xlsx_tpl(&raw2, &notice, &tpl);
        let pdf_a = build_notice_pdf_tpl(&raw2, &notice, &tpl);
        {
            let o = tpl.as_object_mut().unwrap();
            o.insert("margin_left".into(), serde_json::json!(25));
            o.insert("margin_right".into(), serde_json::json!(25));
            o.insert("margin_top".into(), serde_json::json!(20));
            o.insert("margin_bottom".into(), serde_json::json!(20));
        }
        let xlsx_b = build_notice_xlsx_tpl(&raw2, &notice, &tpl);
        let pdf_b = build_notice_pdf_tpl(&raw2, &notice, &tpl);
        assert!(contains(&xlsx_b, format!("left=\"{}\"", 25.0 / 25.4).as_bytes()),
                "Excel 左边距 25mm");
        assert!(!contains(&xlsx_a, format!("left=\"{}\"", 25.0 / 25.4).as_bytes()));
        // PDF 内容流未压缩：表格矩形 x = 左边距 pt（25mm=70.87pt，默认 5mm=14.17pt）
        assert!(contains(&pdf_b, b"70.87 "), "PDF 左界随边距右移");
        assert!(contains(&pdf_a, b"14.17 "), "PDF 默认左界 5mm");
        // BOM PDF 同理 + 工单/库存单据样张 Excel/PDF 边距生效
        let mut btpl = template_of(&raw2, "bom");
        btpl.as_object_mut().unwrap()
            .insert("margin_left".into(), serde_json::json!(30));
        let bpdf = build_bom_pdf_tpl(&raw2, &bom, None, &btpl);
        assert!(contains(&bpdf, b"85.04 "), "BOM PDF 左界 30mm");
        for kind in ["workorder", "stockentry"] {
            let mut gtpl = template_of(&raw2, kind);
            {
                let o = gtpl.as_object_mut().unwrap();
                o.insert("margin_left".into(), serde_json::json!(22));
                o.insert("font_size".into(), serde_json::json!(16));
            }
            let gx = build_generic_xlsx(&raw2, &gtpl);
            assert!(contains(&gx, format!("left=\"{}\"", 22.0 / 25.4).as_bytes()),
                    "{kind} Excel 左边距");
            assert!(contains(&gx, b"<sz val=\"12\"/>"),
                    "{kind} 正文字号 16px=12pt 生效");
            let gp = build_generic_pdf(&raw2, &gtpl);
            assert_eq!(&gp[0..4], b"%PDF");
            assert!(contains(&gp, b"62.36 "), "{kind} PDF 左界 22mm");
        }
    }
    /// 手工验证：QD_TEST_LOGO=/path/logo.png cargo test -- --ignored dump
    /// 生成 /tmp/qd_v080a_bom.{xlsx,pdf} 供外部工具验（logo 不进仓库）。
    #[test]
    #[ignore]
    fn dump_real_logo_exports() {
        let (raw, bom) = bom_fixture();
        let logo = std::env::var("QD_TEST_LOGO").ok()
            .and_then(|p| std::fs::read(p).ok());
        let xlsx = build_bom_xlsx_with_logo(&raw, &bom, logo.as_deref());
        let pdf = build_bom_pdf_with_logo(&raw, &bom, logo.as_deref());
        std::fs::write("/tmp/qd_v080a_bom.xlsx", &xlsx).unwrap();
        std::fs::write("/tmp/qd_v080a_bom.pdf", &pdf).unwrap();
        eprintln!("xlsx {} bytes, pdf {} bytes, logo {:?}",
                  xlsx.len(), pdf.len(), logo.as_ref().map(|l| l.len()));
    }
}
