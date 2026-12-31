// 荃鼎制造库存 ERP — Rust + GPUI 原生版 v0.4.0
// 与 Go 版共用 qd_erp.db（每集合一张表 k/v JSON 行）。
// v0.4.0：主数据可写 + 批次/库存单据（入库/出库/调拨/冲销，FEFO/过期/负库存拦截照 Go 版）。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gpui::{
    canvas, div, prelude::*, px, rgb, size, uniform_list, App, Bounds, Context,
    ElementInputHandler, Entity, EntityInputHandler, FocusHandle, KeyDownEvent, Pixels,
    SharedString, UTF16Selection, Window, WindowBounds, WindowOptions,
};
use gpui_platform::application;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;

const NAV: [&str; 12] = [
    "仪表台", "物料", "仓库", "批次", "BOM", "生产通知单", "库存单据", "库存结存", "库存台账",
    "设备管理", "基础信息", "模型与设置",
];
const TABLES: [&str; 12] = [
    "items", "warehouses", "batches", "boms", "notices", "work_orders", "stock_entries",
    "ledger", "equipment", "people", "customers", "templates",
];

#[derive(Clone)]
struct RowData {
    cells: Vec<String>,
    search: String,
    dim: bool,
    key: String,
}

#[derive(Clone)]
struct Module {
    title: &'static str,
    cols: Vec<(&'static str, f32)>,
    rows: Rc<Vec<RowData>>,
}

#[derive(Default)]
struct Data {
    modules: Vec<Option<Module>>, // 与 NAV 对齐，0 仪表台 / 11 设置为 None
    basic: Vec<Module>,           // 人员 / 客户
    counts: Vec<(String, usize)>,
    people: Vec<(String, String, bool)>,
    perms: HashMap<String, Vec<String>>,
    raw: HashMap<String, Vec<Value>>,
    counters: serde_json::Map<String, Value>,
    company: String,
    hashes: HashMap<String, HashMap<String, String>>,
    db_path: String,
    error: String,
}

fn db_path() -> PathBuf {
    if let Ok(p) = std::env::var("QD_ERP_DB") {
        return PathBuf::from(p);
    }
    let exe = std::env::current_exe().unwrap_or_default();
    exe.parent().unwrap_or(std::path::Path::new(".")).join("qd_erp.db")
}

fn s(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(x)) => x.clone(),
        Some(Value::Number(x)) => x.to_string(),
        Some(Value::Bool(x)) => if *x { "是".into() } else { "否".into() },
        _ => String::new(),
    }
}
fn qty(v: &Value, k: &str) -> String {
    let n = v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0);
    fmt_qty(n)
}
fn fmt_qty(n: f64) -> String {
    if n == n.trunc() {
        format!("{}", n as i64)
    } else {
        let t = format!("{n:.4}");
        t.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}
fn purpose_cn(p: &str) -> String {
    match p {
        "Material Receipt" => "入库",
        "Material Issue" => "出库",
        "Material Transfer" => "调拨",
        "Material Transfer for Manufacture" => "工单领料",
        "Manufacture" => "工单完工",
        "Material Return" => "退料",
        other => other,
    }
    .to_string()
}
fn status_cn(p: &str) -> String {
    match p {
        "Not Started" => "未开工",
        "In Process" => "生产中",
        "Completed" => "已完成",
        "Closed" => "已关闭",
        "Cancelled" => "已取消",
        "Submitted" => "已提交",
        "Reversed" => "已冲销",
        other => other,
    }
    .to_string()
}

fn row(cells: Vec<String>, dim: bool) -> RowData {
    let search = cells.join(" ").to_lowercase();
    RowData { cells, search, dim, key: String::new() }
}
fn row_key(cells: Vec<String>, dim: bool, key: String) -> RowData {
    let mut r = row(cells, dim);
    r.key = key;
    r
}

fn load_data() -> Data {
    let path = db_path();
    let mut d = Data { db_path: path.display().to_string(), ..Default::default() };
    d.modules = (0..12).map(|_| None).collect();
    if !path.exists() {
        // 打包种子库释放：同目录有 qd_erp_seed.db 时复制为 qd_erp.db（已有库绝不覆盖）
        let seed = path.with_file_name("qd_erp_seed.db");
        if seed.exists() {
            let _ = std::fs::copy(&seed, &path);
        }
    }
    if !path.exists() {
        d.error = format!("未找到数据库 {}，请用完整 zip 解压（包内附 qd_erp.db），或把本程序放到 Go 版 exe 同目录再打开。", d.db_path);
        return d;
    }
    let conn = match rusqlite::Connection::open_with_flags(
        &path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    ) {
        Ok(c) => c,
        Err(e) => {
            d.error = format!("打开数据库失败：{e}");
            return d;
        }
    };
    let mut all: HashMap<&str, Vec<Value>> = HashMap::new();
    for t in TABLES {
        let mut out = Vec::new();
        let mut hm: HashMap<String, String> = HashMap::new();
        if let Ok(mut stmt) = conn.prepare(&format!("SELECT k, v FROM {t} ORDER BY rowid")) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            }) {
                for r in rows.flatten() {
                    hm.insert(r.0, hash_str(&r.1));
                    if let Ok(v) = serde_json::from_str::<Value>(&r.1) {
                        out.push(v);
                    }
                }
            }
        }
        d.hashes.insert(t.to_string(), hm);
        d.counts.push((t.to_string(), out.len()));
        d.raw.insert(t.to_string(), out.clone());
        all.insert(t, out);
    }
    if let Ok(mut stmt) = conn.prepare("SELECT k, v FROM meta") {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        }) {
            for r in rows.flatten() {
                match r.0.as_str() {
                    "company" => d.company = r.1,
                    "counters" => {
                        if let Ok(Value::Object(m)) = serde_json::from_str::<Value>(&r.1) {
                            d.counters = m;
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    let item_name: HashMap<String, String> = all["items"]
        .iter()
        .map(|v| (s(v, "code"), s(v, "name")))
        .collect();
    let name_of = |code: &str| item_name.get(code).cloned().unwrap_or_default();

    // 物料
    d.modules[1] = Some(Module {
        title: "物料",
        cols: vec![("物料编码", 170.), ("物料名称", 430.), ("单位", 70.), ("物料组", 130.), ("类别", 130.), ("规格", 180.)],
        rows: Rc::new(all["items"].iter().map(|v| row_key(vec![
            s(v, "code"), s(v, "name"), s(v, "uom"), s(v, "group"), s(v, "category"), s(v, "spec"),
        ], v.get("disabled").and_then(|x| x.as_bool()).unwrap_or(false), s(v, "code"))).collect()),
    });
    // 仓库
    d.modules[2] = Some(Module {
        title: "仓库",
        cols: vec![("仓库名称", 260.), ("上级仓库", 220.), ("类型", 160.), ("汇总仓", 90.), ("状态", 90.)],
        rows: Rc::new(all["warehouses"].iter().map(|v| {
            let dis = v.get("disabled").and_then(|x| x.as_bool()).unwrap_or(false);
            row_key(vec![s(v, "name"), s(v, "parent"), s(v, "type"),
                if v.get("is_group").and_then(|x| x.as_bool()).unwrap_or(false) { "是".into() } else { "否".into() },
                if dis { "停用".into() } else { "启用".into() }], dis, s(v, "name"))
        }).collect()),
    });
    // 批次
    d.modules[3] = Some(Module {
        title: "批次",
        cols: vec![("批号", 200.), ("物料编码", 170.), ("物料名称", 360.), ("生产日期", 120.), ("到期日", 120.), ("供应商", 180.)],
        rows: Rc::new(all["batches"].iter().map(|v| row_key(vec![
            s(v, "id"), s(v, "item_code"), name_of(&s(v, "item_code")),
            s(v, "manufacturing_date"), s(v, "expiry_date"), s(v, "supplier"),
        ], v.get("disabled").and_then(|x| x.as_bool()).unwrap_or(false), s(v, "id"))).collect()),
    });
    // BOM
    d.modules[4] = Some(Module {
        title: "BOM 物料清单",
        cols: vec![("产品编码", 180.), ("产品名称", 380.), ("版本", 70.), ("状态", 90.), ("默认", 70.), ("子件行数", 90.), ("客户", 180.)],
        rows: Rc::new(all["boms"].iter().map(|v| row(vec![
            s(v, "item_code"), name_of(&s(v, "item_code")), s(v, "version"), s(v, "status"),
            if v.get("is_default").and_then(|x| x.as_bool()).unwrap_or(false) { "是".into() } else { String::new() },
            v.get("items").and_then(|x| x.as_array()).map(|a| a.len().to_string()).unwrap_or_default(),
            s(v, "customer"),
        ], !v.get("is_active").and_then(|x| x.as_bool()).unwrap_or(true))).collect()),
    });
    // 生产通知单
    d.modules[5] = Some(Module {
        title: "生产通知单",
        cols: vec![("单号", 200.), ("客户", 220.), ("订单号", 180.), ("业务员", 100.), ("日期", 110.), ("产品行数", 90.), ("制表", 100.)],
        rows: Rc::new(all["notices"].iter().map(|v| row(vec![
            s(v, "id"), s(v, "customer"), s(v, "order_no"), s(v, "salesman"), s(v, "date"),
            v.get("lines").and_then(|x| x.as_array()).map(|a| a.len().to_string()).unwrap_or_default(),
            s(v, "maker"),
        ], false)).collect()),
    });
    // 库存单据
    d.modules[6] = Some(Module {
        title: "库存单据",
        cols: vec![("单号", 210.), ("类型", 110.), ("日期", 110.), ("状态", 90.), ("明细行数", 90.), ("工单", 190.), ("备注", 260.)],
        rows: Rc::new(all["stock_entries"].iter().map(|v| row_key(vec![
            s(v, "id"), purpose_cn(&s(v, "purpose")), s(v, "posting_date"), status_cn(&s(v, "status")),
            v.get("details").and_then(|x| x.as_array()).map(|a| a.len().to_string()).unwrap_or_default(),
            s(v, "work_order_id"), s(v, "remarks"),
        ], s(v, "status") == "Reversed", s(v, "id"))).collect()),
    });
    // 库存结存：台账按物料×仓库×批次汇总
    let batch_expiry: HashMap<String, String> = all["batches"]
        .iter()
        .map(|v| (s(v, "id"), s(v, "expiry_date")))
        .collect();
    let mut bin: HashMap<(String, String, String), f64> = HashMap::new();
    for v in &all["ledger"] {
        let key = (s(v, "item_code"), s(v, "warehouse"), s(v, "batch_no"));
        *bin.entry(key).or_default() += v.get("actual_qty").and_then(|x| x.as_f64()).unwrap_or(0.0);
    }
    let mut bin_rows: Vec<RowData> = bin
        .into_iter()
        .filter(|(_, q)| *q != 0.0)
        .map(|((code, wh, batch), q)| row(vec![
            code.clone(), name_of(&code), wh, batch.clone(), fmt_qty(q),
            batch_expiry.get(&batch).cloned().unwrap_or_default(),
        ], false))
        .collect();
    bin_rows.sort_by(|a, b| a.cells[0].cmp(&b.cells[0]).then(a.cells[2].cmp(&b.cells[2])));
    d.modules[7] = Some(Module {
        title: "库存结存",
        cols: vec![("物料编码", 180.), ("物料名称", 420.), ("仓库", 150.), ("批号", 190.), ("结存数量", 110.), ("到期日", 120.)],
        rows: Rc::new(bin_rows),
    });
    // 库存台账：最近 500 条，倒序
    let ledger = &all["ledger"];
    let start = ledger.len().saturating_sub(500);
    d.modules[8] = Some(Module {
        title: "库存台账（最近500条）",
        cols: vec![("时间", 160.), ("物料编码", 170.), ("物料名称", 340.), ("仓库", 140.), ("批号", 180.), ("数量", 90.), ("结存", 90.), ("凭证", 200.)],
        rows: Rc::new(ledger[start..].iter().rev().map(|v| row(vec![
            s(v, "posting_time"), s(v, "item_code"), name_of(&s(v, "item_code")), s(v, "warehouse"),
            s(v, "batch_no"), qty(v, "actual_qty"), qty(v, "qty_after_transaction"), s(v, "voucher_no"),
        ], false)).collect()),
    });
    // 设备
    d.modules[9] = Some(Module {
        title: "设备管理",
        cols: vec![("设备编号", 130.), ("设备名称", 280.), ("类别", 110.), ("型号", 180.), ("状态", 90.), ("责任人", 110.), ("下次校准/保养", 140.)],
        rows: Rc::new(all["equipment"].iter().map(|v| {
            let next = if s(v, "kind") == "检验设备" { s(v, "next_calibration") } else { s(v, "next_maint") };
            row_key(vec![s(v, "code"), s(v, "name"), s(v, "kind"), s(v, "model"), s(v, "status"),
                s(v, "responsible"), next], s(v, "status") != "在用", s(v, "id"))
        }).collect()),
    });
    // 基础信息：人员 / 客户
    d.basic = vec![
        Module {
            title: "人员",
            cols: vec![("姓名", 160.), ("部门", 160.), ("岗位", 160.), ("电话", 180.), ("状态", 90.)],
            rows: Rc::new(all["people"].iter().map(|v| {
                let dis = v.get("disabled").and_then(|x| x.as_bool()).unwrap_or(false);
                row_key(vec![s(v, "name"), s(v, "dept"), s(v, "role"), s(v, "phone"),
                    if dis { "停用".into() } else { "启用".into() }], dis, s(v, "id"))
            }).collect()),
        },
        Module {
            title: "客户",
            cols: vec![("客户名称", 300.), ("联系人", 140.), ("电话", 180.), ("默认业务员", 130.), ("状态", 90.)],
            rows: Rc::new(all["customers"].iter().map(|v| {
                let dis = v.get("disabled").and_then(|x| x.as_bool()).unwrap_or(false);
                row_key(vec![s(v, "name"), s(v, "contact"), s(v, "phone"), s(v, "salesman"),
                    if dis { "停用".into() } else { "启用".into() }], dis, s(v, "id"))
            }).collect()),
        },
    ];
    d.modules[10] = d.basic.first().cloned();
    for v in &all["people"] {
        let ps: Vec<String> = v.get("permissions").and_then(|x| x.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();
        d.perms.insert(s(v, "name"), ps);
    }
    d.people = all["people"]
        .iter()
        .map(|v| (s(v, "name"), s(v, "password_hash"),
            v.get("disabled").and_then(|x| x.as_bool()).unwrap_or(false)))
        .collect();
    d
}

/// 与 Go 版 hashPassword 一致：salt_hex:sha256(salt||password)_hex
fn check_password(pw: &str, stored: &str) -> bool {
    let Some((salt_hex, hash_hex)) = stored.split_once(':') else { return false };
    let Ok(salt) = hex::decode(salt_hex) else { return false };
    let mut h = Sha256::new();
    h.update(&salt);
    h.update(pw.as_bytes());
    hex::encode(h.finalize()) == hash_hex
}

#[derive(PartialEq, Clone, Copy)]
enum Field {
    Name,
    Password,
    Search,
    Form(usize),
    Se(usize, usize), // 单据行, 0编码 1名称 2数量 3批次 4到期日
    SeRemarks,
}

#[derive(Clone, Default)]
struct SeLineUi {
    code_q: String,
    name_q: String,
    item_code: String,
    item_name: String,
    uom: String,
    qty: String,
    source: String,
    target: String,
    batch: String,
    expiry: String,
}
#[derive(Clone)]
struct SeFormUi {
    purpose: String,
    lines: Vec<SeLineUi>,
    remarks: String,
    error: String,
}

struct Erp {
    data: Data,
    form: Option<Form>,
    se_form: Option<SeFormUi>,
    se_detail: Option<String>,
    se_confirm_reverse: bool,
    notice: String,
    logged_in: bool,
    operator: String,
    nav: usize,
    basic_tab: usize,
    name_input: String,
    password_input: String,
    search: String,
    filtered: Rc<Vec<usize>>,
    focus_field: Field,
    focus: FocusHandle,
    marked_range: Option<Range<usize>>,
    message: String,
}

impl Erp {
    fn new(cx: &mut Context<Self>) -> Self {
        let data = load_data();
        let need_login = data.people.iter().any(|(_, h, dis)| !h.is_empty() && !dis);
        Self {
            logged_in: !need_login && data.error.is_empty(),
            operator: String::new(),
            nav: 0,
            basic_tab: 0,
            name_input: String::new(),
            password_input: String::new(),
            search: String::new(),
            filtered: Rc::new(Vec::new()),
            focus_field: Field::Name,
            focus: cx.focus_handle(),
            marked_range: None,
            message: data.error.clone(),
            form: None,
            se_form: None,
            se_detail: None,
            se_confirm_reverse: false,
            notice: String::new(),
            data,
        }
    }

    fn current_module(&self) -> Option<&Module> {
        if self.nav == 10 {
            self.data.basic.get(self.basic_tab)
        } else {
            self.data.modules.get(self.nav).and_then(|m| m.as_ref())
        }
    }

    fn refilter(&mut self) {
        let q = self.search.trim().to_lowercase();
        let idx: Vec<usize> = match self.current_module() {
            Some(m) => m
                .rows
                .iter()
                .enumerate()
                .filter(|(_, r)| q.is_empty() || r.search.contains(&q))
                .map(|(i, _)| i)
                .collect(),
            None => Vec::new(),
        };
        self.filtered = Rc::new(idx);
    }

    fn field_text(&mut self) -> &mut String {
        match self.focus_field {
            Field::Name => &mut self.name_input,
            Field::Password => &mut self.password_input,
            Field::Search => &mut self.search,
            Field::Form(i) => {
                if self.form.as_ref().map(|f| i >= f.fields.len()).unwrap_or(true) {
                    return &mut self.search;
                }
                &mut self.form.as_mut().unwrap().fields[i].value
            }
            Field::SeRemarks => match &mut self.se_form {
                Some(f) => &mut f.remarks,
                None => &mut self.search,
            },
            Field::Se(i, k) => {
                let ok = self.se_form.as_ref().map(|f| i < f.lines.len()).unwrap_or(false);
                if !ok {
                    return &mut self.search;
                }
                let line = &mut self.se_form.as_mut().unwrap().lines[i];
                match k {
                    0 => &mut line.code_q,
                    1 => &mut line.name_q,
                    2 => &mut line.qty,
                    3 => &mut line.batch,
                    _ => &mut line.expiry,
                }
            }
        }
    }
    fn has_perm(&self, perm: &str) -> bool {
        if self.operator.is_empty() {
            return true;
        }
        match self.data.perms.get(&self.operator) {
            None => true,
            Some(ps) => ps.is_empty() || ps.iter().any(|p| p == "admin" || p == perm),
        }
    }

    fn after_text_change(&mut self) {
        if self.focus_field == Field::Search {
            self.refilter();
        }
    }

    fn try_login(&mut self) {
        let ok = self.data.people.iter().any(|(name, hash, dis)| {
            name == &self.name_input && !dis && !hash.is_empty()
                && check_password(&self.password_input, hash)
        });
        if ok {
            self.operator = self.name_input.clone();
            self.logged_in = true;
            self.message.clear();
            self.password_input.clear();
        } else {
            self.message = "姓名或密码不正确".into();
        }
    }

    fn on_key(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        // 文本输入（含中文 IME 组字提交）走 EntityInputHandler，这里只处理功能键
        match ev.keystroke.key.as_str() {
            "backspace" => {
                if self.marked_range.is_none() {
                    self.field_text().pop();
                    self.after_text_change();
                }
            }
            "enter" => {
                if !self.logged_in && self.marked_range.is_none() {
                    if self.focus_field == Field::Name {
                        self.focus_field = Field::Password;
                    } else {
                        self.try_login();
                    }
                }
            }
            "tab" => {
                self.focus_field = match self.focus_field {
                    Field::Name => Field::Password,
                    Field::Password => Field::Name,
                    Field::Search => Field::Search,
                    Field::Form(i) => Field::Form(i + 1),
                    Field::Se(i, k) => Field::Se(i, (k + 1).min(4)),
                    Field::SeRemarks => Field::SeRemarks,
                };
            }
            _ => {}
        }
        cx.notify();
    }

    fn input_box(&self, field: Field, label: &str, value: &str, placeholder: &str, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.focus_field == field;
        let shown = if value.is_empty() {
            placeholder.to_string()
        } else if field == Field::Password {
            "•".repeat(value.chars().count())
        } else {
            value.to_string()
        };
        let entity: Entity<Self> = cx.entity();
        let focus = self.focus.clone();
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(label.to_string()))
            .child(
                div()
                    .id(SharedString::from(format!("input-{label}")))
                    .relative()
                    .h(px(38.))
                    .px_3()
                    .flex()
                    .items_center()
                    .rounded_md()
                    .border_1()
                    .border_color(if active { rgb(0x2563eb) } else { rgb(0xd4dce6) })
                    .bg(rgb(0xffffff))
                    .text_color(if value.is_empty() { rgb(0x9aa8ba) } else { rgb(0x17233a) })
                    .child(div().whitespace_nowrap().overflow_hidden().child(shown))
                    .when(active, |d| {
                        d.child(
                            canvas(
                                |_, _, _| {},
                                move |bounds, _, window, cx| {
                                    window.handle_input(
                                        &focus,
                                        ElementInputHandler::new(bounds, entity.clone()),
                                        cx,
                                    );
                                },
                            )
                            .absolute()
                            .inset_0(),
                        )
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.focus_field = field;
                        this.marked_range = None;
                        window.focus(&this.focus, cx);
                        cx.notify();
                    })),
            )
    }

    fn writable(&self) -> Option<(&'static str, &'static str, &'static str)> {
        // (table, perm, 名称)
        match (self.nav, self.basic_tab) {
            (1, _) => Some(("items", "items", "物料")),
            (2, _) => Some(("warehouses", "warehouses", "仓库")),
            (3, _) => Some(("batches", "batches", "批次")),
            (9, _) => Some(("equipment", "equipment", "设备")),
            (10, 0) => Some(("people", "basic", "人员")),
            (10, 1) => Some(("customers", "basic", "客户")),
            _ => None,
        }
    }

    fn distinct(&self, table: &str, key: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        if let Some(rows) = self.data.raw.get(table) {
            for v in rows {
                let x = s(v, key);
                if !x.is_empty() && !out.contains(&x) {
                    out.push(x);
                }
            }
        }
        out.sort();
        out
    }

    fn open_form(&mut self, edit_key: Option<String>) {
        let Some((table, perm, name)) = self.writable() else { return };
        if !self.has_perm(perm) {
            self.notice = format!("操作人 {} 没有{name}模块权限，请在基础信息-人员里开通", self.operator);
            return;
        }
        let cur: Value = edit_key
            .as_ref()
            .and_then(|k| {
                self.data.raw.get(table)?.iter().find(|v| &key_of(table, v) == k).cloned()
            })
            .unwrap_or(Value::Object(Default::default()));
        let g = |k: &str| s(&cur, k);
        let gb = |k: &str| cur.get(k).and_then(|x| x.as_bool()).unwrap_or(false);
        let fields = match table {
            "items" => vec![
                ff("code", "物料编码 *（不可改）", g("code")),
                ff("name", "物料名称 *", g("name")),
                ffo("group", "物料组", if g("group").is_empty() { "原材料".into() } else { g("group") },
                    self.distinct("items", "group")),
                ffo("category", "物料类别", g("category"), self.distinct("items", "category")),
                ffo("uom", "单位", if g("uom").is_empty() { "个".into() } else { g("uom") },
                    self.distinct("items", "uom")),
                ff("spec", "规格", g("spec")),
                ff("min_stock", "最低库存", g("min_stock")),
                ff("shelf_life_days", "保质期(天)", g("shelf_life_days")),
                ffb("has_batch", "启用批次", gb("has_batch")),
                ffb("disabled", "停用", gb("disabled")),
            ],
            "warehouses" => {
                let mut parents = vec![String::new()];
                parents.extend(self.distinct("warehouses", "name"));
                vec![
                    ff("name", "仓库名称 *（不可改）", g("name")),
                    ffo("parent", "上级仓库", g("parent"), parents),
                    ffo("type", "类型", g("type"), self.distinct("warehouses", "type")),
                    ffb("is_group", "汇总仓（不可存货）", gb("is_group")),
                    ffb("disabled", "停用", gb("disabled")),
                ]
            }
            "batches" => vec![
                ff("id", "批号（空=自动/不可改）", g("id")),
                ff("item_code", "物料编码 *（点选）", g("item_code")),
                ff("item_name", "物料名称（搜索点选）", {
                    let code = g("item_code");
                    self.data.raw.get("items").and_then(|rows| rows.iter()
                        .find(|v| s(v, "code") == code).map(|v| s(v, "name"))).unwrap_or_default()
                }),
                ff("manufacturing_date", "生产日期", if g("manufacturing_date").is_empty() && edit_key.is_none() { today_str() } else { g("manufacturing_date") }),
                ff("expiry_date", "到期日（空按保质期）", g("expiry_date")),
                ff("supplier", "供应商", g("supplier")),
                ff("description", "备注", g("description")),
                ffb("disabled", "停用", gb("disabled")),
            ],
            "people" => {
                let mut fs = vec![
                    ff("name", "姓名 *", g("name")),
                    ffo("dept", "部门", g("dept"), self.distinct("people", "dept")),
                    ffo("role", "岗位", g("role"), self.distinct("people", "role")),
                    ff("phone", "电话", g("phone")),
                ];
                let mut pw = ff("password", "登录密码（留空不改）", String::new());
                pw.is_password = true;
                fs.push(pw);
                let perms: Vec<String> = cur.get("permissions").and_then(|x| x.as_array())
                    .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                    .unwrap_or_default();
                for (k, label) in PERMS {
                    fs.push(ffb(Box::leak(format!("perm_{k}").into_boxed_str()),
                        Box::leak(format!("权限-{label}").into_boxed_str()),
                        perms.iter().any(|p| p == k)));
                }
                fs.push(ffb("disabled", "停用", gb("disabled")));
                fs
            }
            "customers" => vec![
                ff("name", "客户名称 *", g("name")),
                ff("contact", "联系人", g("contact")),
                ff("phone", "电话", g("phone")),
                ff("address", "地址", g("address")),
                ffo("salesman", "默认业务员", g("salesman"), self.distinct("people", "name")),
                ff("shipping", "默认发货", g("shipping")),
                ff("freight", "默认运费", g("freight")),
                ffb("disabled", "停用", gb("disabled")),
            ],
            _ => vec![ // equipment
                ff("code", "设备编号 *", g("code")),
                ff("name", "设备名称 *", g("name")),
                ffo("kind", "类别", if g("kind").is_empty() { "生产设备".into() } else { g("kind") },
                    vec!["生产设备".into(), "检验设备".into()]),
                ff("model", "型号", g("model")),
                ff("manufacturer", "制造商", g("manufacturer")),
                ff("location", "所在位置", g("location")),
                ffo("status", "状态", if g("status").is_empty() { "在用".into() } else { g("status") },
                    vec!["在用".into(), "维修中".into(), "停用".into(), "报废".into()]),
                ff("purchase_date", "购入日期", g("purchase_date")),
                ffo("responsible", "责任人", g("responsible"), self.distinct("people", "name")),
                ff("calibration_cycle", "校准周期(天)", g("calibration_cycle")),
                ff("last_calibration", "上次校准", g("last_calibration")),
                ff("maint_cycle", "保养周期(天)", g("maint_cycle")),
                ff("last_maint", "上次保养", g("last_maint")),
                ff("remark", "备注", g("remark")),
            ],
        };
        self.form = Some(Form {
            title: format!("{}{}", if edit_key.is_some() { "编辑" } else { "新建" }, name),
            table,
            perm,
            edit_key,
            fields,
            error: String::new(),
        });
        self.focus_field = Field::Form(0);
        self.marked_range = None;
    }

    fn save_form(&mut self) {
        let Some(form) = self.form.clone() else { return };
        let get = |k: &str| form.fields.iter().find(|f| f.key == k)
            .map(|f| f.value.trim().to_string()).unwrap_or_default();
        let getb = |k: &str| get(k) == "是";
        if form.table == "batches" {
            if get("item_code").is_empty() {
                if let Some(f) = &mut self.form { f.error = "请先点选物料（编码或名称搜索）".into(); }
                return;
            }
            let mut raw = self.data.raw.clone();
            let mut counters = self.data.counters.clone();
            match upsert_batch(&mut raw, &mut counters, form.edit_key.as_deref(),
                               &get("id"), &get("item_code"), &get("manufacturing_date"),
                               &get("expiry_date"), &get("supplier"), &get("description"),
                               getb("disabled")) {
                Err(e) => { if let Some(f) = &mut self.form { f.error = e; } }
                Ok(bid) => match save_data(&self.data, &raw, &counters) {
                    Ok(_) => {
                        self.form = None;
                        self.focus_field = Field::Search;
                        self.notice = format!("批次 {bid} 已保存");
                        self.data = load_data();
                        self.refilter();
                    }
                    Err(e) if e == "EXTERNAL_CHANGED" => {
                        self.form = None;
                        self.focus_field = Field::Search;
                        self.data = load_data();
                        self.refilter();
                        self.notice = "数据已被 Go 版/其他程序更新，已刷新最新数据，请重新操作（未覆盖对方数据）".into();
                    }
                    Err(e) => { if let Some(f) = &mut self.form { f.error = e; } }
                },
            }
            return;
        }
        let mut raw = self.data.raw.clone();
        let mut counters = self.data.counters.clone();
        let rows = raw.entry(form.table.to_string()).or_default();
        let pos = form.edit_key.as_ref().and_then(|k| {
            rows.iter().position(|v| &key_of(form.table, v) == k)
        });
        let mut obj: serde_json::Map<String, Value> = pos
            .and_then(|i| rows[i].as_object().cloned())
            .unwrap_or_default();
        let set = |obj: &mut serde_json::Map<String, Value>, k: &str, v: Value| {
            if v == Value::String(String::new()) {
                obj.remove(k);
            } else {
                obj.insert(k.to_string(), v);
            }
        };
        let err = |this: &mut Self, msg: String| {
            if let Some(f) = &mut this.form {
                f.error = msg;
            }
        };
        match form.table {
            "items" => {
                let (code, name) = (get("code"), get("name"));
                if code.is_empty() || name.is_empty() {
                    return err(self, "物料编码和名称必填".into());
                }
                if pos.is_none() && rows.iter().any(|v| s(v, "code") == code) {
                    return err(self, format!("物料编码 {code} 已存在"));
                }
                if let Some(i) = pos {
                    obj.insert("code".into(), Value::String(s(&rows[i], "code")));
                } else {
                    obj.insert("code".into(), Value::String(code));
                    obj.insert("created_at".into(), Value::String(now_str()));
                }
                set(&mut obj, "name", Value::String(name));
                set(&mut obj, "group", Value::String(if get("group").is_empty() { "原材料".into() } else { get("group") }));
                set(&mut obj, "category", Value::String(get("category")));
                set(&mut obj, "uom", Value::String(if get("uom").is_empty() { "个".into() } else { get("uom") }));
                set(&mut obj, "spec", Value::String(get("spec")));
                if let Ok(n) = get("min_stock").parse::<f64>() {
                    if n != 0.0 { obj.insert("min_stock".into(), serde_json::json!(n)); }
                }
                if let Ok(n) = get("shelf_life_days").parse::<i64>() {
                    if n != 0 { obj.insert("shelf_life_days".into(), serde_json::json!(n)); }
                }
                obj.insert("has_batch".into(), Value::Bool(getb("has_batch")));
                obj.insert("disabled".into(), Value::Bool(getb("disabled")));
                obj.insert("valuation_method".into(), Value::String("Moving Average".into()));
                obj.insert("modified_at".into(), Value::String(now_str()));
            }
            "warehouses" => {
                let name = get("name");
                if name.is_empty() {
                    return err(self, "仓库名称必填".into());
                }
                if pos.is_none() && rows.iter().any(|v| s(v, "name") == name) {
                    return err(self, format!("仓库「{name}」已存在"));
                }
                let parent = get("parent");
                if !parent.is_empty() && !rows.iter().any(|v| s(v, "name") == parent) {
                    return err(self, format!("上级仓库「{parent}」不存在"));
                }
                if let Some(i) = pos {
                    obj.insert("name".into(), Value::String(s(&rows[i], "name")));
                } else {
                    obj.insert("name".into(), Value::String(name));
                    obj.insert("created_at".into(), Value::String(now_str()));
                }
                set(&mut obj, "parent", Value::String(parent));
                set(&mut obj, "type", Value::String(get("type")));
                obj.insert("is_group".into(), Value::Bool(getb("is_group")));
                obj.insert("disabled".into(), Value::Bool(getb("disabled")));
                obj.insert("modified_at".into(), Value::String(now_str()));
            }
            "people" => {
                let name = get("name");
                if name.is_empty() {
                    return err(self, "姓名必填".into());
                }
                if rows.iter().enumerate().any(|(i, v)| {
                    Some(i) != pos && s(v, "name") == name
                        && !v.get("disabled").and_then(|x| x.as_bool()).unwrap_or(false)
                }) {
                    return err(self, format!("人员 {name} 已存在"));
                }
                if pos.is_none() {
                    let n = counters.get("PER").and_then(|x| x.as_i64()).unwrap_or(0) + 1;
                    counters.insert("PER".into(), serde_json::json!(n));
                    obj.insert("id".into(), Value::String(format!("PER-{n:04}")));
                }
                set(&mut obj, "name", Value::String(name));
                set(&mut obj, "dept", Value::String(get("dept")));
                set(&mut obj, "role", Value::String(get("role")));
                set(&mut obj, "phone", Value::String(get("phone")));
                let perms: Vec<Value> = PERMS.iter()
                    .filter(|(k, _)| getb(&format!("perm_{k}")))
                    .map(|(k, _)| Value::String(k.to_string()))
                    .collect();
                if perms.is_empty() {
                    obj.remove("permissions");
                } else {
                    obj.insert("permissions".into(), Value::Array(perms));
                }
                if !get("password").is_empty() {
                    obj.insert("password_hash".into(), Value::String(hash_password(&get("password"))));
                }
                obj.remove("password");
                if getb("disabled") {
                    obj.insert("disabled".into(), Value::Bool(true));
                } else {
                    obj.remove("disabled");
                }
            }
            "customers" => {
                let name = get("name");
                if name.is_empty() {
                    return err(self, "客户名称必填".into());
                }
                if rows.iter().enumerate().any(|(i, v)| {
                    Some(i) != pos && s(v, "name") == name
                        && !v.get("disabled").and_then(|x| x.as_bool()).unwrap_or(false)
                }) {
                    return err(self, format!("客户 {name} 已存在"));
                }
                if pos.is_none() {
                    let n = counters.get("CUS").and_then(|x| x.as_i64()).unwrap_or(0) + 1;
                    counters.insert("CUS".into(), serde_json::json!(n));
                    obj.insert("id".into(), Value::String(format!("CUS-{n:04}")));
                }
                for k in ["name", "contact", "phone", "address", "salesman", "shipping", "freight"] {
                    set(&mut obj, k, Value::String(get(k)));
                }
                if getb("disabled") {
                    obj.insert("disabled".into(), Value::Bool(true));
                } else {
                    obj.remove("disabled");
                }
            }
            _ => { // equipment
                let (code, name) = (get("code"), get("name"));
                if code.is_empty() || name.is_empty() {
                    return err(self, "设备编号和名称必填".into());
                }
                if rows.iter().enumerate().any(|(i, v)| Some(i) != pos && s(v, "code") == code) {
                    return err(self, format!("设备编号 {code} 已存在"));
                }
                if pos.is_none() {
                    let n = counters.get("EQP").and_then(|x| x.as_i64()).unwrap_or(0) + 1;
                    counters.insert("EQP".into(), serde_json::json!(n));
                    obj.insert("id".into(), Value::String(format!("EQP-{n:04}")));
                    obj.insert("created_at".into(), Value::String(now_str()));
                }
                for k in ["code", "name", "kind", "model", "manufacturer", "location", "status",
                          "purchase_date", "responsible", "last_calibration", "last_maint", "remark"] {
                    set(&mut obj, k, Value::String(get(k)));
                }
                for k in ["calibration_cycle", "maint_cycle"] {
                    if let Ok(n) = get(k).parse::<i64>() {
                        if n != 0 { obj.insert(k.into(), serde_json::json!(n)); }
                    }
                }
                // recompute 下次日期（同 Go 版）
                let lc = get("last_calibration");
                let cc = get("calibration_cycle").parse::<i64>().unwrap_or(0);
                if !lc.is_empty() {
                    set(&mut obj, "next_calibration", Value::String(add_days(&lc, cc)));
                }
                let lm = get("last_maint");
                let mc = get("maint_cycle").parse::<i64>().unwrap_or(0);
                if !lm.is_empty() {
                    set(&mut obj, "next_maint", Value::String(add_days(&lm, mc)));
                }
                obj.insert("modified_at".into(), Value::String(now_str()));
            }
        }
        match pos {
            Some(i) => rows[i] = Value::Object(obj),
            None => rows.push(Value::Object(obj)),
        }
        match save_data(&self.data, &raw, &counters) {
            Ok(_) => {
                self.form = None;
                self.focus_field = Field::Search;
                self.notice = "已保存，与 Go 版共用同一数据库".into();
                self.data = load_data();
                self.refilter();
            }
            Err(e) if e == "EXTERNAL_CHANGED" => {
                self.form = None;
                self.focus_field = Field::Search;
                self.data = load_data();
                self.refilter();
                self.notice = "数据已被 Go 版/其他程序更新，已刷新最新数据，请重新操作（未覆盖对方数据）".into();
            }
            Err(e) => err(self, e),
        }
    }

    fn equipment_done(&mut self, calibrate: bool) {
        let Some(form) = self.form.clone() else { return };
        let Some(key) = form.edit_key.clone() else { return };
        let mut raw = self.data.raw.clone();
        let counters = self.data.counters.clone();
        if let Some(rows) = raw.get_mut("equipment") {
            if let Some(v) = rows.iter_mut().find(|v| key_of("equipment", v) == key) {
                if let Some(obj) = v.as_object_mut() {
                    let today = today_str();
                    if calibrate {
                        let cycle = obj.get("calibration_cycle").and_then(|x| x.as_i64()).unwrap_or(0);
                        obj.insert("last_calibration".into(), Value::String(today.clone()));
                        obj.insert("next_calibration".into(), Value::String(add_days(&today, cycle)));
                    } else {
                        let cycle = obj.get("maint_cycle").and_then(|x| x.as_i64()).unwrap_or(0);
                        obj.insert("last_maint".into(), Value::String(today.clone()));
                        obj.insert("next_maint".into(), Value::String(add_days(&today, cycle)));
                    }
                    obj.insert("modified_at".into(), Value::String(now_str()));
                }
            }
        }
        match save_data(&self.data, &raw, &counters) {
            Ok(_) => {
                self.form = None;
                self.focus_field = Field::Search;
                self.notice = if calibrate { "已完成校准，下次日期已推算".into() }
                    else { "已完成保养，下次日期已推算".into() };
                self.data = load_data();
                self.refilter();
            }
            Err(e) if e == "EXTERNAL_CHANGED" => {
                self.form = None;
                self.data = load_data();
                self.refilter();
                self.notice = "数据已被其他程序更新，已刷新，请重新操作".into();
            }
            Err(e) => {
                if let Some(f) = &mut self.form {
                    f.error = e;
                }
            }
        }
    }


    fn usable_warehouses(&self) -> Vec<String> {
        self.data.raw.get("warehouses").map(|rows| rows.iter()
            .filter(|v| !fbool(v, "is_group") && !fbool(v, "disabled"))
            .map(|v| s(v, "name")).collect()).unwrap_or_default()
    }

    fn open_se_form(&mut self, purpose: &str) {
        if !self.has_perm("stockentries") {
            self.notice = format!("操作人 {} 没有库存单据权限，请在基础信息-人员里开通", self.operator);
            return;
        }
        let whs = self.usable_warehouses();
        let pick = |want: &str| if whs.iter().any(|w| w == want) { want.to_string() }
            else { whs.first().cloned().unwrap_or_default() };
        let line = SeLineUi {
            qty: "1".into(),
            source: pick("原材料仓"),
            target: pick(if purpose == "Material Transfer" { "成品仓" } else { "原材料仓" }),
            ..Default::default()
        };
        self.se_form = Some(SeFormUi { purpose: purpose.into(), lines: vec![line],
            remarks: String::new(), error: String::new() });
        self.focus_field = Field::Se(0, 0);
        self.marked_range = None;
    }

    fn submit_se(&mut self) {
        let Some(form) = self.se_form.clone() else { return };
        let mut lines: Vec<SeInputLine> = Vec::new();
        for (i, l) in form.lines.iter().enumerate() {
            let code = if !l.item_code.is_empty() { l.item_code.clone() } else { l.code_q.trim().to_string() };
            if code.is_empty() {
                if let Some(f) = &mut self.se_form { f.error = format!("第{}行请先点选物料", i + 1); }
                return;
            }
            let qty: f64 = l.qty.trim().parse().unwrap_or(0.0);
            lines.push(SeInputLine {
                item_code: code, qty,
                source_warehouse: l.source.clone(),
                target_warehouse: l.target.clone(),
                batch_no: l.batch.trim().to_string(),
                mfg_date: String::new(),
                expiry_date: l.expiry.trim().to_string(),
            });
        }
        let mut raw = self.data.raw.clone();
        let mut counters = self.data.counters.clone();
        match create_stock_entry(&mut raw, &mut counters, &form.purpose, &form.remarks, &lines) {
            Err(e) => { if let Some(f) = &mut self.se_form { f.error = e; } }
            Ok(id) => match save_data(&self.data, &raw, &counters) {
                Ok(_) => {
                    self.se_form = None;
                    self.focus_field = Field::Search;
                    self.notice = format!("{}单 {id} 已提交过账，台账已追加", purpose_cn(&form.purpose));
                    self.data = load_data();
                    self.refilter();
                }
                Err(e) if e == "EXTERNAL_CHANGED" => {
                    self.se_form = None;
                    self.focus_field = Field::Search;
                    self.data = load_data();
                    self.refilter();
                    self.notice = "数据已被 Go 版/其他程序更新，已刷新最新数据，请重新操作（未覆盖对方数据）".into();
                }
                Err(e) => { if let Some(f) = &mut self.se_form { f.error = e; } }
            },
        }
    }

    fn do_reverse(&mut self, id: &str) {
        if !self.has_perm("stockentries") {
            self.notice = format!("操作人 {} 没有库存单据权限，请在基础信息-人员里开通", self.operator);
            return;
        }
        let mut raw = self.data.raw.clone();
        let mut counters = self.data.counters.clone();
        match reverse_stock_entry(&mut raw, &mut counters, id) {
            Err(e) => { self.notice = e; self.se_confirm_reverse = false; }
            Ok(rev) => match save_data(&self.data, &raw, &counters) {
                Ok(_) => {
                    self.se_detail = None;
                    self.se_confirm_reverse = false;
                    self.notice = format!("单据 {id} 已冲销，冲销单 {rev} 已生成反向台账");
                    self.data = load_data();
                    self.refilter();
                }
                Err(e) if e == "EXTERNAL_CHANGED" => {
                    self.se_detail = None;
                    self.se_confirm_reverse = false;
                    self.data = load_data();
                    self.refilter();
                    self.notice = "数据已被 Go 版/其他程序更新，已刷新最新数据，请重新操作（未覆盖对方数据）".into();
                }
                Err(e) => { self.notice = e; self.se_confirm_reverse = false; }
            },
        }
    }

    fn se_input(&self, field: Field, value: &str, placeholder: &str, w: f32, cx: &mut Context<Self>) -> gpui::AnyElement {
        let active = self.focus_field == field;
        let shown = if value.is_empty() { placeholder.to_string() } else { value.to_string() };
        let entity: Entity<Self> = cx.entity();
        let focus = self.focus.clone();
        div()
            .id(SharedString::from(format!("se-in-{value}-{placeholder}-{w}")))
            .relative().w(px(w)).flex_none().h(px(32.)).px_2()
            .flex().items_center().rounded_md().border_1()
            .border_color(if active { rgb(0x2563eb) } else { rgb(0xd4dce6) })
            .bg(rgb(0xffffff))
            .text_sm()
            .text_color(if value.is_empty() { rgb(0x9aa8ba) } else { rgb(0x17233a) })
            .child(div().whitespace_nowrap().overflow_hidden().text_ellipsis().child(shown))
            .when(active, |d| d.child(
                canvas(|_, _, _| {}, move |bounds, _, window, cx| {
                    window.handle_input(&focus, ElementInputHandler::new(bounds, entity.clone()), cx);
                }).absolute().inset_0()))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.focus_field = field;
                this.marked_range = None;
                window.focus(&this.focus, cx);
                cx.notify();
            }))
            .into_any_element()
    }

    fn render_se_form(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(form) = self.se_form.clone() else { return div().into_any_element() };
        let receipt = form.purpose == "Material Receipt";
        let issue = form.purpose == "Material Issue";
        let whs = self.usable_warehouses();
        let items: Vec<Value> = self.data.raw.get("items").cloned().unwrap_or_default();
        let batches: Vec<Value> = self.data.raw.get("batches").cloned().unwrap_or_default();
        let mut panel = div()
            .w(px(1020.)).max_h(px(760.)).p_5().rounded_lg().bg(rgb(0xffffff)).shadow_lg()
            .flex().flex_col().gap_3().overflow_hidden()
            .child(div().text_lg().font_weight(gpui::FontWeight::BOLD)
                .child(format!("{}单（提交后不可改，错了冲销）", purpose_cn(&form.purpose))))
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(if receipt {
                "编码或名称输入片段即时筛选、点选带出；批号留空自动生成，到期日留空按保质期；汇总仓不可存货。"
            } else if issue {
                "编码或名称输入片段即时筛选、点选带出；批次留空按 FEFO 先到期先出，过期批次自动跳过拦截，库存不足整单拒绝。"
            } else {
                "编码或名称输入片段即时筛选、点选带出；批次留空按 FEFO，源仓扣、目标仓加，库存不足整单拒绝。"
            }));
        // 表头
        panel = panel.child(div().flex().gap_2().text_sm().font_weight(gpui::FontWeight::BOLD)
            .text_color(rgb(0x5b6b7f))
            .child(div().w(px(190.)).flex_none().child("物料编码"))
            .child(div().w(px(250.)).flex_none().child("物料名称"))
            .child(div().w(px(80.)).flex_none().child("数量"))
            .child(div().w(px(56.)).flex_none().child("单位"))
            .when(!receipt, |d| d.child(div().w(px(120.)).flex_none().child("源仓库")))
            .when(!issue, |d| d.child(div().w(px(120.)).flex_none().child("目标仓库")))
            .child(div().w(px(150.)).flex_none().child(if receipt { "批号(可空)" } else { "批次(空=FEFO)" }))
            .when(receipt, |d| d.child(div().w(px(120.)).flex_none().child("到期日"))));
        let mut lines_div = div().id("se-lines").flex().flex_col().gap_2()
            .max_h(px(460.)).overflow_y_scroll();
        for (i, l) in form.lines.iter().enumerate() {
            let mut row = div().flex().gap_2().items_center()
                .child(self.se_input(Field::Se(i, 0), &l.code_q, "输入编码片段", 190., cx))
                .child(self.se_input(Field::Se(i, 1), &l.name_q, "输入名称片段", 250., cx))
                .child(self.se_input(Field::Se(i, 2), &l.qty, "数量", 80., cx))
                .child(div().w(px(56.)).flex_none().text_sm().child(
                    if l.uom.is_empty() { "—".to_string() } else { l.uom.clone() }));
            // 仓库点选循环
            let wh_btn = |label: String, is_source: bool, cx: &mut Context<Self>| {
                let whs = whs.clone();
                div().id(SharedString::from(format!("se-wh-{i}-{is_source}")))
                    .w(px(120.)).flex_none().h(px(32.)).px_2().flex().items_center()
                    .rounded_md().border_1().border_color(rgb(0xd4dce6)).bg(rgb(0xf7fafc))
                    .text_sm().cursor_pointer()
                    .child(div().whitespace_nowrap().overflow_hidden().text_ellipsis()
                        .child(format!("{label} ▾")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(f) = &mut this.se_form {
                            if let Some(line) = f.lines.get_mut(i) {
                                let cur = if is_source { &line.source } else { &line.target };
                                let pos = whs.iter().position(|w| w == cur)
                                    .map(|p| (p + 1) % whs.len().max(1)).unwrap_or(0);
                                let next = whs.get(pos).cloned().unwrap_or_default();
                                if is_source { line.source = next; } else { line.target = next; }
                            }
                        }
                        cx.notify();
                    }))
            };
            if !receipt { row = row.child(wh_btn(l.source.clone(), true, cx)); }
            if !issue { row = row.child(wh_btn(l.target.clone(), false, cx)); }
            row = row.child(self.se_input(Field::Se(i, 3), &l.batch,
                if receipt { "批号" } else { "空=FEFO" }, 110., cx));
            // 已有批次点选循环（该物料批次 + 空）
            let mut batch_opts = vec![String::new()];
            for b in &batches {
                if s(b, "item_code") == l.item_code && !l.item_code.is_empty() {
                    batch_opts.push(s(b, "id"));
                }
            }
            row = row.child(
                div().id(SharedString::from(format!("se-batch-pick-{i}")))
                    .w(px(32.)).flex_none().h(px(32.)).flex().items_center().justify_center()
                    .rounded_md().bg(rgb(0xe8eef7)).cursor_pointer().child("▾")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(f) = &mut this.se_form {
                            if let Some(line) = f.lines.get_mut(i) {
                                let pos = batch_opts.iter().position(|b| b == &line.batch)
                                    .map(|p| (p + 1) % batch_opts.len()).unwrap_or(0);
                                line.batch = batch_opts[pos].clone();
                            }
                        }
                        cx.notify();
                    })));
            if receipt {
                row = row.child(self.se_input(Field::Se(i, 4), &l.expiry, "YYYY-MM-DD", 120., cx));
            }
            row = row.child(
                div().id(SharedString::from(format!("se-del-{i}")))
                    .px_2().py_1().rounded_md().bg(rgb(0xfee2e2)).text_color(rgb(0xb91c1c))
                    .cursor_pointer().child("删行")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(f) = &mut this.se_form {
                            if f.lines.len() > 1 { f.lines.remove(i); }
                        }
                        cx.notify();
                    })));
            lines_div = lines_div.child(row);
            // 选料下拉：编码/名称片段即时筛选，编码/名称分两栏
            let q_code = l.code_q.trim().to_lowercase();
            let q_name = l.name_q.trim().to_lowercase();
            let searching = (self.focus_field == Field::Se(i, 0) && !q_code.is_empty() && l.item_code != l.code_q.trim())
                || (self.focus_field == Field::Se(i, 1) && !q_name.is_empty() && l.item_name != l.name_q.trim());
            if searching {
                let matches: Vec<Value> = items.iter()
                    .filter(|v| !fbool(v, "disabled"))
                    .filter(|v| {
                        (q_code.is_empty() || s(v, "code").to_lowercase().contains(&q_code))
                            && (q_name.is_empty() || s(v, "name").to_lowercase().contains(&q_name)
                                || l.item_name == l.name_q.trim())
                    })
                    .take(8).cloned().collect();
                let mut dd = div().ml(px(8.)).w(px(620.)).rounded_md().border_1()
                    .border_color(rgb(0xd4dce6)).bg(rgb(0xffffff)).flex().flex_col()
                    .shadow_md();
                if matches.is_empty() {
                    dd = dd.child(div().px_3().py_2().text_sm().text_color(rgb(0x9aa8ba))
                        .child("无匹配物料，换个片段试试"));
                }
                for (j, v) in matches.iter().enumerate() {
                    let (code, name, uom) = (s(v, "code"), s(v, "name"), s(v, "uom"));
                    dd = dd.child(
                        div().id(SharedString::from(format!("se-pick-{i}-{j}")))
                            .flex().gap_2().px_3().py_2().cursor_pointer().text_sm()
                            .hover(|d| d.bg(rgb(0xeef4ff)))
                            .child(div().w(px(190.)).flex_none().whitespace_nowrap()
                                .overflow_hidden().text_ellipsis().child(code.clone()))
                            .child(div().flex_1().whitespace_nowrap().overflow_hidden()
                                .text_ellipsis().child(name.clone()))
                            .child(div().w(px(56.)).flex_none().child(uom.clone()))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(f) = &mut this.se_form {
                                    if let Some(line) = f.lines.get_mut(i) {
                                        line.item_code = code.clone();
                                        line.item_name = name.clone();
                                        line.uom = uom.clone();
                                        line.code_q = code.clone();
                                        line.name_q = name.clone();
                                        line.batch.clear();
                                    }
                                }
                                this.focus_field = Field::Se(i, 2);
                                window.focus(&this.focus, cx);
                                cx.notify();
                            })));
                }
                lines_div = lines_div.child(dd);
            }
        }
        panel = panel.child(lines_div);
        panel = panel.child(
            div().flex().gap_3().items_center()
                .child(div().id("se-add").px_4().py_2().rounded_md().bg(rgb(0xe8eef7))
                    .cursor_pointer().child("＋ 添加一行")
                    .on_click(cx.listener(|this, _, _, cx| {
                        let whs = this.usable_warehouses();
                        if let Some(f) = &mut this.se_form {
                            let last = f.lines.last().cloned().unwrap_or_default();
                            f.lines.push(SeLineUi { qty: "1".into(),
                                source: if last.source.is_empty() { whs.first().cloned().unwrap_or_default() } else { last.source },
                                target: if last.target.is_empty() { whs.first().cloned().unwrap_or_default() } else { last.target },
                                ..Default::default() });
                        }
                        cx.notify();
                    })))
                .child(div().text_sm().text_color(rgb(0x5b6b7f)).child("备注"))
                .child(self.se_input(Field::SeRemarks, &form.remarks, "如 采购到货 / 发货 / 盘点调整", 420., cx)));
        if !form.error.is_empty() {
            panel = panel.child(div().text_sm().text_color(rgb(0xdc2626)).child(form.error.clone()));
        }
        panel = panel.child(div().flex().gap_2().justify_end()
            .child(div().id("se-cancel").px_4().py_2().rounded_md().bg(rgb(0xe8eef7))
                .cursor_pointer().child("取消")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.se_form = None;
                    this.focus_field = Field::Search;
                    cx.notify();
                })))
            .child(div().id("se-submit").px_5().py_2().rounded_md().bg(rgb(0x2563eb))
                .text_color(rgb(0xffffff)).cursor_pointer().child("提交过账")
                .on_click(cx.listener(|this, _, _, cx| { this.submit_se(); cx.notify(); }))));
        div().absolute().inset_0().bg(gpui::rgba(0x0f1c2e88))
            .flex().items_center().justify_center().child(panel).into_any_element()
    }

    fn render_se_detail(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(id) = self.se_detail.clone() else { return div().into_any_element() };
        let Some(se) = self.data.raw.get("stock_entries")
            .and_then(|rows| rows.iter().find(|v| s(v, "id") == id).cloned())
        else { return div().into_any_element() };
        let item_name = |code: &str| self.data.raw.get("items")
            .and_then(|rows| rows.iter().find(|v| s(v, "code") == code).map(|v| s(v, "name")))
            .unwrap_or_default();
        let mut panel = div()
            .w(px(900.)).max_h(px(740.)).p_5().rounded_lg().bg(rgb(0xffffff)).shadow_lg()
            .flex().flex_col().gap_3().overflow_hidden()
            .child(div().text_lg().font_weight(gpui::FontWeight::BOLD).child(format!(
                "{} · {} · {} · {}", id, purpose_cn(&s(&se, "purpose")),
                s(&se, "posting_date"), status_cn(&s(&se, "status")))))
            .when(!s(&se, "remarks").is_empty(), |d| d.child(
                div().text_sm().text_color(rgb(0x5b6b7f)).child(format!("备注：{}", s(&se, "remarks")))))
            .when(!s(&se, "is_reversal_of").is_empty(), |d| d.child(
                div().text_sm().text_color(rgb(0x5b6b7f))
                    .child(format!("本单为冲销单，冲销 {}", s(&se, "is_reversal_of")))))
            .when(!s(&se, "reversed_by").is_empty(), |d| d.child(
                div().text_sm().text_color(rgb(0x5b6b7f))
                    .child(format!("已被 {} 冲销", s(&se, "reversed_by")))));
        let mut body = div().id("se-detail-body").flex().flex_col().gap_1()
            .max_h(px(480.)).overflow_y_scroll().text_sm();
        body = body.child(div().font_weight(gpui::FontWeight::BOLD).child("明细"));
        if let Some(details) = se.get("details").and_then(|x| x.as_array()) {
            for d in details {
                body = body.child(div().flex().gap_2()
                    .child(div().w(px(190.)).flex_none().child(s(d, "item_code")))
                    .child(div().w(px(280.)).flex_none().whitespace_nowrap().overflow_hidden()
                        .text_ellipsis().child(item_name(&s(d, "item_code"))))
                    .child(div().w(px(110.)).flex_none().child(format!("{} {}", qty(d, "qty"), s(d, "uom"))))
                    .child(div().w(px(110.)).flex_none().child(s(d, "source_warehouse")))
                    .child(div().w(px(110.)).flex_none().child(s(d, "target_warehouse")))
                    .child(div().flex_1().child(s(d, "batch_no"))));
            }
        }
        body = body.child(div().font_weight(gpui::FontWeight::BOLD).child("生成的库存台账（只追加）"));
        if let Some(ledger) = self.data.raw.get("ledger") {
            for e in ledger.iter().filter(|e| s(e, "voucher_no") == id) {
                body = body.child(div().flex().gap_2()
                    .child(div().w(px(150.)).flex_none().child(s(e, "posting_time")))
                    .child(div().w(px(190.)).flex_none().child(s(e, "item_code")))
                    .child(div().w(px(110.)).flex_none().child(s(e, "warehouse")))
                    .child(div().w(px(150.)).flex_none().child(s(e, "batch_no")))
                    .child(div().w(px(90.)).flex_none().child(qty(e, "actual_qty")))
                    .child(div().flex_1().child(format!("结存 {}", qty(e, "qty_after_transaction")))));
            }
        }
        panel = panel.child(body);
        let reversible = s(&se, "status") == "Submitted" && s(&se, "work_order_id").is_empty();
        let allowed = self.has_perm("stockentries");
        let mut foot = div().flex().gap_2().justify_end().items_center();
        if s(&se, "status") == "Reversed" {
            foot = foot.child(div().text_sm().text_color(rgb(0x9aa8ba)).child("已冲销，不能重复冲销"));
        } else if !s(&se, "work_order_id").is_empty() {
            foot = foot.child(div().text_sm().text_color(rgb(0x9aa8ba))
                .child("工单单据不能直接冲销，请在工单上操作（退料/取消）"));
        } else if !allowed {
            foot = foot.child(div().text_sm().text_color(rgb(0x9aa8ba))
                .child("无库存单据权限，不能冲销"));
        }
        if reversible && allowed {
            if self.se_confirm_reverse {
                let id2 = id.clone();
                foot = foot
                    .child(div().text_sm().text_color(rgb(0xb91c1c))
                        .child(format!("确认冲销 {id}？将生成反向台账，原单标记已冲销。")))
                    .child(div().id("se-rev-yes").px_4().py_2().rounded_md().bg(rgb(0xdc2626))
                        .text_color(rgb(0xffffff)).cursor_pointer().child("确认冲销")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.do_reverse(&id2);
                            cx.notify();
                        })));
            } else {
                foot = foot.child(div().id("se-rev").px_4().py_2().rounded_md().bg(rgb(0xfee2e2))
                    .text_color(rgb(0xb91c1c)).cursor_pointer().child("冲销")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.se_confirm_reverse = true;
                        cx.notify();
                    })));
            }
        }
        foot = foot.child(div().id("se-detail-close").px_4().py_2().rounded_md().bg(rgb(0xe8eef7))
            .cursor_pointer().child("关闭")
            .on_click(cx.listener(|this, _, _, cx| {
                this.se_detail = None;
                this.se_confirm_reverse = false;
                cx.notify();
            })));
        panel = panel.child(foot);
        div().absolute().inset_0().bg(gpui::rgba(0x0f1c2e88))
            .flex().items_center().justify_center().child(panel).into_any_element()
    }

    fn render_form(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(form) = self.form.clone() else {
            return div().into_any_element();
        };
        let mut panel = div()
            .w(px(560.))
            .max_h(px(720.))
            .p_5()
            .rounded_lg()
            .bg(rgb(0xffffff))
            .shadow_lg()
            .flex()
            .flex_col()
            .gap_3()
            .overflow_hidden()
            .child(div().text_lg().font_weight(gpui::FontWeight::BOLD).child(form.title.clone()));
        for (i, f) in form.fields.iter().enumerate() {
            if !f.options.is_empty() {
                let cur = f.value.clone();
                let opts = f.options.clone();
                panel = panel.child(
                    div().flex().items_center().gap_3()
                        .child(div().w(px(150.)).flex_none().text_sm().text_color(rgb(0x5b6b7f)).child(f.label))
                        .child(
                            div()
                                .id(SharedString::from(format!("opt-{i}")))
                                .flex_1().h(px(34.)).px_3().flex().items_center()
                                .rounded_md().border_1().border_color(rgb(0xd4dce6))
                                .bg(rgb(0xf7fafc)).cursor_pointer()
                                .child(if cur.is_empty() { "（空）点选".to_string() } else { format!("{cur} ▾") })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(form) = &mut this.form {
                                        let field = &mut form.fields[i];
                                        let pos = opts.iter().position(|o| o == &field.value)
                                            .map(|p| (p + 1) % opts.len()).unwrap_or(0);
                                        field.value = opts[pos].clone();
                                    }
                                    cx.notify();
                                })),
                        ),
                );
            } else {
                let field = Field::Form(i);
                let value = if f.is_password {
                    "•".repeat(f.value.chars().count())
                } else {
                    f.value.clone()
                };
                panel = panel.child(
                    div().flex().items_center().gap_3()
                        .child(div().w(px(150.)).flex_none().text_sm().text_color(rgb(0x5b6b7f)).child(f.label))
                        .child(div().flex_1().child(self.input_box(field, "", &value, "", cx))),
                );
            }
            // 批次表单选料：编码/名称片段即时筛选，两栏点选带出
            if form.table == "batches" && (f.key == "item_code" || f.key == "item_name")
                && self.focus_field == Field::Form(i) && !f.value.trim().is_empty() {
                let q = f.value.trim().to_lowercase();
                let by_code = f.key == "item_code";
                let matches: Vec<Value> = self.data.raw.get("items").cloned().unwrap_or_default()
                    .into_iter()
                    .filter(|v| !fbool(v, "disabled"))
                    .filter(|v| if by_code {
                        s(v, "code").to_lowercase().contains(&q) && s(v, "code") != f.value.trim()
                    } else {
                        s(v, "name").to_lowercase().contains(&q) && s(v, "name") != f.value.trim()
                    })
                    .take(6).collect();
                if !matches.is_empty() {
                    let mut dd = div().ml(px(162.)).rounded_md().border_1()
                        .border_color(rgb(0xd4dce6)).bg(rgb(0xffffff)).flex().flex_col().shadow_md();
                    for (j, v) in matches.iter().enumerate() {
                        let (code, name) = (s(v, "code"), s(v, "name"));
                        dd = dd.child(
                            div().id(SharedString::from(format!("batch-pick-{i}-{j}")))
                                .flex().gap_2().px_3().py_2().cursor_pointer().text_sm()
                                .hover(|d| d.bg(rgb(0xeef4ff)))
                                .child(div().w(px(160.)).flex_none().whitespace_nowrap()
                                    .overflow_hidden().text_ellipsis().child(code.clone()))
                                .child(div().flex_1().whitespace_nowrap().overflow_hidden()
                                    .text_ellipsis().child(name.clone()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(form) = &mut this.form {
                                        for field in form.fields.iter_mut() {
                                            if field.key == "item_code" { field.value = code.clone(); }
                                            if field.key == "item_name" { field.value = name.clone(); }
                                        }
                                    }
                                    cx.notify();
                                })));
                    }
                    panel = panel.child(dd);
                }
            }
        }
        if !form.error.is_empty() {
            panel = panel.child(div().text_sm().text_color(rgb(0xdc2626)).child(form.error.clone()));
        }
        let mut foot = div().flex().gap_2().justify_end();
        if form.table == "equipment" && form.edit_key.is_some() {
            foot = foot
                .child(div().id("eq-cal").px_4().py_2().rounded_md().bg(rgb(0xe8eef7))
                    .cursor_pointer().child("完成校准")
                    .on_click(cx.listener(|this, _, _, cx| { this.equipment_done(true); cx.notify(); })))
                .child(div().id("eq-maint").px_4().py_2().rounded_md().bg(rgb(0xe8eef7))
                    .cursor_pointer().child("完成保养")
                    .on_click(cx.listener(|this, _, _, cx| { this.equipment_done(false); cx.notify(); })));
        }
        foot = foot
            .child(div().id("form-cancel").px_4().py_2().rounded_md().bg(rgb(0xe8eef7))
                .cursor_pointer().child("取消")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.form = None;
                    this.focus_field = Field::Search;
                    cx.notify();
                })))
            .child(div().id("form-save").px_5().py_2().rounded_md().bg(rgb(0x2563eb))
                .text_color(rgb(0xffffff)).cursor_pointer().child("保存")
                .on_click(cx.listener(|this, _, _, cx| { this.save_form(); cx.notify(); })));
        panel = panel.child(foot);
        div()
            .absolute()
            .inset_0()
            .bg(gpui::rgba(0x0f1c2e88))
            .flex()
            .items_center()
            .justify_center()
            .child(panel)
            .into_any_element()
    }

    fn render_login(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(0xeef2f7))
            .child(
                div()
                    .w(px(380.))
                    .p_6()
                    .rounded_lg()
                    .bg(rgb(0xffffff))
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(div().text_2xl().font_weight(gpui::FontWeight::BOLD).child("荃鼎制造库存 ERP"))
                    .child(div().text_sm().text_color(rgb(0x5b6b7f)).child("Rust + GPUI 原生版 v0.4.0"))
                    .child(self.input_box(Field::Name, "姓名", &self.name_input.clone(), "输入姓名", cx))
                    .child(self.input_box(Field::Password, "登录密码", &self.password_input.clone(), "输入密码", cx))
                    .when(!self.message.is_empty(), |d| {
                        d.child(div().text_sm().text_color(rgb(0xdc2626)).child(self.message.clone()))
                    })
                    .child(
                        div()
                            .id("login-btn")
                            .h(px(40.))
                            .rounded_md()
                            .bg(rgb(0x2563eb))
                            .text_color(rgb(0xffffff))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .child("登录")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.try_login();
                                cx.notify();
                            })),
                    )
                    .child(div().text_xs().text_color(rgb(0x9aa8ba)).child(format!("数据库：{}", self.data.db_path))),
            )
    }

    fn render_dashboard(&self) -> impl IntoElement {
        let label = |t: &str| -> &'static str { match t {
            "items" => "物料", "warehouses" => "仓库", "batches" => "批次", "boms" => "BOM",
            "notices" => "生产通知单", "work_orders" => "工单", "stock_entries" => "库存单据",
            "ledger" => "库存台账", "equipment" => "设备", "people" => "人员",
            "customers" => "客户", "templates" => "表单模板", _ => "其他",
        } };
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(div().text_xl().font_weight(gpui::FontWeight::BOLD).child("仪表台"))
            .child(
                div().flex().flex_wrap().gap_3().children(self.data.counts.iter().map(|(t, n)| {
                    div()
                        .w(px(160.))
                        .p_4()
                        .rounded_lg()
                        .bg(rgb(0xffffff))
                        .border_1()
                        .border_color(rgb(0xe2e8f2))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(label(t)))
                        .child(div().text_2xl().font_weight(gpui::FontWeight::BOLD).child(n.to_string()))
                })),
            )
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(format!(
                "与 Go 版共用数据库 {}：物料/仓库/批次/人员/客户/设备可写，库存单据可入库/出库/调拨/冲销，BOM/通知单下一批。",
                self.data.db_path
            )))
    }

    fn render_module(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(module) = self.current_module().cloned() else {
            return div().child("暂无数据").into_any_element();
        };
        let rows = module.rows.clone();
        let entity: Entity<Self> = cx.entity();
        let can_edit = self.writable().is_some() || self.nav == 6;
        let nav_now = self.nav;
        let cols = module.cols.clone();
        let filtered = self.filtered.clone();
        let total = filtered.len();
        let cell = |text: String, w: f32| {
            div()
                .w(px(w))
                .flex_none()
                .pr_2()
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(text)
        };
        let mut root = div()
            .flex()
            .flex_col()
            .gap_3()
            .size_full()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(div().text_xl().font_weight(gpui::FontWeight::BOLD).child(module.title))
                    .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(format!(
                        "共 {total} 条{}",
                        if self.nav == 6 { " · 点行看明细/冲销" }
                        else if self.writable().is_some() { " · 点行编辑" }
                        else { " · 只读（下一批可写）" }
                    )))
                    .when(self.writable().is_some(), |d| {
                        let (_, perm, name) = self.writable().unwrap();
                        let allowed = self.has_perm(perm);
                        d.child(
                            div()
                                .id("new-btn")
                                .px_4().py_1().rounded_md()
                                .bg(if allowed { rgb(0x2563eb) } else { rgb(0xb9c6d8) })
                                .text_color(rgb(0xffffff))
                                .cursor_pointer()
                                .child(format!("＋ 新建{name}"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_form(None);
                                    window.focus(&this.focus, cx);
                                    cx.notify();
                                })),
                        )
                    })
                    .when(self.nav == 6, |d| {
                        let allowed = self.has_perm("stockentries");
                        let mut d = d;
                        for (purpose, label, color) in [
                            ("Material Receipt", "＋ 入库", 0x2563ebu32),
                            ("Material Issue", "＋ 出库", 0x0f766e),
                            ("Material Transfer", "＋ 调拨", 0x475569),
                        ] {
                            d = d.child(
                                div()
                                    .id(SharedString::from(format!("se-new-{purpose}")))
                                    .px_4().py_1().rounded_md()
                                    .bg(if allowed { rgb(color) } else { rgb(0xb9c6d8) })
                                    .text_color(rgb(0xffffff))
                                    .cursor_pointer()
                                    .child(label)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.open_se_form(purpose);
                                        window.focus(&this.focus, cx);
                                        cx.notify();
                                    })),
                            );
                        }
                        d
                    }),
            );
        if !self.notice.is_empty() {
            root = root.child(div().text_sm().text_color(rgb(0x166534)).child(self.notice.clone()));
        }
        if self.nav == 10 {
            root = root.child(
                div().flex().gap_2().children(["人员", "客户"].iter().enumerate().map(|(i, name)| {
                    div()
                        .id(SharedString::from(format!("basic-tab-{i}")))
                        .px_4()
                        .py_1()
                        .rounded_md()
                        .cursor_pointer()
                        .bg(if self.basic_tab == i { rgb(0x2563eb) } else { rgb(0xe8eef7) })
                        .text_color(if self.basic_tab == i { rgb(0xffffff) } else { rgb(0x17233a) })
                        .child(name.to_string())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.basic_tab = i;
                            this.search.clear();
                            this.refilter();
                            window.focus(&this.focus, cx);
                            cx.notify();
                        }))
                })),
            );
        }
        root.child(self.input_box(Field::Search, "搜索", &self.search.clone(), "输入关键词即时过滤（支持中文）", cx))
            .child(
                div()
                    .flex()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(rgb(0xe8eef7))
                    .text_sm()
                    .font_weight(gpui::FontWeight::BOLD)
                    .overflow_hidden()
                    .children(cols.iter().map(|(name, w)| cell(name.to_string(), *w))),
            )
            .child(
                uniform_list(
                    SharedString::from(format!("list-{}-{}", self.nav, self.basic_tab)),
                    total,
                    move |range, _window, _cx| {
                        range
                            .map(|r| {
                                let row = &rows[filtered[r]];
                                let key = row.key.clone();
                                let entity = entity.clone();
                                div()
                                    .id(SharedString::from(format!("row-{r}")))
                                    .when(can_edit, |d| d.cursor_pointer())
                                    .on_click(move |_, window, cx| {
                                        if can_edit && !key.is_empty() {
                                            let key = key.clone();
                                            entity.update(cx, |this, cx| {
                                                if nav_now == 6 {
                                                    this.se_detail = Some(key);
                                                    this.se_confirm_reverse = false;
                                                } else {
                                                    this.open_form(Some(key));
                                                }
                                                cx.notify();
                                            });
                                            window.refresh();
                                        }
                                    })
                                    .flex()
                                    .items_center()
                                    .px_3()
                                    .h(px(34.))
                                    .overflow_hidden()
                                    .border_b_1()
                                    .border_color(rgb(0xeef2f7))
                                    .bg(if r % 2 == 0 { rgb(0xffffff) } else { rgb(0xf7fafc) })
                                    .text_sm()
                                    .text_color(if row.dim { rgb(0x9aa8ba) } else { rgb(0x17233a) })
                                    .children(row.cells.iter().zip(cols.iter()).map(|(text, (_, w))| {
                                        div()
                                            .w(px(*w))
                                            .flex_none()
                                            .pr_2()
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .child(text.clone())
                                    }))
                            })
                            .collect()
                    },
                )
                .flex_1(),
            )
            .into_any_element()
    }

    fn render_settings(&self) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().text_xl().font_weight(gpui::FontWeight::BOLD).child("模型与设置"))
            .child(div().text_color(rgb(0x5b6b7f)).child(format!("数据库：{}", self.data.db_path)))
            .child(div().text_color(rgb(0x5b6b7f)).child(
                "GPUI 版 v0.4.0：主数据与批次可新建编辑，库存单据可入库/出库/调拨/冲销（FEFO、过期与负库存拦截照 Go 版），与 Go 版共用同一数据库；保存前自动备份到 backup/，检测到 Go 版改动先刷新不覆盖。BOM/生产通知单写操作下一批，模板与导出仍在 Go 版。",
            ))
    }
}

