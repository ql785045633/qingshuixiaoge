// 荃鼎制造库存 ERP — Rust + GPUI 原生版 v0.2.0
// 只读接现有 qd_erp.db（Go 版 SQLite，每集合一张表 k/v JSON 行），不改生产数据。
// v0.2.0：固定列宽防漂移、IME 中文输入、全模块只读列表+搜索。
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
    RowData { cells, search, dim }
}

fn load_data() -> Data {
    let path = db_path();
    let mut d = Data { db_path: path.display().to_string(), ..Default::default() };
    d.modules = (0..12).map(|_| None).collect();
    if !path.exists() {
        d.error = format!("未找到数据库 {}，请把本程序放到 Go 版 exe 同目录（与 qd_erp.db 同目录）再打开。", d.db_path);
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
    let load = |t: &str| -> Vec<Value> {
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
        out
    };
    let mut all: HashMap<&str, Vec<Value>> = HashMap::new();
    for t in TABLES {
        let rows = load(t);
        d.counts.push((t.to_string(), rows.len()));
        all.insert(t, rows);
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
        rows: Rc::new(all["items"].iter().map(|v| row(vec![
            s(v, "code"), s(v, "name"), s(v, "uom"), s(v, "group"), s(v, "category"), s(v, "spec"),
        ], v.get("disabled").and_then(|x| x.as_bool()).unwrap_or(false))).collect()),
    });
    // 仓库
    d.modules[2] = Some(Module {
        title: "仓库",
        cols: vec![("仓库名称", 260.), ("上级仓库", 220.), ("类型", 160.), ("汇总仓", 90.), ("状态", 90.)],
        rows: Rc::new(all["warehouses"].iter().map(|v| {
            let dis = v.get("disabled").and_then(|x| x.as_bool()).unwrap_or(false);
            row(vec![s(v, "name"), s(v, "parent"), s(v, "type"),
                if v.get("is_group").and_then(|x| x.as_bool()).unwrap_or(false) { "是".into() } else { "否".into() },
                if dis { "停用".into() } else { "启用".into() }], dis)
        }).collect()),
    });
    // 批次
    d.modules[3] = Some(Module {
        title: "批次",
        cols: vec![("批号", 200.), ("物料编码", 170.), ("物料名称", 360.), ("生产日期", 120.), ("到期日", 120.), ("供应商", 180.)],
        rows: Rc::new(all["batches"].iter().map(|v| row(vec![
            s(v, "id"), s(v, "item_code"), name_of(&s(v, "item_code")),
            s(v, "manufacturing_date"), s(v, "expiry_date"), s(v, "supplier"),
        ], v.get("disabled").and_then(|x| x.as_bool()).unwrap_or(false))).collect()),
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
        rows: Rc::new(all["stock_entries"].iter().map(|v| row(vec![
            s(v, "id"), purpose_cn(&s(v, "purpose")), s(v, "posting_date"), status_cn(&s(v, "status")),
            v.get("details").and_then(|x| x.as_array()).map(|a| a.len().to_string()).unwrap_or_default(),
            s(v, "work_order_id"), s(v, "remarks"),
        ], s(v, "status") == "Reversed")).collect()),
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
            row(vec![s(v, "code"), s(v, "name"), s(v, "kind"), s(v, "model"), s(v, "status"),
                s(v, "responsible"), next], s(v, "status") != "在用")
        }).collect()),
    });
    // 基础信息：人员 / 客户
    d.basic = vec![
        Module {
            title: "人员",
            cols: vec![("姓名", 160.), ("部门", 160.), ("岗位", 160.), ("电话", 180.), ("状态", 90.)],
            rows: Rc::new(all["people"].iter().map(|v| {
                let dis = v.get("disabled").and_then(|x| x.as_bool()).unwrap_or(false);
                row(vec![s(v, "name"), s(v, "dept"), s(v, "role"), s(v, "phone"),
                    if dis { "停用".into() } else { "启用".into() }], dis)
            }).collect()),
        },
        Module {
            title: "客户",
            cols: vec![("客户名称", 300.), ("联系人", 140.), ("电话", 180.), ("默认业务员", 130.), ("状态", 90.)],
            rows: Rc::new(all["customers"].iter().map(|v| {
                let dis = v.get("disabled").and_then(|x| x.as_bool()).unwrap_or(false);
                row(vec![s(v, "name"), s(v, "contact"), s(v, "phone"), s(v, "salesman"),
                    if dis { "停用".into() } else { "启用".into() }], dis)
            }).collect()),
        },
    ];
    d.modules[10] = d.basic.first().cloned();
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
}

struct Erp {
    data: Rc<Data>,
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
        let data = Rc::new(load_data());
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
                    .child(div().text_sm().text_color(rgb(0x5b6b7f)).child("Rust + GPUI 原生版 v0.2.0（只读）"))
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
                "数据只读接 {}，GPUI 版暂不写回生产数据，录入请用 Go 版。",
                self.data.db_path
            )))
    }

    fn render_module(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(module) = self.current_module().cloned() else {
            return div().child("暂无数据").into_any_element();
        };
        let rows = module.rows.clone();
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
                    .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(format!("共 {total} 条 · 只读"))),
            );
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
                                div()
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
            .child(div().text_color(rgb(0x5b6b7f)).child(format!("数据库（只读）：{}", self.data.db_path)))
            .child(div().text_color(rgb(0x5b6b7f)).child(
                "GPUI 版 v0.2.0 为只读查看版：全模块列表与搜索已补齐，录入、单据、模板与导出仍在 Go 版操作。",
            ))
    }
}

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
            .child(div().px_2().text_xs().text_color(rgb(0x8fa6c4)).child("GPUI v0.2.0 只读版"));
        let content = match nav {
            0 => self.render_dashboard().into_any_element(),
            11 => self.render_settings().into_any_element(),
            _ => self.render_module(cx),
        };
        root.flex()
            .child(sidebar)
            .child(div().flex_1().h_full().p_5().child(content))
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
