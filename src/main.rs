// 荃鼎制造库存 ERP — Rust + GPUI 原生版 v0.1.0（原型验证）
// 只读接现有 qd_erp.db（Go 版 v2.2.5 的 SQLite，每集合一张表 k/v JSON 行），不改生产数据。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gpui::{
    div, prelude::*, px, rgb, size, uniform_list, App, Bounds, Context, FocusHandle, KeyDownEvent,
    SharedString, Window, WindowBounds, WindowOptions,
};
use gpui_platform::application;
use sha2::{Digest, Sha256};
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

#[derive(Clone, Default)]
struct Item {
    code: String,
    name: String,
    uom: String,
    group: String,
    category: String,
    spec: String,
    disabled: bool,
}

#[derive(Default)]
struct Data {
    items: Vec<Item>,
    counts: Vec<(String, usize)>,
    people: Vec<(String, String, bool)>, // 姓名, password_hash, disabled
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

fn load_data() -> Data {
    let path = db_path();
    let mut d = Data { db_path: path.display().to_string(), ..Default::default() };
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
    for t in TABLES {
        let n: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))
            .unwrap_or(0);
        d.counts.push((t.to_string(), n as usize));
    }
    if let Ok(mut stmt) = conn.prepare("SELECT v FROM items ORDER BY rowid") {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
            for row in rows.flatten() {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&row) {
                    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
                    d.items.push(Item {
                        code: s("code"),
                        name: s("name"),
                        uom: s("uom"),
                        group: s("group"),
                        category: s("category"),
                        spec: s("spec"),
                        disabled: v.get("disabled").and_then(|x| x.as_bool()).unwrap_or(false),
                    });
                }
            }
        }
    }
    if let Ok(mut stmt) = conn.prepare("SELECT v FROM people ORDER BY rowid") {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
            for row in rows.flatten() {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&row) {
                    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
                    d.people.push((
                        s("name"),
                        s("password_hash"),
                        v.get("disabled").and_then(|x| x.as_bool()).unwrap_or(false),
                    ));
                }
            }
        }
    }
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
    name_input: String,
    password_input: String,
    search: String,
    filtered: Rc<Vec<usize>>,
    focus_field: Field,
    focus: FocusHandle,
    message: String,
}

impl Erp {
    fn new(cx: &mut Context<Self>) -> Self {
        let data = Rc::new(load_data());
        let need_login = data.people.iter().any(|(_, h, dis)| !h.is_empty() && !dis);
        let filtered = Rc::new((0..data.items.len()).collect());
        Self {
            logged_in: !need_login && data.error.is_empty(),
            operator: String::new(),
            nav: 0,
            name_input: String::new(),
            password_input: String::new(),
            search: String::new(),
            filtered,
            focus_field: Field::Name,
            focus: cx.focus_handle(),
            message: data.error.clone(),
            data,
        }
    }

    fn refilter(&mut self) {
        let q = self.search.trim().to_lowercase();
        let idx: Vec<usize> = self
            .data
            .items
            .iter()
            .enumerate()
            .filter(|(_, it)| {
                q.is_empty()
                    || it.code.to_lowercase().contains(&q)
                    || it.name.to_lowercase().contains(&q)
                    || it.group.contains(&q)
                    || it.category.contains(&q)
                    || it.spec.to_lowercase().contains(&q)
            })
            .map(|(i, _)| i)
            .collect();
        self.filtered = Rc::new(idx);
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
        let ks = &ev.keystroke;
        let target = match self.focus_field {
            Field::Name => &mut self.name_input,
            Field::Password => &mut self.password_input,
            Field::Search => &mut self.search,
        };
        match ks.key.as_str() {
            "backspace" => {
                target.pop();
            }
            "enter" => {
                if !self.logged_in {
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
            _ => {
                if let Some(ch) = &ks.key_char {
                    if !ks.modifiers.control && !ks.modifiers.platform {
                        target.push_str(ch);
                    }
                }
            }
        }
        if self.focus_field == Field::Search {
            self.refilter();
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
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(label.to_string()))
            .child(
                div()
                    .id(SharedString::from(format!("input-{label}")))
                    .h(px(38.))
                    .px_3()
                    .flex()
                    .items_center()
                    .rounded_md()
                    .border_1()
                    .border_color(if active { rgb(0x2563eb) } else { rgb(0xd4dce6) })
                    .bg(rgb(0xffffff))
                    .text_color(if value.is_empty() { rgb(0x9aa8ba) } else { rgb(0x17233a) })
                    .child(shown)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.focus_field = field;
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
                    .child(div().text_sm().text_color(rgb(0x5b6b7f)).child("Rust + GPUI 原生版 v0.1.0（原型验证）"))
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
                "数据只读接 {}，本版为 GPUI 路线验证，未写回生产数据。",
                self.data.db_path
            )))
    }