// ---------- 批次 / 库存单据核心（逐条对齐 Go 版 main.go） ----------
// create/reverse/upsert 在克隆上执行，成功才提交回 raw：整单拒绝、不落半单（同 Go mutate 回滚）。
const EPS: f64 = 1e-9;
fn fnum(v: &Value, k: &str) -> f64 { v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0) }
fn fbool(v: &Value, k: &str) -> bool { v.get(k).and_then(|x| x.as_bool()).unwrap_or(false) }
fn round_p(v: f64, p: i32) -> f64 { let m = 10f64.powi(p); (v * m).round() / m }
fn rows_of<'a>(raw: &'a HashMap<String, Vec<Value>>, t: &str) -> &'a [Value] {
    raw.get(t).map(|v| v.as_slice()).unwrap_or(&[])
}
fn find_in<'a>(raw: &'a HashMap<String, Vec<Value>>, t: &str, key: &str, val: &str) -> Option<&'a Value> {
    rows_of(raw, t).iter().find(|v| s(v, key) == val)
}
fn next_id(counters: &mut serde_json::Map<String, Value>, prefix: &str) -> String {
    let n = counters.get(prefix).and_then(|x| x.as_i64()).unwrap_or(0) + 1;
    counters.insert(prefix.to_string(), serde_json::json!(n));
    format!("{}-{}-{:04}", prefix, today_str().replace('-', ""), n)
}
fn set_opt(obj: &mut serde_json::Map<String, Value>, k: &str, v: &str) {
    if v.is_empty() { obj.remove(k); } else { obj.insert(k.into(), Value::String(v.into())); }
}

/// 批次新建/编辑（Go apiBatches）：批号唯一、绑定物料不可改、到期空按保质期算。
fn upsert_batch(raw: &mut HashMap<String, Vec<Value>>, counters: &mut serde_json::Map<String, Value>,
                edit_id: Option<&str>, id: &str, item_code: &str, mfg: &str, expiry: &str,
                supplier: &str, description: &str, disabled: bool) -> Result<String, String> {
    let mut r = raw.clone();
    let mut c = counters.clone();
    let out = (|| {
        let item = find_in(&r, "items", "code", item_code)
            .ok_or_else(|| format!("物料 {item_code} 不存在"))?.clone();
        let shelf = item.get("shelf_life_days").and_then(|x| x.as_i64()).unwrap_or(0);
        let (mut mfg, mut expiry) = (mfg.trim().to_string(), expiry.trim().to_string());
        if expiry.is_empty() && shelf > 0 {
            if mfg.is_empty() { mfg = today_str(); }
            expiry = add_days(&mfg, shelf);
        }
        let batches = r.entry("batches".into()).or_default();
        match edit_id {
            Some(eid) => {
                let pos = batches.iter().position(|v| s(v, "id") == eid)
                    .ok_or_else(|| format!("批次 {eid} 不存在"))?;
                let mut obj = batches[pos].as_object().cloned().unwrap_or_default();
                // 批号与绑定物料不可改（Go PUT 保留原值）
                set_opt(&mut obj, "manufacturing_date", &mfg);
                set_opt(&mut obj, "expiry_date", &expiry);
                set_opt(&mut obj, "supplier", supplier.trim());
                set_opt(&mut obj, "description", description.trim());
                obj.insert("disabled".into(), Value::Bool(disabled));
                obj.insert("modified_at".into(), Value::String(now_str()));
                batches[pos] = Value::Object(obj);
                Ok(eid.to_string())
            }
            None => {
                let mut bid = id.trim().to_string();
                if bid.is_empty() { bid = next_id(&mut c, "LOT"); }
                if batches.iter().any(|v| s(v, "id") == bid) {
                    return Err(format!("批次 {bid} 已存在"));
                }
                let mut obj = serde_json::Map::new();
                obj.insert("id".into(), Value::String(bid.clone()));
                obj.insert("item_code".into(), Value::String(item_code.into()));
                set_opt(&mut obj, "manufacturing_date", &mfg);
                set_opt(&mut obj, "expiry_date", &expiry);
                set_opt(&mut obj, "supplier", supplier.trim());
                set_opt(&mut obj, "description", description.trim());
                obj.insert("disabled".into(), Value::Bool(disabled));
                obj.insert("created_at".into(), Value::String(now_str()));
                obj.insert("modified_at".into(), Value::String(now_str()));
                batches.push(Value::Object(obj));
                Ok(bid)
            }
        }
    })()?;
    *raw = r; *counters = c;
    Ok(out)
}