    fn render_items(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let items = self.data.items.clone();
        let filtered = self.filtered.clone();
        let total = filtered.len();
        div()
            .flex()
            .flex_col()
            .gap_3()
            .size_full()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(div().text_xl().font_weight(gpui::FontWeight::BOLD).child("物料"))
                    .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(format!("共 {total} 条（虚拟滚动）"))),
            )
            .child(self.input_box(Field::Search, "搜索编码 / 名称 / 物料组 / 类别 / 规格", &self.search.clone(), "输入关键词即时过滤", cx))
            .child(
                div()
                    .flex()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(rgb(0xe8eef7))
                    .text_sm()
                    .font_weight(gpui::FontWeight::BOLD)
                    .child(div().w(px(180.)).child("物料编码"))
                    .child(div().flex_1().child("物料名称"))
                    .child(div().w(px(70.)).child("单位"))
                    .child(div().w(px(140.)).child("物料组"))
                    .child(div().w(px(180.)).child("类别"))
                    .child(div().w(px(160.)).child("规格")),
            )
            .child(
                uniform_list("items-list", total, move |range, _window, _cx| {
                    range
                        .map(|row| {
                            let it = &items[filtered[row]];
                            div()
                                .flex()
                                .items_center()
                                .px_3()
                                .h(px(34.))
                                .border_b_1()
                                .border_color(rgb(0xeef2f7))
                                .bg(if row % 2 == 0 { rgb(0xffffff) } else { rgb(0xf7fafc) })
                                .text_sm()
                                .text_color(if it.disabled { rgb(0x9aa8ba) } else { rgb(0x17233a) })
                                .child(div().w(px(180.)).child(it.code.clone()))
                                .child(div().flex_1().child(it.name.clone()))
                                .child(div().w(px(70.)).child(it.uom.clone()))
                                .child(div().w(px(140.)).child(it.group.clone()))
                                .child(div().w(px(180.)).child(it.category.clone()))
                                .child(div().w(px(160.)).child(it.spec.clone()))
                        })
                        .collect()
                })
                .flex_1(),
            )
    }

    fn render_placeholder(&self) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().text_xl().font_weight(gpui::FontWeight::BOLD).child(NAV[self.nav]))
            .child(div().text_color(rgb(0x5b6b7f)).child(
                "本模块在 GPUI 版尚未实现（v0.1.0 只验证登录、框架、仪表台与物料列表）。生产使用请继续用 Go 版。",
            ))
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
                        if i == 1 {
                            this.focus_field = Field::Search;
                        }
                        window.focus(&this.focus, cx);
                        cx.notify();
                    }))
            }))
            .child(div().flex_1())
            .child(div().px_2().text_xs().text_color(rgb(0x8fa6c4)).child(format!(
                "操作人：{}",
                if self.operator.is_empty() { "（未设密码）" } else { &self.operator }
            )))
            .child(div().px_2().text_xs().text_color(rgb(0x8fa6c4)).child("GPUI v0.1.0 原型"));
        let content = match nav {
            0 => self.render_dashboard().into_any_element(),
            1 => self.render_items(cx).into_any_element(),
            _ => self.render_placeholder().into_any_element(),
        };
        root.flex()
            .child(sidebar)
            .child(div().flex_1().h_full().p_5().child(content))
            .into_any_element()
    }
}

fn main() {
    application().run(|cx: &mut App| {
        // 使用 Windows 自带微软雅黑显示中文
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