fn check_warehouse_usable(raw: &HashMap<String, Vec<Value>>, name: &str) -> Result<(), String> {
    let w = find_in(raw, "warehouses", "name", name)
        .ok_or_else(|| format!("仓库「{name}」不存在"))?;
    if fbool(w, "is_group") {
        return Err(format!("「{name}」是汇总仓库，不能存货，请选具体仓库"));
    }
    if fbool(w, "disabled") {
        return Err(format!("仓库「{name}」已停用"));
    }
    Ok(())
}

fn ensure_batch(raw: &mut HashMap<String, Vec<Value>>, counters: &mut serde_json::Map<String, Value>,
                item: &Value, batch_no: &str, mfg: &str, expiry: &str) -> Result<String, String> {
    if !fbool(item, "has_batch") { return Ok(String::new()); }
    let code = s(item, "code");
    let mut bid = batch_no.trim().to_string();
    if bid.is_empty() { bid = next_id(counters, "LOT"); }
    if let Some(bt) = find_in(raw, "batches", "id", &bid) {
        if s(bt, "item_code") != code {
            return Err(format!("批次 {bid} 已属于物料 {}，不能用于 {code}", s(bt, "item_code")));
        }
        return Ok(bid);
    }
    let mfg = if mfg.trim().is_empty() { today_str() } else { mfg.trim().to_string() };
    let mut expiry = expiry.trim().to_string();
    let shelf = item.get("shelf_life_days").and_then(|x| x.as_i64()).unwrap_or(0);
    if expiry.is_empty() && shelf > 0 { expiry = add_days(&mfg, shelf); }
    let mut obj = serde_json::Map::new();
    obj.insert("id".into(), Value::String(bid.clone()));
    obj.insert("item_code".into(), Value::String(code));
    set_opt(&mut obj, "manufacturing_date", &mfg);
    set_opt(&mut obj, "expiry_date", &expiry);
    obj.insert("disabled".into(), Value::Bool(false));
    obj.insert("created_at".into(), Value::String(now_str()));
    obj.insert("modified_at".into(), Value::String(now_str()));
    raw.entry("batches".into()).or_default().push(Value::Object(obj));
    Ok(bid)
}

/// 结存（物料,仓库,批次) -> (数量, 金额, 到期日)，由台账汇总（Go computeBins 数量口径）。
fn compute_bins(raw: &HashMap<String, Vec<Value>>) -> HashMap<(String, String, String), (f64, f64, String)> {
    let mut m: HashMap<(String, String, String), (f64, f64, String)> = HashMap::new();
    for e in rows_of(raw, "ledger") {
        let key = (s(e, "item_code"), s(e, "warehouse"), s(e, "batch_no"));
        let ent = m.entry(key).or_insert_with(|| (0.0, 0.0, String::new()));
        ent.0 = round_p(ent.0 + fnum(e, "actual_qty"), 6);
        ent.1 = round_p(ent.1 + fnum(e, "stock_value_difference"), 4);
    }
    for ((_, _, batch), ent) in m.iter_mut() {
        if let Some(bt) = find_in(raw, "batches", "id", batch) {
            ent.2 = s(bt, "expiry_date");
        }
        if ent.0.abs() < EPS { ent.0 = 0.0; ent.1 = 0.0; }
    }
    m
}

/// FEFO 分配（Go allocate）：先到期先出、空到期最后、过期跳过（block_expired 时）。
fn allocate(raw: &HashMap<String, Vec<Value>>, item: &str, wh: &str, qty: f64,
            batch: &str, block_expired: bool) -> Result<Vec<(String, f64)>, String> {
    let it = find_in(raw, "items", "code", item)
        .ok_or_else(|| format!("物料 {item} 不存在"))?;
    let has_batch = fbool(it, "has_batch");
    let mut bins: Vec<(String, f64, String)> = compute_bins(raw).into_iter()
        .filter(|((code, w, b), (q, _, _))| {
            code == item && w == wh && *q > EPS && (!b.is_empty() || !has_batch)
                && (batch.is_empty() || b == batch)
        })
        .map(|((_, _, b), (q, _, exp))| (b, q, exp))
        .collect();
    bins.sort_by(|a, b| {
        match (a.2.is_empty(), b.2.is_empty()) {
            (true, false) => std::cmp::Ordering::Greater,
            (false, true) => std::cmp::Ordering::Less,
            _ => a.2.cmp(&b.2).then(a.0.cmp(&b.0)),
        }
    });
    let today = today_str();
    let mut out = Vec::new();
    let mut remain = qty;
    for (b, q, exp) in bins {
        if remain <= EPS { break; }
        if block_expired && !exp.is_empty() && exp < today { continue; }
        let take = remain.min(q);
        out.push((b, round_p(take, 6)));
        remain = round_p(remain - take, 6);
    }
    if remain > 1e-6 {
        let hint = if block_expired { "（过期批次已自动跳过）" } else { "" };
        return Err(format!("库存不足：{item} 在「{wh}」可用 {}，需要 {}{hint}",
            fmt_qty(round_p(qty - remain, 6)), fmt_qty(qty)));
    }
    Ok(out)
}

/// 追加一条台账（Go postSLE，含移动平均与清仓清金额）；负库存拦截。
#[allow(clippy::too_many_arguments)]
fn post_sle(raw: &mut HashMap<String, Vec<Value>>, counters: &mut serde_json::Map<String, Value>,
            se_id: &str, purpose: &str, wo_id: &str, item: &str, wh: &str, batch: &str,
            actual: f64, rate: f64) -> Result<f64, String> {
    let (mut qty_before, mut val_before) = (0.0, 0.0);
    for e in rows_of(raw, "ledger") {
        if s(e, "item_code") == item && s(e, "warehouse") == wh && s(e, "batch_no") == batch {
            qty_before += fnum(e, "actual_qty");
            val_before += fnum(e, "stock_value_difference");
        }
    }
    let mut qty_after = round_p(qty_before + actual, 6);
    if qty_after < -1e-6 {
        return Err(format!("库存不足：{item} 在「{wh}」批次「{batch}」结存 {}，不能出 {}",
            fmt_qty(round_p(qty_before, 6)), fmt_qty(-actual)));
    }
    if qty_after < 0.0 { qty_after = 0.0; }
    #[allow(unused_assignments)]
    let (mut diff, mut in_rate, mut out_rate, mut val_rate) = (0.0, 0.0, 0.0, 0.0);
    if actual > 0.0 {
        in_rate = rate;
        diff = round_p(actual * rate, 4);
    } else {
        out_rate = rate;
        if out_rate <= 0.0 && qty_before > EPS { out_rate = val_before / qty_before; }
        diff = round_p(actual * out_rate, 4);
    }
    let mut stock_value = round_p(val_before + diff, 4);
    if qty_after == 0.0 {
        diff = round_p(-val_before, 4);
        stock_value = 0.0;
        if actual < 0.0 && -actual > EPS { out_rate = round_p(val_before / -actual, 6); }
    } else {
        val_rate = round_p(stock_value / qty_after, 6);
    }
    let n = counters.get("SLE").and_then(|x| x.as_i64()).unwrap_or(0) + 1;
    counters.insert("SLE".into(), serde_json::json!(n));
    let mut obj = serde_json::Map::new();
    obj.insert("id".into(), serde_json::json!(n));
    obj.insert("posting_time".into(), Value::String(now_str()));
    obj.insert("item_code".into(), Value::String(item.into()));
    obj.insert("warehouse".into(), Value::String(wh.into()));
    obj.insert("batch_no".into(), Value::String(batch.into()));
    obj.insert("actual_qty".into(), serde_json::json!(round_p(actual, 6)));
    obj.insert("qty_after_transaction".into(), serde_json::json!(qty_after));
    obj.insert("valuation_rate".into(), serde_json::json!(val_rate));
    obj.insert("stock_value".into(), serde_json::json!(stock_value));
    obj.insert("stock_value_difference".into(), serde_json::json!(diff));
    if round_p(in_rate, 6) != 0.0 { obj.insert("incoming_rate".into(), serde_json::json!(round_p(in_rate, 6))); }
    if round_p(out_rate, 6) != 0.0 { obj.insert("outgoing_rate".into(), serde_json::json!(round_p(out_rate, 6))); }
    obj.insert("voucher_type".into(), Value::String("Stock Entry".into()));
    obj.insert("voucher_no".into(), Value::String(se_id.into()));
    obj.insert("purpose".into(), Value::String(purpose.into()));
    set_opt(&mut obj, "work_order_id", wo_id);
    raw.entry("ledger".into()).or_default().push(Value::Object(obj));
    Ok(if actual < 0.0 { out_rate } else { in_rate })
}

#[derive(Clone, Default)]
struct SeInputLine {
    item_code: String,
    qty: f64,
    source_warehouse: String,
    target_warehouse: String,
    batch_no: String,
    mfg_date: String,
    expiry_date: String,
}

/// 新建提交库存单据（Go createStockEntry，仅入库/出库/调拨；入库 rate=0 同 Go 界面，不显示金额）。
fn create_stock_entry(raw: &mut HashMap<String, Vec<Value>>, counters: &mut serde_json::Map<String, Value>,
                      purpose: &str, remarks: &str, lines: &[SeInputLine]) -> Result<String, String> {
    let mut r = raw.clone();
    let mut c = counters.clone();
    let out = (|| {
        if lines.is_empty() { return Err("单据至少要有一行明细".to_string()); }
        let se_id = next_id(&mut c, "SE");
        let mut expanded: Vec<Value> = Vec::new();
        for ln in lines {
            let it = find_in(&r, "items", "code", &ln.item_code)
                .ok_or_else(|| format!("物料 {} 不存在", ln.item_code))?.clone();
            if fbool(&it, "disabled") { return Err(format!("物料 {} 已停用", ln.item_code)); }
            if ln.qty <= EPS { return Err(format!("物料 {} 数量必须大于 0", ln.item_code)); }
            let detail = |qty: f64, batch: &str, rate: f64| {
                let mut d = serde_json::Map::new();
                d.insert("item_code".into(), Value::String(ln.item_code.clone()));
                d.insert("qty".into(), serde_json::json!(qty));
                d.insert("uom".into(), Value::String(s(&it, "uom")));
                set_opt(&mut d, "source_warehouse", &ln.source_warehouse);
                set_opt(&mut d, "target_warehouse", &ln.target_warehouse);
                d.insert("batch_no".into(), Value::String(batch.into()));
                d.insert("rate".into(), serde_json::json!(rate));
                d.insert("amount".into(), serde_json::json!(round_p(qty * rate, 4)));
                Value::Object(d)
            };
            match purpose {
                "Material Receipt" => {
                    check_warehouse_usable(&r, &ln.target_warehouse)?;
                    let b = ensure_batch(&mut r, &mut c, &it, &ln.batch_no, &ln.mfg_date, &ln.expiry_date)?;
                    post_sle(&mut r, &mut c, &se_id, purpose, "", &ln.item_code,
                             &ln.target_warehouse, &b, ln.qty, 0.0)?;
                    let mut d = detail(ln.qty, &b, 0.0);
                    if let Some(o) = d.as_object_mut() { o.remove("source_warehouse"); }
                    expanded.push(d);
                }
                "Material Issue" => {
                    check_warehouse_usable(&r, &ln.source_warehouse)?;
                    let allocs = allocate(&r, &ln.item_code, &ln.source_warehouse, ln.qty, &ln.batch_no, true)?;
                    for (batch, q) in allocs {
                        let rate = post_sle(&mut r, &mut c, &se_id, purpose, "", &ln.item_code,
                                            &ln.source_warehouse, &batch, -q, 0.0)?;
                        let mut d = detail(q, &batch, round_p(rate, 6));
                        if let Some(o) = d.as_object_mut() { o.remove("target_warehouse"); }
                        expanded.push(d);
                    }
                }
                "Material Transfer" => {
                    check_warehouse_usable(&r, &ln.source_warehouse)?;
                    check_warehouse_usable(&r, &ln.target_warehouse)?;
                    if ln.source_warehouse == ln.target_warehouse {
                        return Err(format!("物料 {} 源仓库与目标仓库不能相同", ln.item_code));
                    }
                    let allocs = allocate(&r, &ln.item_code, &ln.source_warehouse, ln.qty, &ln.batch_no, true)?;
                    for (batch, q) in allocs {
                        let rate = post_sle(&mut r, &mut c, &se_id, purpose, "", &ln.item_code,
                                            &ln.source_warehouse, &batch, -q, 0.0)?;
                        post_sle(&mut r, &mut c, &se_id, purpose, "", &ln.item_code,
                                 &ln.target_warehouse, &batch, q, rate)?;
                        expanded.push(detail(q, &batch, round_p(rate, 6)));
                    }
                }
                other => return Err(format!("不支持的单据类型 {other}")),
            }
        }
        let mut se = serde_json::Map::new();
        se.insert("id".into(), Value::String(se_id.clone()));
        se.insert("purpose".into(), Value::String(purpose.into()));
        se.insert("posting_date".into(), Value::String(today_str()));
        se.insert("status".into(), Value::String("Submitted".into()));
        se.insert("details".into(), Value::Array(expanded));
        set_opt(&mut se, "remarks", remarks.trim());
        se.insert("created_at".into(), Value::String(now_str()));
        r.entry("stock_entries".into()).or_default().push(Value::Object(se));
        Ok(se_id)
    })()?;
    *raw = r; *counters = c;
    Ok(out)
}

/// 冲销（Go reverseStockEntry）：原台账逆序反向追加；已冲销/工单单据拦截。
fn reverse_stock_entry(raw: &mut HashMap<String, Vec<Value>>, counters: &mut serde_json::Map<String, Value>,
                       id: &str) -> Result<String, String> {
    let mut r = raw.clone();
    let mut c = counters.clone();
    let out = (|| {
        let orig = find_in(&r, "stock_entries", "id", id)
            .ok_or_else(|| format!("单据 {id} 不存在"))?.clone();
        if s(&orig, "status") == "Reversed" {
            return Err(format!("单据 {id} 已冲销，不能重复冲销"));
        }
        if !s(&orig, "work_order_id").is_empty() {
            return Err(format!("工单单据 {id} 不能直接冲销，请在工单上操作（退料/取消）"));
        }
        let purpose = s(&orig, "purpose");
        let rev_id = next_id(&mut c, "SE");
        let entries: Vec<Value> = rows_of(&r, "ledger").iter()
            .filter(|e| s(e, "voucher_no") == id).cloned().collect();
        for e in entries.iter().rev() {
            let actual = fnum(e, "actual_qty");
            if actual > 0.0 {
                post_sle(&mut r, &mut c, &rev_id, &purpose, "", &s(e, "item_code"),
                         &s(e, "warehouse"), &s(e, "batch_no"), -actual, 0.0)
                    .map_err(|err| format!("冲销失败：{err}（该批库存可能已被消耗）"))?;
            } else {
                post_sle(&mut r, &mut c, &rev_id, &purpose, "", &s(e, "item_code"),
                         &s(e, "warehouse"), &s(e, "batch_no"), -actual, fnum(e, "outgoing_rate"))?;
            }
        }
        let mut rev = serde_json::Map::new();
        rev.insert("id".into(), Value::String(rev_id.clone()));
        rev.insert("purpose".into(), Value::String(purpose));
        rev.insert("posting_date".into(), Value::String(today_str()));
        rev.insert("status".into(), Value::String("Submitted".into()));
        rev.insert("is_reversal_of".into(), Value::String(id.into()));
        rev.insert("details".into(), orig.get("details").cloned().unwrap_or(Value::Array(vec![])));
        rev.insert("remarks".into(), Value::String(format!("冲销 {id}")));
        rev.insert("created_at".into(), Value::String(now_str()));
        r.entry("stock_entries".into()).or_default().push(Value::Object(rev));
        if let Some(rows) = r.get_mut("stock_entries") {
            if let Some(o) = rows.iter_mut().find(|v| s(v, "id") == id) {
                if let Some(obj) = o.as_object_mut() {
                    obj.insert("status".into(), Value::String("Reversed".into()));
                    obj.insert("reversed_by".into(), Value::String(rev_id.clone()));
                }
            }
        }
        Ok(rev_id)
    })()?;
    *raw = r; *counters = c;
    Ok(out)
}

// ---------- 存储层（对齐 Go 版 storage.go） ----------
fn hash_str(s: &str) -> String {
    let mut h = Sha256::new();
    h.update(s.as_bytes());
    hex::encode(h.finalize())
}
fn key_of(table: &str, v: &Value) -> String {
    match table {
        "items" => s(v, "code"),
        "warehouses" => s(v, "name"),
        _ => match v.get("id") {
            Some(Value::Number(n)) => n.to_string(),
            _ => s(v, "id"),
        },
    }
}
fn today_str() -> String {
    let days = (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64
        + 8 * 3600)
        / 86400;
    // civil from days (Howard Hinnant)
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dd = doy - (153 * mp + 2) / 5 + 1;
    let mm = if mp < 10 { mp + 3 } else { mp - 9 };
    let yy = if mm <= 2 { y + 1 } else { y };
    format!("{yy:04}-{mm:02}-{dd:02}")
}
fn now_str() -> String {
    let secs = (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64
        + 8 * 3600)
        .rem_euclid(86400);
    format!("{} {:02}:{:02}:{:02}", today_str(), secs / 3600, secs % 3600 / 60, secs % 60)
}
fn add_days(date: &str, days: i64) -> String {
    if date.len() != 10 || days <= 0 {
        return String::new();
    }
    let (y, m, d) = (
        date[0..4].parse::<i64>().unwrap_or(0),
        date[5..7].parse::<i64>().unwrap_or(0),
        date[8..10].parse::<i64>().unwrap_or(0),
    );
    // days from civil
    let yy = if m <= 2 { y - 1 } else { y };
    let era = if yy >= 0 { yy } else { yy - 399 } / 400;
    let yoe = yy - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let total = era * 146097 + doe - 719468 + days;
    let z = total + 719468;
    let era2 = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe2 = z - era2 * 146097;
    let yoe2 = (doe2 - doe2 / 1460 + doe2 / 36524 - doe2 / 146096) / 365;
    let y2 = yoe2 + era2 * 400;
    let doy2 = doe2 - (365 * yoe2 + yoe2 / 4 - yoe2 / 100);
    let mp2 = (5 * doy2 + 2) / 153;
    let dd = doy2 - (153 * mp2 + 2) / 5 + 1;
    let mm = if mp2 < 10 { mp2 + 3 } else { mp2 - 9 };
    let y3 = if mm <= 2 { y2 + 1 } else { y2 };
    format!("{y3:04}-{mm:02}-{dd:02}")
}
fn hash_password(pw: &str) -> String {
    let seed = format!(
        "{}-{}-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
        std::process::id(),
        pw.len()
    );
    let salt = &hash_str(&seed)[..16];
    let salt_bytes = hex::decode(salt).unwrap_or_default();
    let mut h = Sha256::new();
    h.update(&salt_bytes);
    h.update(pw.as_bytes());
    format!("{salt}:{}", hex::encode(h.finalize()))
}

/// 保存：并发检测 -> 写前每日备份 -> 事务增量写（同 Go 版）
fn save_data(data: &Data, new_raw: &HashMap<String, Vec<Value>>,
             counters: &serde_json::Map<String, Value>) -> Result<HashMap<String, HashMap<String, String>>, String> {
    let path = db_path();
    let mut conn = rusqlite::Connection::open(&path).map_err(|e| format!("打开数据库失败：{e}"))?;
    conn.busy_timeout(std::time::Duration::from_millis(5000)).ok();
    conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;")
        .map_err(|e| format!("数据库设置失败：{e}"))?;
    // 并发检测：库中哈希与载入时不一致 = Go 版/其他程序已改动
    for t in TABLES {
        let mut hm: HashMap<String, String> = HashMap::new();
        if let Ok(mut stmt) = conn.prepare(&format!("SELECT k, v FROM {t}")) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            }) {
                for r in rows.flatten() {
                    hm.insert(r.0, hash_str(&r.1));
                }
            }
        }
        if &hm != data.hashes.get(t).unwrap_or(&HashMap::new()) {
            return Err("EXTERNAL_CHANGED".into());
        }
    }
    // 写前每日备份（当天已有不重复）
    if let Some(dir) = path.parent() {
        let bak_dir = dir.join("backup");
        let _ = std::fs::create_dir_all(&bak_dir);
        let bak = bak_dir.join(format!("qd_erp_{}.db", today_str()));
        if !bak.exists() {
            let _ = conn.execute("VACUUM INTO ?1", [bak.display().to_string()]);
        }
    }
    let tx = conn.transaction().map_err(|e| {
        if e.to_string().contains("locked") || e.to_string().contains("busy") {
            "数据库被占用（Go 版正在写入），稍等几秒再保存".to_string()
        } else {
            format!("开启事务失败：{e}")
        }
    })?;
    let mut new_hashes: HashMap<String, HashMap<String, String>> = HashMap::new();
    for t in TABLES {
        let rows = new_raw.get(t).cloned().unwrap_or_default();
        let old = data.hashes.get(t).cloned().unwrap_or_default();
        let mut cur: HashMap<String, String> = HashMap::new();
        for v in &rows {
            let k = key_of(t, v);
            let text = serde_json::to_string(v).unwrap_or_default();
            let h = hash_str(&text);
            cur.insert(k.clone(), h.clone());
            if old.get(&k) != Some(&h) {
                tx.execute(
                    &format!("INSERT INTO {t}(k,v) VALUES(?1,?2) ON CONFLICT(k) DO UPDATE SET v=excluded.v"),
                    rusqlite::params![k, text],
                )
                .map_err(|e| format!("写入 {t} 失败：{e}"))?;
            }
        }
        for k in old.keys() {
            if !cur.contains_key(k) {
                tx.execute(&format!("DELETE FROM {t} WHERE k=?1"), [k])
                    .map_err(|e| format!("删除 {t}/{k} 失败：{e}"))?;
            }
        }
        new_hashes.insert(t.to_string(), cur);
    }
    let counters_text = serde_json::to_string(&Value::Object(counters.clone())).unwrap_or_default();
    for (k, v) in [("company", data.company.clone()), ("counters", counters_text)] {
        tx.execute(
            "INSERT INTO meta(k,v) VALUES(?1,?2) ON CONFLICT(k) DO UPDATE SET v=excluded.v",
            rusqlite::params![k, v],
        )
        .map_err(|e| format!("写入 meta 失败：{e}"))?;
    }
    tx.commit().map_err(|e| {
        if e.to_string().contains("locked") || e.to_string().contains("busy") {
            "数据库被占用（Go 版正在写入），稍等几秒再保存".to_string()
        } else {
            format!("提交失败：{e}")
        }
    })?;
    Ok(new_hashes)
}

// ---------- 主数据表单 ----------
#[derive(Clone)]
struct FormField {
    key: &'static str,
    label: &'static str,
    value: String,
    options: Vec<String>, // 非空=点选循环下拉
    is_bool: bool,
    is_password: bool,
}
#[derive(Clone)]
struct Form {
    title: String,
    table: &'static str,
    perm: &'static str,
    edit_key: Option<String>,
    fields: Vec<FormField>,
    error: String,
}
fn ff(key: &'static str, label: &'static str, value: String) -> FormField {
    FormField { key, label, value, options: Vec::new(), is_bool: false, is_password: false }
}
fn ffo(key: &'static str, label: &'static str, value: String, options: Vec<String>) -> FormField {
    FormField { key, label, value, options, is_bool: false, is_password: false }
}
fn ffb(key: &'static str, label: &'static str, on: bool) -> FormField {
    FormField { key, label, value: if on { "是".into() } else { "否".into() },
        options: vec!["是".into(), "否".into()], is_bool: true, is_password: false }
}
const PERMS: [(&str, &str); 13] = [
    ("admin", "管理员"), ("items", "物料"), ("warehouses", "仓库"), ("batches", "批次"),
    ("boms", "BOM"), ("workorders", "通知单/工单"), ("stockentries", "库存单据"),
    ("equipment", "设备"), ("basic", "基础信息"), ("templates", "表单模板"),
    ("model", "模型与设置"), ("delete", "删除"), ("export", "导出"),
];

// ---------- IME 中文输入（GPUI EntityInputHandler） ----------
fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}
fn byte_from_utf16(s: &str, utf16_off: usize) -> usize {
    let mut count = 0;
    for (i, ch) in s.char_indices() {
        if count >= utf16_off {
            return i;
        }
        count += ch.len_utf16();
    }
    s.len()
}

impl EntityInputHandler for Erp {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        _adjusted: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let text = self.field_text().clone();
        let start = byte_from_utf16(&text, range.start);
        let end = byte_from_utf16(&text, range.end).max(start);
        Some(text[start..end].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let len = utf16_len(self.field_text());
        Some(UTF16Selection { range: len..len, reversed: false })
    }

    fn marked_text_range(&self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked_range.clone()
    }

    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.marked_range = None;
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cur = self.field_text().clone();
        let (start, end) = match range {
            Some(r) => (byte_from_utf16(&cur, r.start), byte_from_utf16(&cur, r.end)),
            None => match &self.marked_range {
                Some(m) => (m.start.min(cur.len()), m.end.min(cur.len())),
                None => (cur.len(), cur.len()),
            },
        };
        let end = end.max(start).min(cur.len());
        let start = start.min(end);
        let new = format!("{}{}{}", &cur[..start], text, &cur[end..]);
        *self.field_text() = new;
        self.marked_range = None;
        self.after_text_change();
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        _new_selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cur = self.field_text().clone();
        let (start, end) = match range {
            Some(r) => (byte_from_utf16(&cur, r.start), byte_from_utf16(&cur, r.end)),
            None => match &self.marked_range {
                Some(m) => (m.start.min(cur.len()), m.end.min(cur.len())),
                None => (cur.len(), cur.len()),
            },
        };
        let end = end.max(start).min(cur.len());
        let start = start.min(end);
        let new = format!("{}{}{}", &cur[..start], new_text, &cur[end..]);
        *self.field_text() = new;
        self.marked_range = if new_text.is_empty() {
            None
        } else {
            Some(start..start + new_text.len())
        };
        self.after_text_change();
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _range: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        // IME 候选窗定位到输入框下方
        Some(Bounds::new(
            gpui::point(element_bounds.left(), element_bounds.bottom()),
            size(px(1.), px(1.)),
        ))
    }

    fn character_index_for_point(
        &mut self,
        _point: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(utf16_len(self.field_text()))
    }
}

impl Render for Erp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div()
            .size_full()
            .font_family("Microsoft YaHei")
            .bg(rgb(0xf4f7fb))
            .text_color(rgb(0x17233a))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key));
        if !self.logged_in {
            return root.child(self.render_login(cx)).into_any_element();
        }
        let nav = self.nav;
        let sidebar = div()
            .w(px(190.))
            .h_full()
            .bg(rgb(0x132238))
            .text_color(rgb(0xdbe6f5))
            .flex()
            .flex_col()
            .p_3()
            .gap_1()
            .child(div().px_2().py_3().text_lg().font_weight(gpui::FontWeight::BOLD).text_color(rgb(0xffffff)).child("荃鼎 ERP"))
            .children(NAV.iter().enumerate().map(|(i, name)| {
                div()
                    .id(SharedString::from(format!("nav-{i}")))
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .cursor_pointer()
                    .bg(if i == nav { rgb(0x2563eb) } else { rgb(0x132238) })
                    .text_color(rgb(0xffffff))
                    .child(name.to_string())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.nav = i;
                        this.search.clear();
                        this.marked_range = None;
                        this.focus_field = Field::Search;
                        this.refilter();
                        window.focus(&this.focus, cx);
                        cx.notify();
                    }))
            }))
            .child(div().flex_1())
            .child(div().px_2().text_xs().text_color(rgb(0x8fa6c4)).child(format!(
                "操作人：{}",
                if self.operator.is_empty() { "（未设密码）" } else { &self.operator }
            )))
            .child(div().px_2().text_xs().text_color(rgb(0x8fa6c4)).child("GPUI v0.4.0 库存单据可写"));
        let content = match nav {
            0 => self.render_dashboard().into_any_element(),
            11 => self.render_settings().into_any_element(),
            _ => self.render_module(cx),
        };
        let form_overlay = if self.form.is_some() {
            Some(self.render_form(cx))
        } else if self.se_form.is_some() {
            Some(self.render_se_form(cx))
        } else if self.se_detail.is_some() {
            Some(self.render_se_detail(cx))
        } else {
            None
        };
        root.relative()
            .child(
                div().size_full().flex()
                    .child(sidebar)
                    .child(div().flex_1().h_full().p_5().child(content)),
            )
            .children(form_overlay)
            .into_any_element()
    }
}

fn main() {
    application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("荃鼎制造库存 ERP（GPUI 版）".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |window, cx| {
                let view = cx.new(Erp::new);
                let focus = view.read(cx).focus.clone();
                window.focus(&focus, cx);
                view
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn write_roundtrip() {
        // QD_ERP_DB 指向 Go 版生成的测试库副本
        let data = load_data();
        assert!(data.error.is_empty(), "{}", data.error);
        let ledger_before = data.raw.get("ledger").map(|v| v.len()).unwrap_or(0);
        let mut raw = data.raw.clone();
        raw.entry("items".into()).or_default().push(serde_json::json!({
            "code": "TEST-GPUI-001", "name": "GPUI写入测试物料", "group": "原材料",
            "uom": "个", "has_batch": false, "valuation_method": "Moving Average",
            "standard_rate": 0, "disabled": false,
            "created_at": now_str(), "modified_at": now_str()
        }));
        save_data(&data, &raw, &data.counters).expect("save");
        let data2 = load_data();
        assert!(data2.raw["items"].iter().any(|v| s(v, "code") == "TEST-GPUI-001"));
        assert_eq!(data2.raw.get("ledger").map(|v| v.len()).unwrap_or(0), ledger_before);
        // 并发检测：旧 data 再写应报 EXTERNAL_CHANGED
        let err = save_data(&data, &raw, &data.counters).unwrap_err();
        assert_eq!(err, "EXTERNAL_CHANGED");
        // 备份生成
        let bak = db_path().parent().unwrap().join("backup")
            .join(format!("qd_erp_{}.db", today_str()));
        assert!(bak.exists(), "backup missing");
    }
    fn synth() -> (HashMap<String, Vec<Value>>, serde_json::Map<String, Value>) {
        let mut raw: HashMap<String, Vec<Value>> = HashMap::new();
        raw.insert("items".into(), vec![
            serde_json::json!({"code":"A","name":"凝胶","uom":"kg","has_batch":true,"shelf_life_days":365,"disabled":false}),
            serde_json::json!({"code":"B","name":"纸箱","uom":"个","has_batch":false,"disabled":false}),
            serde_json::json!({"code":"C","name":"电极","uom":"片","has_batch":true,"shelf_life_days":730,"disabled":false}),
        ]);
        raw.insert("warehouses".into(), vec![
            serde_json::json!({"name":"所有仓库","is_group":true,"disabled":false}),
            serde_json::json!({"name":"原材料仓","is_group":false,"disabled":false}),
            serde_json::json!({"name":"成品仓","is_group":false,"disabled":false}),
        ]);
        for t in ["batches", "stock_entries", "ledger"] {
            raw.insert(t.into(), Vec::new());
        }
        (raw, serde_json::Map::new())
    }
    fn line(code: &str, qty: f64, src: &str, tgt: &str, batch: &str) -> SeInputLine {
        SeInputLine { item_code: code.into(), qty, source_warehouse: src.into(),
            target_warehouse: tgt.into(), batch_no: batch.into(),
            mfg_date: String::new(), expiry_date: String::new() }
    }
    fn bin_qty(raw: &HashMap<String, Vec<Value>>, code: &str, wh: &str, batch: &str) -> f64 {
        compute_bins(raw).get(&(code.into(), wh.into(), batch.into()))
            .map(|b| b.0).unwrap_or(0.0)
    }

    #[test]
    fn stock_flow() {
        let (mut raw, mut counters) = synth();
        // 批次新建：到期空按保质期算；批号唯一；编辑不改绑定物料
        let bid = upsert_batch(&mut raw, &mut counters, None, "NEAR", "A",
            "2027-01-01", "", "供应商甲", "", false).unwrap();
        assert_eq!(bid, "NEAR");
        let bt = find_in(&raw, "batches", "id", "NEAR").unwrap().clone();
        assert_eq!(s(&bt, "expiry_date"), "2028-01-01");
        assert_eq!(s(&bt, "supplier"), "供应商甲");
        assert!(upsert_batch(&mut raw, &mut counters, None, "NEAR", "A",
            "", "", "", "", false).is_err(), "批号重复应拦截");
        upsert_batch(&mut raw, &mut counters, Some("NEAR"), "NEAR", "C",
            "2027-01-01", "2028-01-01", "供应商乙", "", false).unwrap();
        assert_eq!(s(find_in(&raw, "batches", "id", "NEAR").unwrap(), "item_code"), "A");

        // 入库两批 + 无批次物料
        let mut far = line("A", 10.0, "", "原材料仓", "FAR");
        far.expiry_date = "2029-01-01".into();
        create_stock_entry(&mut raw, &mut counters, "Material Receipt", "测试入库", &[
            line("A", 10.0, "", "原材料仓", "NEAR"), far,
            line("B", 5.0, "", "原材料仓", ""),
        ]).unwrap();
        assert_eq!(bin_qty(&raw, "A", "原材料仓", "NEAR"), 10.0);
        assert_eq!(bin_qty(&raw, "B", "原材料仓", ""), 5.0);
        // 汇总仓不可存货
        assert!(create_stock_entry(&mut raw, &mut counters, "Material Receipt", "",
            &[line("B", 1.0, "", "所有仓库", "")]).unwrap_err().contains("汇总仓库"));
        // 批次已属于其他物料拦截
        upsert_batch(&mut raw, &mut counters, None, "C-LOT", "C", "", "2030-01-01", "", "", false).unwrap();
        assert!(create_stock_entry(&mut raw, &mut counters, "Material Receipt", "",
            &[line("A", 1.0, "", "原材料仓", "C-LOT")]).is_err());

        // FEFO 出库 12：先扣 NEAR 10，再扣 FAR 2
        let issue_id = create_stock_entry(&mut raw, &mut counters, "Material Issue", "",
            &[line("A", 12.0, "原材料仓", "", "")]).unwrap();
        assert_eq!(bin_qty(&raw, "A", "原材料仓", "NEAR"), 0.0);
        assert_eq!(bin_qty(&raw, "A", "原材料仓", "FAR"), 8.0);
        let se = find_in(&raw, "stock_entries", "id", &issue_id).unwrap().clone();
        let details = se["details"].as_array().unwrap();
        assert_eq!(details.len(), 2, "FEFO 应拆两行");
        assert_eq!(s(&details[0], "batch_no"), "NEAR");
        assert_eq!(fnum(&details[0], "qty"), 10.0);
        assert_eq!(s(&details[1], "batch_no"), "FAR");

        // 库存不足整单拒绝：多行第二行不足，第一行也不落账
        let ledger_len = raw["ledger"].len();
        let err = create_stock_entry(&mut raw, &mut counters, "Material Issue", "", &[
            line("B", 5.0, "原材料仓", "", ""),
            line("A", 999.0, "原材料仓", "", ""),
        ]).unwrap_err();
        assert!(err.contains("库存不足"), "{err}");
        assert_eq!(raw["ledger"].len(), ledger_len, "整单拒绝不落半单");
        assert_eq!(bin_qty(&raw, "B", "原材料仓", ""), 5.0);

        // 过期批次拦截：指定过期批出库拒绝；未指定时跳过过期批
        let mut exp = line("A", 5.0, "", "原材料仓", "EXPIRED");
        exp.expiry_date = "2020-01-01".into();
        create_stock_entry(&mut raw, &mut counters, "Material Receipt", "", &[exp]).unwrap();
        let err = create_stock_entry(&mut raw, &mut counters, "Material Issue", "",
            &[line("A", 5.0, "原材料仓", "", "EXPIRED")]).unwrap_err();
        assert!(err.contains("库存不足"), "{err}");
        // 可用（未过期）只有 FAR 8，出 10 应拒绝（过期 5 不算可用）
        assert!(create_stock_entry(&mut raw, &mut counters, "Material Issue", "",
            &[line("A", 10.0, "原材料仓", "", "")]).is_err());
        assert_eq!(bin_qty(&raw, "A", "原材料仓", "EXPIRED"), 5.0);

        // 调拨：源仓扣、目标仓加；同仓拒绝
        create_stock_entry(&mut raw, &mut counters, "Material Transfer", "",
            &[line("A", 3.0, "原材料仓", "成品仓", "")]).unwrap();
        assert_eq!(bin_qty(&raw, "A", "原材料仓", "FAR"), 5.0);
        assert_eq!(bin_qty(&raw, "A", "成品仓", "FAR"), 3.0);
        assert!(create_stock_entry(&mut raw, &mut counters, "Material Transfer", "",
            &[line("A", 1.0, "原材料仓", "原材料仓", "")]).is_err());

        // 冲销出库单还原库存；已冲销不可再冲
        reverse_stock_entry(&mut raw, &mut counters, &issue_id).unwrap();
        assert_eq!(bin_qty(&raw, "A", "原材料仓", "NEAR"), 10.0);
        assert_eq!(bin_qty(&raw, "A", "原材料仓", "FAR"), 7.0); // 5 + 冲销回 2
        assert_eq!(s(find_in(&raw, "stock_entries", "id", &issue_id).unwrap(), "status"), "Reversed");
        assert!(reverse_stock_entry(&mut raw, &mut counters, &issue_id)
            .unwrap_err().contains("已冲销"));
        // 工单类单据不可直接冲销
        raw.entry("stock_entries".into()).or_default().push(serde_json::json!({
            "id":"SE-WO-1","purpose":"Material Transfer for Manufacture",
            "posting_date":today_str(),"status":"Submitted","work_order_id":"WO-1","details":[]}));
        assert!(reverse_stock_entry(&mut raw, &mut counters, "SE-WO-1")
            .unwrap_err().contains("工单单据"));

        // 台账等于结存：每物料×仓库×批次台账和 = 结存，且最后一条 qty_after = 结存
        let bins = compute_bins(&raw);
        let mut sums: HashMap<(String, String, String), f64> = HashMap::new();
        let mut last_after: HashMap<(String, String, String), f64> = HashMap::new();
        for e in &raw["ledger"] {
            let k = (s(e, "item_code"), s(e, "warehouse"), s(e, "batch_no"));
            *sums.entry(k.clone()).or_default() += fnum(e, "actual_qty");
            last_after.insert(k, fnum(e, "qty_after_transaction"));
        }
        for (k, (q, _, _)) in &bins {
            assert!((sums[k] - q).abs() < 1e-6, "台账和≠结存 {k:?}");
            assert!((last_after[k] - q).abs() < 1e-6, "qty_after≠结存 {k:?}");
            assert!(*q >= -1e-9, "负库存 {k:?}");
        }
    }

    #[test]
    fn stock_flow_db() {
        // QD_ERP_DB 指向种子库副本：批次+入库+FEFO出库+冲销落库后重读核对
        let data = load_data();
        assert!(data.error.is_empty(), "{}", data.error);
        let mut raw = data.raw.clone();
        let mut counters = data.counters.clone();
        for (code, name) in [("TEST-GPUI-SE-A", "GPUI单据测试物料")] {
            raw.entry("items".into()).or_default().push(serde_json::json!({
                "code": code, "name": name, "group": "原材料", "uom": "kg",
                "has_batch": true, "shelf_life_days": 365, "disabled": false,
                "valuation_method": "Moving Average", "standard_rate": 0,
                "created_at": now_str(), "modified_at": now_str()
            }));
        }
        upsert_batch(&mut raw, &mut counters, None, "TEST-GPUI-LOT-1", "TEST-GPUI-SE-A",
            &today_str(), "", "测试供应商", "", false).unwrap();
        let mut far = line("TEST-GPUI-SE-A", 10.0, "", "原材料仓", "TEST-GPUI-LOT-2");
        far.expiry_date = "2030-01-01".into();
        let receipt = create_stock_entry(&mut raw, &mut counters, "Material Receipt",
            "GPUI v0.4.0 测试入库", &[
                line("TEST-GPUI-SE-A", 10.0, "", "原材料仓", "TEST-GPUI-LOT-1"), far,
            ]).unwrap();
        let issue = create_stock_entry(&mut raw, &mut counters, "Material Issue",
            "GPUI v0.4.0 测试出库", &[line("TEST-GPUI-SE-A", 12.0, "原材料仓", "", "")]).unwrap();
        assert_eq!(bin_qty(&raw, "TEST-GPUI-SE-A", "原材料仓", "TEST-GPUI-LOT-1"), 0.0);
        assert_eq!(bin_qty(&raw, "TEST-GPUI-SE-A", "原材料仓", "TEST-GPUI-LOT-2"), 8.0);
        reverse_stock_entry(&mut raw, &mut counters, &issue).unwrap();
        assert_eq!(bin_qty(&raw, "TEST-GPUI-SE-A", "原材料仓", "TEST-GPUI-LOT-1"), 10.0);
        save_data(&data, &raw, &counters).expect("save");
        let data2 = load_data();
        assert!(find_in(&data2.raw, "stock_entries", "id", &receipt).is_some());
        assert_eq!(s(find_in(&data2.raw, "stock_entries", "id", &issue).unwrap(), "status"), "Reversed");
        assert_eq!(bin_qty(&data2.raw, "TEST-GPUI-SE-A", "原材料仓", "TEST-GPUI-LOT-1"), 10.0);
        assert_eq!(bin_qty(&data2.raw, "TEST-GPUI-SE-A", "原材料仓", "TEST-GPUI-LOT-2"), 10.0);
        let bak = db_path().parent().unwrap().join("backup")
            .join(format!("qd_erp_{}.db", today_str()));
        assert!(bak.exists(), "backup missing");
    }

}
