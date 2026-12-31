// 荃鼎制造库存 ERP — Rust + GPUI 原生版 v0.11.0（一致性与关联批）
// v0.9.0：选料输入与隐藏编码一致性、NaN/inf 全面拦截、写事务内并发复检（含 counters/company）、
// 坏库/缺表/坏 JSON 明确报错、恢复备份强校验、种子原子释放、通知单行稳定 id、删除权限、
// 源仓=在制仓禁止建单、焦点失效不写背景搜索框、小窗口弹窗滚动+固定底栏、编辑物料保 category。
// 与 Go 版共用 qd_erp.db（每集合一张表 k/v JSON 行）。
// v0.6.0：主数据/批次/库存单据/BOM 可写 + 生产通知单/工单全流程（照 Go 版，台账只追加）。
// v0.8.0：四张表单模板上下两栏编辑（参数锁定）、通知单/BOM Excel 导出与 PDF 打印、
// 期初/物料 CSV 导入、台账/结存/物料 CSV 导出、备份恢复清空演示、仪表台预警、
// 预置补齐（种子库 qd_erp_seed.db 运行时读取，不进公开仓库）。
// v0.8.0 B：BOM 纸面运行时读 exe 同目录 logo.png（不进仓库，无图文字抬头回退）；
// 独立新建工单（不经生产通知单）；BOM/通知单/模板纸面按模板 mm 真比例渲染
// （1mm=3.7795px）+ 缩放档位；模型与设置导出目录 UI；无种子文件明确引导。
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

mod v070;
use v070::*;

const NAV: [&str; 13] = [
    "仪表台", "物料", "仓库", "批次", "BOM", "生产通知单", "工单", "库存单据",
    "库存结存", "库存台账", "设备管理", "基础信息", "模型与设置",
];
// 导航下标（v0.10.0 工单独立入口后）：6 工单 / 7 库存单据 / 8 结存 /
// 9 台账 / 10 设备 / 11 基础信息 / 12 设置
const NAV_WO: usize = 6;
const NAV_SE: usize = 7;
const NAV_EQUIP: usize = 10;
const NAV_BASIC: usize = 11;
const NAV_SETTINGS: usize = 12;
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
    modules: Vec<Option<Module>>, // 与 NAV 对齐，0 仪表台 / 12 设置为 None
    basic: Vec<Module>,           // 人员 / 客户
    equip: Vec<Module>,           // 设备：生产设备 / 检验设备双标签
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

/// 纸面 mm 精确缩放基准：96dpi 下 1mm = 3.7795px（100% 时纸面与真实纸张等大）。
const MM_PX: f32 = 3.7795;
const PAPER_ZOOMS: [f32; 4] = [0.7, 0.85, 1.0, 1.3];

/// 模板纸面几何：页面 mm、边距 mm、内容区与列宽 px（列宽模板值为内容区百分比，
/// 按 mm 比例换算；总和 <100 时同 PDF 口径只占相应比例，>100 时归一到内容区）。
struct PaperGeom {
    page_w_mm: f64,
    page_h_mm: f64,
    margin_l: f64,
    margin_r: f64,
    margin_t: f64,
    margin_b: f64,
    zoom: f32,
}
impl PaperGeom {
    fn mm(&self, v: f64) -> f32 { (v as f32) * MM_PX * self.zoom }
    fn page_w(&self) -> f32 { self.mm(self.page_w_mm) }
    fn page_h(&self) -> f32 { self.mm(self.page_h_mm) }
    fn content_w_mm(&self) -> f64 {
        (self.page_w_mm - self.margin_l - self.margin_r).max(10.0)
    }
    fn content_w(&self) -> f32 { self.mm(self.content_w_mm()) }
    fn content_h_mm(&self) -> f64 {
        (self.page_h_mm - self.margin_t - self.margin_b).max(10.0)
    }
    fn content_h(&self) -> f32 { self.mm(self.content_h_mm()) }
    /// 模板列宽% -> px（mm 比例：内容区 mm × 列宽% / 归一分母）。
    fn col_widths(&self, pcts: &[f64]) -> Vec<f32> {
        let sum: f64 = pcts.iter().filter(|p| **p > 0.0).sum();
        if sum <= 0.0 {
            return pcts.iter().map(|_| 0.0).collect();
        }
        let total_mm = if sum < 100.0 {
            self.content_w_mm() * sum / 100.0
        } else {
            self.content_w_mm()
        };
        pcts.iter().map(|p| self.mm(total_mm * p.max(0.0) / sum)).collect()
    }
}
fn paper_geom(tpl: &Value, zoom: f32) -> PaperGeom {
    let (page_w_mm, page_h_mm) = page_dims(&s(tpl, "page_size"));
    let (margin_l, margin_r, margin_t, margin_b) = tpl_margins(tpl);
    PaperGeom {
        page_w_mm, page_h_mm, margin_l, margin_r, margin_t, margin_b,
        zoom: if zoom > 0.0 { zoom } else { 1.0 },
    }
}

/// 纸面外壳：外框=整页 mm，内层内容区按页边距显式定位（左/上偏移 +
/// 内容宽高），不靠 padding 撑——改边距时内容区位置与列宽同步变化，
/// 在滚动容器里也不会被 flex 压缩。guide=true（模板编辑预览）时画
/// 蓝色虚线内容区标尺，边距改动一眼可见；正式纸面不画。
fn paper_shell(geom: &PaperGeom, guide: bool,
               inner: gpui::Div) -> gpui::AnyElement {
    let mut outer = div().relative().flex_none()
        .w(px(geom.page_w())).min_h(px(geom.page_h()))
        .bg(rgb(0xffffff)).shadow_md()
        .pl(px(geom.mm(geom.margin_l))).pr(px(geom.mm(geom.margin_r)))
        .pt(px(geom.mm(geom.margin_t))).pb(px(geom.mm(geom.margin_b)));
    if guide {
        outer = outer.child(
            div().absolute()
                .left(px(geom.mm(geom.margin_l)))
                .top(px(geom.mm(geom.margin_t)))
                .w(px(geom.content_w())).h(px(geom.content_h()))
                .border_1().border_dashed().border_color(rgb(0x2563eb)));
    }
    // 内层显式内容宽（页宽-左右边距）+ 最小内容高，列宽合计与之对齐；
    // 内容超一页时外框随之长高可滚动（同旧行为）。
    outer.child(div().flex_none().w(px(geom.content_w()))
        .min_h(px(geom.content_h())).flex().flex_col().child(inner))
        .into_any_element()
}

/// BOM 纸面 logo：运行时读 exe 同目录 logo.png（交付 zip 内附，不进公开仓库）。
/// 文件缺失/非 PNG/读取失败返回 None，纸面回退文字抬头。
fn load_logo_image() -> Option<std::sync::Arc<gpui::Image>> {
    let exe = std::env::current_exe().ok()?;
    let path = exe.parent()?.join("logo.png");
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 8 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    Some(std::sync::Arc::new(gpui::Image::from_bytes(
        gpui::ImageFormat::Png, bytes)))
}

/// 无种子文件时的明确引导（恢复演示/预置补齐不可用时展示）。
fn seed_missing_guidance(seed_path: &std::path::Path, db_exists: bool) -> String {
    format!(
        "未找到种子库 {}：预置物料/签名人员/设备补齐与「恢复演示数据」暂不可用。\
         请把完整交付 zip 里的 qd_erp_seed.db 放到 exe 同目录（与 qd_erp.db、logo.png 同一文件夹）后重启程序；\
         或直接用完整 zip 解压到新文件夹再打开。{}",
        seed_path.display(),
        if db_exists {
            "现有 qd_erp.db 不会被覆盖：种子只用于补齐缺失的预置项与恢复演示，已有业务数据保持不变。"
        } else {
            "同目录也没有 qd_erp.db 时，程序会先用种子库释放一份初始库；已有 qd_erp.db 时绝不覆盖。"
        })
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
    if !n.is_finite() {
        return "0".into();
    }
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
    d.modules = (0..13).map(|_| None).collect();
    // 不存在/空文件先从种子原子释放；坏库/缺表/坏 JSON 明确报错停在登录页，
    // 不静默进空系统、不免登录、也不覆盖原文件（v0.9.0）
    if let Err(e) = ensure_db_file(&path) {
        d.error = e;
        return d;
    }
    let (raw, counters, company, hashes) = match read_db_file(&path, false) {
        Ok(x) => x,
        Err(e) => {
            d.error = format!(
                "数据库读取失败，已停止进入系统（不会免登录进空系统，也不会覆盖原文件）：{e}。\
                 请先把 {} 复制一份留底，再从同目录 backup/ 里挑最近的 qd_erp_日期.db 改名为 qd_erp.db 恢复；\
                 或联系维护人员处理，不要直接删除原文件。",
                path.display());
            return d;
        }
    };
    d.counters = counters;
    d.company = company;
    d.hashes = hashes;
    let mut all: HashMap<&str, Vec<Value>> = HashMap::new();
    for t in TABLES {
        let out = raw.get(t).cloned().unwrap_or_default();
        d.counts.push((t.to_string(), out.len()));
        d.raw.insert(t.to_string(), out.clone());
        all.insert(t, out);
    }
    let item_name: HashMap<String, String> = all["items"]
        .iter()
        .map(|v| (s(v, "code"), s(v, "name")))
        .collect();
    let name_of = |code: &str| item_name.get(code).cloned().unwrap_or_default();

    // 物料
    d.modules[1] = Some(Module {
        title: "物料",
        cols: vec![("物料编码", 160.), ("物料名称", 380.), ("单位", 60.), ("物料组", 140.), ("物料类别", 160.), ("规格", 200.)],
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
        rows: Rc::new(all["boms"].iter().map(|v| row_key(vec![
            s(v, "item_code"), name_of(&s(v, "item_code")), s(v, "version"), s(v, "status"),
            if v.get("is_default").and_then(|x| x.as_bool()).unwrap_or(false) { "是".into() } else { String::new() },
            v.get("items").and_then(|x| x.as_array()).map(|a| a.len().to_string()).unwrap_or_default(),
            s(v, "customer"),
        ], !v.get("is_active").and_then(|x| x.as_bool()).unwrap_or(true), s(v, "id"))).collect()),
    });
    // 生产通知单（上下两栏页自绘清单/纸面，此处供计数与搜索）
    d.modules[5] = Some(Module {
        title: "生产通知单",
        cols: vec![("单号", 200.), ("客户", 220.), ("订单号", 180.), ("业务员", 100.), ("日期", 110.), ("产品行数", 90.), ("制表", 100.)],
        rows: Rc::new(all["notices"].iter().map(|v| row_key(vec![
            s(v, "id"), s(v, "customer"), s(v, "order_no"), s(v, "salesman"), s(v, "date"),
            v.get("lines").and_then(|x| x.as_array()).map(|a| a.len().to_string()).unwrap_or_default(),
            s(v, "maker"),
        ], false, s(v, "id"))).collect()),
    });
    // 工单（独立入口上下两栏页自绘清单/纸面，此处供计数与搜索）
    d.modules[6] = Some(Module {
        title: "工单",
        cols: vec![("工单号", 190.), ("产品编码", 160.), ("产品名称", 260.),
                   ("计划数量", 100.), ("已完工", 100.), ("状态", 90.),
                   ("通知单号", 180.), ("仓库", 140.)],
        rows: Rc::new(all["work_orders"].iter().map(|v| row_key(vec![
            s(v, "id"), s(v, "production_item"),
            name_of(&s(v, "production_item")),
            fmt_qty(fnum(v, "qty")), fmt_qty(fnum(v, "produced_qty")),
            status_cn(&s(v, "status")), s(v, "notice_id"),
            s(v, "wip_warehouse"),
        ], s(v, "status") == "Cancelled", s(v, "id"))).collect()),
    });
    // 库存单据（上下两栏页自绘清单/纸面，此处供计数与搜索）
    d.modules[7] = Some(Module {
        title: "库存单据",
        cols: vec![("单号", 210.), ("类型", 110.), ("日期", 110.), ("状态", 90.), ("明细行数", 90.), ("工单", 190.), ("备注", 260.)],
        rows: Rc::new(all["stock_entries"].iter().map(|v| row_key(vec![
            s(v, "id"), purpose_cn(&s(v, "purpose")), s(v, "posting_date"), status_cn(&s(v, "status")),
            v.get("details").and_then(|x| x.as_array()).map(|a| a.len().to_string()).unwrap_or_default(),
            s(v, "work_order_id"), s(v, "remarks"),
        ], s(v, "status") == "Reversed", s(v, "id"))).collect()),
    });
    // 库存结存：与 CSV 同口径（结存/预留/预计可用/到期日）
    let item_name2 = item_name.clone();
    let bin_rows: Vec<RowData> = bins_with_reserved(&d.raw).into_iter().map(|(code,wh,batch,actual,reserved,projected,expiry)| {
        let name=item_name2.get(&code).cloned().unwrap_or_default();
        row(vec![code,name,wh,batch,fmt_qty(actual),fmt_qty(reserved),fmt_qty(projected),expiry],false)
    }).collect();
    d.modules[8] = Some(Module {
        title: "库存结存",
        cols: vec![("物料编码", 170.), ("物料名称", 380.), ("仓库", 140.), ("批号", 180.), ("结存数量", 100.), ("预留数量", 100.), ("预计可用", 100.), ("到期日", 110.)],
        rows: Rc::new(bin_rows),
    });
    // 库存台账：最近 500 条，倒序
    let ledger = &all["ledger"];
    let start = ledger.len().saturating_sub(500);
    d.modules[9] = Some(Module {
        title: "库存台账",
        cols: vec![("时间", 160.), ("物料编码", 170.), ("物料名称", 340.), ("仓库", 140.), ("批号", 180.), ("数量", 90.), ("结存", 90.), ("凭证", 200.)],
        rows: Rc::new(ledger[start..].iter().rev().map(|v| row(vec![
            s(v, "posting_time"), s(v, "item_code"), name_of(&s(v, "item_code")), s(v, "warehouse"),
            s(v, "batch_no"), qty(v, "actual_qty"), qty(v, "qty_after_transaction"), s(v, "voucher_no"),
        ], false)).collect()),
    });
    // 设备：按类别分「生产设备 / 检验设备」双标签（各自计数/搜索/导出）
    let equip_cols = vec![("设备编号", 120.), ("设备名称", 260.), ("类别", 100.),
        ("型号", 160.), ("序列号", 160.), ("状态", 80.), ("责任人", 100.), ("下次校准/保养", 130.)];
    let equip_row = |v: &Value| {
        let next = if s(v, "kind") == "检验设备" {
            s(v, "next_calibration")
        } else {
            s(v, "next_maint")
        };
        row_key(vec![s(v, "code"), s(v, "name"), s(v, "kind"), s(v, "model"), s(v, "serial_no"),
            s(v, "status"), s(v, "responsible"), next],
            s(v, "status") != "在用", s(v, "id"))
    };
    d.equip = vec![
        Module {
            title: "生产设备",
            cols: equip_cols.clone(),
            rows: Rc::new(all["equipment"].iter()
                .filter(|v| s(v, "kind") != "检验设备")
                .map(&equip_row).collect()),
        },
        Module {
            title: "检验设备",
            cols: equip_cols,
            rows: Rc::new(all["equipment"].iter()
                .filter(|v| s(v, "kind") == "检验设备")
                .map(&equip_row).collect()),
        },
    ];
    d.modules[10] = d.equip.first().cloned();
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
            cols: vec![("客户名称", 280.), ("联系人", 130.), ("电话", 170.), ("默认业务员", 120.), ("默认付款", 220.), ("状态", 80.)],
            rows: Rc::new(all["customers"].iter().map(|v| {
                let dis = v.get("disabled").and_then(|x| x.as_bool()).unwrap_or(false);
                row_key(vec![s(v, "name"), s(v, "contact"), s(v, "phone"), s(v, "salesman"),
                    v.get("payment").and_then(|x|x.as_array()).map(|a|a.iter().filter_map(|x|x.as_str()).collect::<Vec<_>>().join("、")).unwrap_or_default(),
                    if dis { "停用".into() } else { "启用".into() }], dis, s(v, "id"))
            }).collect()),
        },
    ];
    d.modules[11] = d.basic.first().cloned();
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

fn active_customer(raw:&HashMap<String,Vec<Value>>,name:&str)->Result<Value,String>{
 let name=name.trim(); if name.is_empty(){return Err("客户必填，请从未停用客户主数据中选择".into())}
 let c=find_in(raw,"customers","name",name).ok_or_else(||format!("客户「{name}」不在客户主数据中，请先在基础信息-客户建档并从下拉选择"))?.clone();
 if fbool(&c,"disabled"){return Err(format!("客户「{name}」已停用，不能选用"))} Ok(c)}
fn active_person(raw:&HashMap<String,Vec<Value>>,name:&str,label:&str,required:bool)->Result<(),String>{
 let name=name.trim(); if name.is_empty(){if required{return Err(format!("{label}必填，请从未停用人员主数据中选择"))} return Ok(())}
 let p=rows_of(raw,"people").iter().find(|v|s(v,"name")==name).ok_or_else(||format!("{label}「{name}」不在人员主数据中，请先在基础信息-人员建档并从下拉选择"))?;
 if fbool(p,"disabled"){return Err(format!("{label}「{name}」已停用，不能选用"))} Ok(())}
fn active_item(raw:&HashMap<String,Vec<Value>>,code:&str,label:&str)->Result<Value,String>{
 let it=find_in(raw,"items","code",code).ok_or_else(||format!("{label} {code} 不在物料主数据中"))?.clone();
 if fbool(&it,"disabled"){return Err(format!("{label} {code} 已停用，不能选用"))} Ok(it)}
fn wo_is_cancelled(raw:&HashMap<String,Vec<Value>>,id:&str)->bool{
 !id.is_empty()&&find_in(raw,"work_orders","id",id).map(|w|s(w,"status")=="Cancelled").unwrap_or(false)}
fn notice_line_locked(raw:&HashMap<String,Vec<Value>>,ln:&Value)->bool{
 let id=s(ln,"work_order_id"); !id.is_empty()&&find_in(raw,"work_orders","id",&id).map(|w|s(w,"status")!="Cancelled").unwrap_or(false)}
/// 主数据删除（Go 引用限制）：物料/仓库/批次有台账或引用拦截；人员/客户/设备直接删。
fn delete_master(raw:&mut HashMap<String,Vec<Value>>,table:&str,key:&str)->Result<(),String>{
 let mut r=raw.clone();
 let exists=r.get(table).map(|rows|rows.iter().any(|v|key_of(table,v)==key)).unwrap_or(false);
 if !exists{return Err(format!("要删除的记录 {key} 不存在"))}
 match table{
  "items"=>{
   if rows_of(&r,"ledger").iter().any(|v|s(v,"item_code")==key){return Err(format!("物料 {key} 已有库存台账，不能删除，可改为停用"))}
   if rows_of(&r,"boms").iter().any(|b|s(b,"item_code")==key||bom_lines_of(b).iter().any(|l|s(l,"item_code")==key)){return Err(format!("物料 {key} 已被 BOM 引用，不能删除，可改为停用"))}
  }
  "warehouses"=>{
   if rows_of(&r,"ledger").iter().any(|v|s(v,"warehouse")==key){return Err(format!("仓库「{key}」已有库存台账，不能删除，可改为停用"))}
   if rows_of(&r,"warehouses").iter().any(|v|s(v,"parent")==key){return Err(format!("仓库「{key}」还有子仓库，不能删除"))}
  }
  "batches"=>{
   if rows_of(&r,"ledger").iter().any(|v|s(v,"batch_no")==key){return Err(format!("批次 {key} 已有库存台账，不能删除，可改为停用"))}
  }
  "people"|"customers"|"equipment"=>{}
  _=>return Err("该模块不支持在此删除".into()),
 }
 if let Some(rows)=r.get_mut(table){rows.retain(|v|key_of(table,v)!=key)}
 *raw=r;Ok(())}
fn bulk_disable_master(raw:&mut HashMap<String,Vec<Value>>,table:&str,keys:&[String])->Result<usize,String>{
 if !["items","warehouses","batches","people","customers","equipment"].contains(&table){return Err("该模块不支持批量停用".into())}
 let mut r=raw.clone();let mut n=0;
 if let Some(rows)=r.get_mut(table){for v in rows.iter_mut(){if keys.contains(&key_of(table,v)){if let Some(o)=v.as_object_mut(){if table=="equipment"{o.insert("status".into(),Value::String("停用".into()));}else{o.insert("disabled".into(),Value::Bool(true));}o.insert("modified_at".into(),Value::String(now_str()));n+=1}}}}
 if n==0{return Err("没有选中可停用的记录".into())} *raw=r;Ok(n)}
#[derive(PartialEq, Clone, Copy, Debug)]
enum Field {
    Name,
    Password,
    Search,
    Form(usize),
    Se(usize, usize), // 单据行, 0编码 1名称 2数量 3批次 4到期日
    SeRemarks,
    BomHead(usize), // 0产品编码 1产品名称 2产量基数 3客户
    BomLine(usize, usize), // BOM行, 0编码 1名称 2用量 3损耗% 4备注
    BomExplodeQty,
    BomCopy(usize), // 0编码 1名称
    NoticeHead(usize), // 0单号 1客户 2订单号 3业务员 4日期 5制表 6审核 7备品
    NoticeLine(usize, usize), // 行, 0编码 1名称 2规格 3凝胶 4基材 5数量 6交期 7备注
    WoAdd(usize), // 0编码 1名称 2数量
    WoTransfer(usize), // 需求行本次领料数量
    WoFinish(usize), // 0完工数量 1成品批号 2到期日
    Tpl(usize), // 模板编辑文本框序号（v070 tpl_texts）
    Path, // 导入/恢复文件路径
    WoNewHead(usize), // 独立工单表头 0编码 1名称 2数量 3计划开始 4计划结束 5备注
    WoNewLine(usize, usize), // 独立工单手工需求行 0编码 1名称 2数量
    ExportDir, // 导出目录路径
    Dead, // 无输入框的弹窗/焦点失效：按键进死区，绝不写背景搜索框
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
    mfg_date: String,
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
    wo_sel: String,
    se_sel: String,
    se_confirm_reverse: bool,
    bom_sel_product: String,
    bom_sel_id: String,
    bom_form: Option<BomFormUi>,
    bom_explode: Option<String>,
    bom_explode_qty: String,
    bom_copy: Option<BomCopyUi>,
    bom_confirm: String,
    notice_sel: String,
    notice_form: Option<NoticeFormUi>,
    notice_confirm_delete: bool,
    gen_form: Option<GenFormUi>,
    wo_detail: Option<String>,
    wo_transfer: Option<Vec<String>>,
    wo_finish: Option<(String, String, String)>,
    wo_add: Option<WoAddUi>,
    wo_confirm: String,
    wo_error: String,
    tpl_sel: String,
    tpl_work: Option<Value>,
    tpl_texts: Vec<String>,
    wo_new_form: Option<WoNewFormUi>,
    paper_zoom: f32,
    logo_image: Option<std::sync::Arc<gpui::Image>>,
    export_dir_input: String,
    path_input: String,
    settings_confirm: String,
    notice: String,
    logged_in: bool,
    operator: String,
    nav: usize,
    basic_tab: usize,
    equip_tab: usize,
    name_input: String,
    password_input: String,
    search: String,
    filtered: Rc<Vec<usize>>,
    focus_field: Field,
    dead_input: String, // 焦点失效时的按键死区（v0.9.0，不写背景搜索框）
    focus: FocusHandle,
    input_focus: FocusHandle,
    last_direct: Option<(String, std::time::Instant)>,
    marked_range: Option<Range<usize>>,
    message: String,
    dropdown: Option<(String, Vec<(String, String)>, Rc<dyn Fn(&mut Erp, String)>, usize, String)>,
    cursor_field: Field,
    cursor_pos: Option<usize>, // 当前输入框光标字节位（None=末尾）
    selected_keys: Vec<String>, // 批量选择（nav|tab|key）
    master_confirm: String, // 主数据删除/批量停用确认：delete|table|key 或 batch_disable
    pending_export: String, // 同名导出待确认文件名（再点一次确认覆盖）
    force_admin_setup: bool, // 恢复后强制设管理员密码，会话已失效
}

/// 权限判定（同 Go permMiddleware）：未登录操作人为空（没人设密码）/人员不存在/
/// 权限为空 = 不拦截；admin 全通；否则必须含该权限。
fn perm_allows(operator: &str, perms: Option<&Vec<String>>, perm: &str) -> bool {
    if operator.is_empty() {
        return true;
    }
    match perms {
        None => true,
        Some(ps) => ps.is_empty() || ps.iter().any(|p| p == "admin" || p == perm),
    }
}

impl Erp {
    fn new(cx: &mut Context<Self>) -> Self {
        let (data, startup_note) = startup_prepare(load_data());
        let need_login = data.people.iter().any(|(_, h, dis)| !h.is_empty() && !dis);
        Self {
            logged_in: !need_login && data.error.is_empty(),
            operator: String::new(),
            nav: 0,
            basic_tab: 0,
            equip_tab: 0,
            name_input: String::new(),
            password_input: String::new(),
            search: String::new(),
            filtered: Rc::new(Vec::new()),
            focus_field: Field::Name,
            dead_input: String::new(),
            focus: cx.focus_handle(),
            input_focus: cx.focus_handle(),
            last_direct: None,
            marked_range: None,
            message: if data.error.is_empty() { startup_note.clone() } else { data.error.clone() },
            dropdown: None,
            cursor_field: Field::Name,
            cursor_pos: None,
            selected_keys: Vec::new(),
            master_confirm: String::new(),
            pending_export: String::new(),
            force_admin_setup: false,
            form: None,
            se_form: None,
            se_detail: None,
            wo_sel: String::new(),
            se_sel: String::new(),
            se_confirm_reverse: false,
            bom_sel_product: String::new(),
            bom_sel_id: String::new(),
            bom_form: None,
            bom_explode: None,
            bom_explode_qty: "1000".into(),
            bom_copy: None,
            bom_confirm: String::new(),
            notice_sel: String::new(),
            notice_form: None,
            notice_confirm_delete: false,
            gen_form: None,
            wo_detail: None,
            wo_transfer: None,
            wo_finish: None,
            wo_add: None,
            wo_confirm: String::new(),
            wo_error: String::new(),
            tpl_sel: String::new(),
            tpl_work: None,
            tpl_texts: vec![String::new(); 400],
            wo_new_form: None,
            paper_zoom: 1.0,
            logo_image: load_logo_image(),
            export_dir_input: export_dir().display().to_string(),
            path_input: String::new(),
            settings_confirm: String::new(),
            notice: startup_note,
            data,
        }
    }

    fn current_module(&self) -> Option<&Module> {
        if self.nav == NAV_BASIC {
            self.data.basic.get(self.basic_tab)
        } else if self.nav == NAV_EQUIP {
            self.data.equip.get(self.equip_tab)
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
        // 焦点失效/弹窗盖住背景时按键进死区，绝不写背景搜索框（v0.9.0）
        if self.dropdown.is_some() {
            // 下拉长名单搜索：输入直接进下拉搜索框（IME 同样走这里）
            return &mut self.dropdown.as_mut().unwrap().4;
        }
        match self.focus_field {
            Field::Dead => &mut self.dead_input,
            Field::Name => {
                if self.logged_in { &mut self.dead_input }
                else { &mut self.name_input }
            }
            Field::Password => {
                if self.logged_in { &mut self.dead_input }
                else { &mut self.password_input }
            }
            Field::Search => {
                if self.any_modal() { &mut self.dead_input }
                else { &mut self.search }
            }
            Field::Form(i) => {
                if self.form.as_ref().map(|f| i >= f.fields.len()).unwrap_or(true) {
                    return &mut self.dead_input;
                }
                &mut self.form.as_mut().unwrap().fields[i].value
            }
            Field::SeRemarks => match &mut self.se_form {
                Some(f) => &mut f.remarks,
                None => &mut self.dead_input,
            },
            Field::BomHead(k) => {
                if self.bom_form.is_none() { return &mut self.dead_input; }
                let f = self.bom_form.as_mut().unwrap();
                match k {
                    0 => &mut f.code_q,
                    1 => &mut f.name_q,
                    2 => &mut f.base_qty,
                    _ => &mut f.customer,
                }
            }
            Field::BomLine(i, k) => {
                let ok = self.bom_form.as_ref().map(|f| i < f.lines.len()).unwrap_or(false);
                if !ok { return &mut self.dead_input; }
                let line = &mut self.bom_form.as_mut().unwrap().lines[i];
                match k {
                    0 => &mut line.code_q,
                    1 => &mut line.name_q,
                    2 => &mut line.qty,
                    3 => &mut line.scrap,
                    _ => &mut line.remark,
                }
            }
            Field::BomExplodeQty => &mut self.bom_explode_qty,
            Field::BomCopy(k) => match &mut self.bom_copy {
                Some(c) => if k == 0 { &mut c.code_q } else { &mut c.name_q },
                None => &mut self.dead_input,
            },
            Field::NoticeHead(k) => {
                if self.notice_form.is_none() { return &mut self.dead_input; }
                let f = self.notice_form.as_mut().unwrap();
                match k {
                    0 => &mut f.id,
                    1 => &mut f.customer,
                    2 => &mut f.order_no,
                    3 => &mut f.salesman,
                    4 => &mut f.date,
                    5 => &mut f.maker,
                    6 => &mut f.auditor,
                    _ => &mut f.spare_note,
                }
            }
            Field::NoticeLine(i, k) => {
                let ok = self.notice_form.as_ref()
                    .map(|f| i < f.lines.len()).unwrap_or(false);
                if !ok { return &mut self.dead_input; }
                let line = &mut self.notice_form.as_mut().unwrap().lines[i];
                match k {
                    0 => &mut line.code_q,
                    1 => &mut line.name_q,
                    2 => &mut line.spec_desc,
                    3 => &mut line.gel_spec,
                    4 => &mut line.substrate,
                    5 => &mut line.qty,
                    6 => &mut line.due_date,
                    _ => &mut line.remark,
                }
            }
            Field::WoAdd(k) => match &mut self.wo_add {
                Some(a) => match k {
                    0 => &mut a.code_q,
                    1 => &mut a.name_q,
                    _ => &mut a.qty,
                },
                None => &mut self.dead_input,
            },
            Field::WoTransfer(i) => {
                let ok = self.wo_transfer.as_ref()
                    .map(|v| i < v.len()).unwrap_or(false);
                if !ok { return &mut self.dead_input; }
                &mut self.wo_transfer.as_mut().unwrap()[i]
            }
            Field::WoFinish(k) => match &mut self.wo_finish {
                Some((qty, batch, expiry)) => match k {
                    0 => qty,
                    1 => batch,
                    _ => expiry,
                },
                None => &mut self.dead_input,
            },
            Field::Tpl(i) => {
                if self.tpl_work.is_none() || i >= self.tpl_texts.len() {
                    return &mut self.dead_input;
                }
                &mut self.tpl_texts[i]
            }
            Field::Path => &mut self.path_input,
            Field::ExportDir => &mut self.export_dir_input,
            Field::WoNewHead(k) => {
                if self.wo_new_form.is_none() { return &mut self.dead_input; }
                let f = self.wo_new_form.as_mut().unwrap();
                match k {
                    0 => &mut f.code_q,
                    1 => &mut f.name_q,
                    2 => &mut f.qty,
                    3 => &mut f.planned_start,
                    4 => &mut f.planned_end,
                    _ => &mut f.description,
                }
            }
            Field::WoNewLine(i, k) => {
                let ok = self.wo_new_form.as_ref()
                    .map(|f| i < f.lines.len()).unwrap_or(false);
                if !ok { return &mut self.dead_input; }
                let line = &mut self.wo_new_form.as_mut().unwrap().lines[i];
                match k {
                    0 => &mut line.code_q,
                    1 => &mut line.name_q,
                    _ => &mut line.qty,
                }
            }
            Field::Se(i, k) => {
                let ok = self.se_form.as_ref().map(|f| i < f.lines.len()).unwrap_or(false);
                if !ok {
                    return &mut self.dead_input;
                }
                let line = &mut self.se_form.as_mut().unwrap().lines[i];
                match k {
                    0 => &mut line.code_q,
                    1 => &mut line.name_q,
                    2 => &mut line.qty,
                    3 => &mut line.batch,
                    4 => &mut line.expiry,
                    _ => &mut line.mfg_date,
                }
            }
        }
    }
    fn has_perm(&self, perm: &str) -> bool {
        perm_allows(&self.operator, self.data.perms.get(&self.operator), perm)
    }
    /// 删除权限（v0.9.0，同 Go DELETE 拦截）：模块权限之外还必须有 delete，
    /// 无 delete 点删除直接提示，不进确认/不落库。admin/未设密码口径同 has_perm。
    fn delete_perm_ok(&mut self, module_perm: &str, label: &str) -> bool {
        if !self.has_perm(module_perm) {
            self.notice = format!(
                "操作人 {} 没有{label}权限，请在基础信息-人员里开通", self.operator);
            return false;
        }
        if !self.has_perm("delete") {
            self.notice = format!(
                "操作人 {} 没有删除权限，不能删除{label}，请在基础信息-人员里开通「删除」",
                self.operator);
            return false;
        }
        true
    }

    fn after_text_change(&mut self) {
        if self.focus_field == Field::Search && !self.any_modal()
            && self.dropdown.is_none() {
            self.refilter();
        }
        if let Field::Tpl(i) = self.focus_field {
            self.tpl_sync_text(i);
        }
    }


    /// 导航权限（同 Go index.html navPerm）：无权限隐藏导航；仪表台/结存/台账
    /// 不设权限键始终显示；基础信息有 basic 或 templates 任一即可进。
    fn nav_allowed(&self, nav: usize) -> bool {
        match nav {
            0 | 8 | 9 => true,
            1 => self.has_perm("items"),
            2 => self.has_perm("warehouses"),
            3 => self.has_perm("batches"),
            4 => self.has_perm("boms"),
            5 | NAV_WO => self.has_perm("workorders"),
            NAV_SE => self.has_perm("stockentries"),
            NAV_EQUIP => self.has_perm("equipment"),
            NAV_BASIC => self.has_perm("basic") || self.has_perm("templates"),
            NAV_SETTINGS => self.has_perm("model"),
            _ => false,
        }
    }
    fn cursor_byte(&mut self) -> usize {
        if self.cursor_field != self.focus_field || self.dropdown.is_some() {
            self.cursor_field = self.focus_field;
            self.cursor_pos = None;
        }
        let text = self.field_text().clone();
        match self.cursor_pos {
            Some(p) if p <= text.len() && text.is_char_boundary(p) => p,
            _ => text.len(),
        }
    }
    fn insert_at_cursor(&mut self, text: &str) {
        let pos = self.cursor_byte();
        self.field_text().insert_str(pos, text);
        self.cursor_pos = Some(pos + text.len());
        self.after_text_change();
    }
    fn shown_with_cursor(&self, field: Field, value: &str) -> String {
        if self.focus_field != field || self.dropdown.is_some() {
            return value.to_string();
        }
        let pos = match self.cursor_pos {
            Some(p) if self.cursor_field == field && p <= value.len()
                && value.is_char_boundary(p) => p,
            _ => value.len(),
        };
        format!("{}|{}", &value[..pos], &value[pos..])
    }
    /// Ctrl+S：保存当前弹窗/模板；无弹窗时提示。统一保存入口。
    fn ctrl_save(&mut self) {
        if self.form.is_some() { self.save_form(); }
        else if self.se_form.is_some() { self.submit_se(); }
        else if self.bom_form.is_some() { self.submit_bom_form(); }
        else if self.bom_copy.is_some() { self.submit_bom_copy(); }
        else if self.notice_form.is_some() { self.submit_notice_form(); }
        else if self.gen_form.is_some() { self.submit_generate(); }
        else if self.wo_new_form.is_some() { self.submit_wo_new(false); }
        else if self.nav == NAV_BASIC && self.basic_tab == 2 { self.tpl_save_action(); }
        else { self.notice = "当前页没有可保存的表单（Ctrl+S 保存弹窗/模板）".into(); }
    }
    /// Ctrl+N：当前模块新建（与各模块「＋新建」按钮同一入口）。
    fn ctrl_new(&mut self) {
        if self.any_modal() || self.dropdown.is_some() { return; }
        match self.nav {
            4 => self.open_bom_new(""),
            5 => self.open_notice_new(),
            NAV_WO => self.open_wo_new(),
            NAV_SE => self.open_se_form("Material Receipt"),
            _ if self.writable().is_some() => self.open_form(None),
            _ => self.notice = "当前页无新建入口（Ctrl+N 在物料/仓库/批次/BOM/通知单/工单/库存单据/设备/基础信息可用）".into(),
        }
    }
    fn try_login(&mut self) {
        if !self.data.error.is_empty() {
            self.message = self.data.error.clone();
            return;
        }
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

    fn setup_admin_password(&mut self) {
        let name = self.name_input.trim().to_string();
        if name.is_empty() { self.message = "请填写管理员姓名（须为恢复数据中的未停用人员；无人员时将新建）".into(); return; }
        if self.password_input.chars().count() < 6 {
            self.message = "管理员密码至少 6 位，请重新设置".into(); return;
        }
        let mut raw = self.data.raw.clone();
        let mut counters = self.data.counters.clone();
        let people = raw.entry("people".into()).or_default();
        let pos = people.iter().position(|v| s(v, "name") == name);
        match pos {
            Some(i) => {
                if fbool(&people[i], "disabled")
                    && people.iter().any(|v| !fbool(v, "disabled")) {
                    self.message = format!("人员 {name} 已停用，不能设为管理员，请换未停用人员"); return;
                }
                if fbool(&people[i], "disabled") {
                    // 恢复数据全员停用时启用所选人员设管理员，避免无入口卡死
                    if let Some(o) = people[i].as_object_mut() {
                        o.insert("disabled".into(), Value::Bool(false));
                    }
                }
                if let Some(o) = people[i].as_object_mut() {
                    o.insert("password_hash".into(), Value::String(hash_password(&self.password_input)));
                    let mut perms: Vec<Value> = o.get("permissions").and_then(|x| x.as_array()).cloned().unwrap_or_default();
                    if !perms.iter().any(|x| x.as_str() == Some("admin")) { perms.push(Value::String("admin".into())); }
                    o.insert("permissions".into(), Value::Array(perms));
                    o.remove("password");
                }
            }
            None => {
                if people.iter().any(|v| !fbool(v, "disabled")) {
                    self.message = format!("人员 {name} 不在恢复数据中，请填写已有未停用人员姓名"); return;
                }
                let n = counters.get("PER").and_then(|x| x.as_i64()).unwrap_or(0) + 1;
                counters.insert("PER".into(), serde_json::json!(n));
                people.push(serde_json::json!({"id":format!("PER-{n:04}"),"name":name,
                    "permissions":["admin"],"password_hash":hash_password(&self.password_input)}));
            }
        }
        match save_data(&self.data, &raw, &counters) {
            Ok(_) => {
                self.data = load_data();
                self.operator = name.clone();
                self.logged_in = true;
                self.force_admin_setup = false;
                self.password_input.clear();
                self.message.clear();
                self.notice = format!("管理员 {name} 密码已设置并登录；恢复前会话已失效");
                self.nav = 0; self.refilter();
            }
            Err(e) if e == "EXTERNAL_CHANGED" => {
                self.data = load_data();
                self.message = "数据已被其他程序更新，已刷新，请重新设置管理员密码".into();
            }
            Err(e) => self.message = format!("设置管理员密码失败：{e}"),
        }
    }
    fn invalidate_session_for_admin_setup(&mut self, note: &str) {
        self.logged_in = false;
        self.operator.clear();
        self.force_admin_setup = true;
        self.password_input.clear();
        self.focus_field = Field::Name;
        self.message = note.to_string();
        self.notice = note.to_string();
    }
    fn on_key(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        // 文本输入（含中文 IME 组字提交）走 EntityInputHandler，这里处理功能键、
        // 光标编辑（方向键/Home/End/Delete）、粘贴与 Ctrl+S/F/N、下拉键盘选择。
        let key = ev.keystroke.key.as_str();
        let ctrl = ev.keystroke.modifiers.control || ev.keystroke.modifiers.platform;
        // 下拉打开时：上下选、回车确认、输入搜索、Esc/点遮罩关闭
        if self.dropdown.is_some() {
            match key {
                "escape" => { self.dropdown = None; }
                "up" | "down" => {
                    if let Some((_, opts, _, idx, q)) = &mut self.dropdown {
                        let n = opts.iter().filter(|(_, l)| q.is_empty()
                            || l.to_lowercase().contains(&q.to_lowercase())).count();
                        if n > 0 {
                            *idx = if key == "down" { (*idx + 1).min(n - 1) }
                                   else { idx.saturating_sub(1) };
                        }
                    }
                }
                "enter" => {
                    if let Some((_, opts, cb, idx, q)) = self.dropdown.take() {
                        let filtered: Vec<(String, String)> = opts.into_iter()
                            .filter(|(_, l)| q.is_empty()
                                || l.to_lowercase().contains(&q.to_lowercase()))
                            .collect();
                        if let Some((v, _)) = filtered.get(idx.min(filtered.len().saturating_sub(1))) {
                            let v = v.clone();
                            cb(self, v);
                        }
                    }
                }
                "backspace" => {
                    if self.marked_range.is_none() {
                        if let Some((_, _, _, idx, q)) = &mut self.dropdown {
                            q.pop();
                            *idx = 0;
                        }
                    }
                }
                _ => {
                    if self.marked_range.is_none() && !ctrl
                        && !ev.keystroke.modifiers.alt {
                        if let Some(ch) = &ev.keystroke.key_char {
                            if !ch.is_empty() && ch.chars().all(|c| !c.is_control()) {
                                if let Some((_, _, _, idx, q)) = &mut self.dropdown {
                                    q.push_str(ch);
                                    *idx = 0;
                                }
                                self.last_direct = Some((ch.clone(),
                                    std::time::Instant::now()));
                            }
                        }
                    }
                }
            }
            cx.notify();
            return;
        }
        if ctrl {
            match key {
                "s" => { self.ctrl_save(); cx.notify(); return; }
                "f" => {
                    if !self.any_modal() && self.logged_in {
                        self.focus_field = Field::Search;
                        self.cursor_pos = None;
                    }
                    cx.notify(); return;
                }
                "n" => { self.ctrl_new(); cx.notify(); return; }
                "v" => {
                    if self.marked_range.is_none() {
                        if let Some(item) = cx.read_from_clipboard() {
                            if let Some(text) = item.text() {
                                let clean: String = text.chars()
                                    .map(|c| if c == '\r' || c == '\n' || c == '\t' { ' ' } else { c })
                                    .collect();
                                if !clean.is_empty() {
                                    self.insert_at_cursor(&clean);
                                }
                            }
                        }
                    }
                    cx.notify(); return;
                }
                "a" => {
                    // 全选后光标回末尾（无选区模型时至少定位，便于 Delete 清空重输）
                    self.cursor_pos = None;
                    cx.notify(); return;
                }
                _ => { cx.notify(); return; }
            }
        }
        match key {
            "escape" => { self.close_top_modal(); }
            "backspace" => {
                if self.marked_range.is_none() {
                    let pos = self.cursor_byte();
                    if pos > 0 {
                        let prev = self.field_text()[..pos].char_indices()
                            .last().map(|(i, _)| i).unwrap_or(0);
                        self.field_text().drain(prev..pos);
                        self.cursor_pos = Some(prev);
                        self.after_text_change();
                    }
                }
            }
            "delete" => {
                if self.marked_range.is_none() {
                    let pos = self.cursor_byte();
                    let len = self.field_text().len();
                    if pos < len {
                        let next = self.field_text()[pos..].char_indices()
                            .nth(1).map(|(i, _)| pos + i).unwrap_or(len);
                        self.field_text().drain(pos..next);
                        self.cursor_pos = Some(pos);
                        self.after_text_change();
                    }
                }
            }
            "left" => {
                let pos = self.cursor_byte();
                if pos > 0 {
                    self.cursor_pos = Some(self.field_text()[..pos].char_indices()
                        .last().map(|(i, _)| i).unwrap_or(0));
                }
            }
            "right" => {
                let pos = self.cursor_byte();
                let len = self.field_text().len();
                if pos < len {
                    self.cursor_pos = Some(self.field_text()[pos..].char_indices()
                        .nth(1).map(|(i, _)| pos + i).unwrap_or(len));
                }
            }
            "home" => { self.cursor_pos = Some(0); }
            "end" => { self.cursor_pos = None; }
            "enter" => {
                if !self.logged_in && self.marked_range.is_none() {
                    if self.focus_field == Field::Name {
                        self.focus_field = Field::Password;
                        self.cursor_pos = None;
                    } else if self.force_admin_setup {
                        self.setup_admin_password();
                    } else {
                        self.try_login();
                    }
                }
            }
            "tab" => {
                self.cursor_pos = None;
                self.focus_field = match self.focus_field {
                    Field::Name => Field::Password,
                    Field::Password => Field::Name,
                    Field::Search => Field::Search,
                    Field::Dead => Field::Dead,
                    Field::Form(i) => {
                        let n = self.form.as_ref().map(|f| f.fields.len())
                            .unwrap_or(0);
                        if n == 0 { Field::Dead }
                        else { Field::Form((i + 1).min(n - 1)) }
                    }
                    Field::Se(i, k) => Field::Se(i, (k + 1).min(5)),
                    Field::SeRemarks => Field::SeRemarks,
                    Field::BomHead(k) => Field::BomHead((k + 1).min(3)),
                    Field::BomLine(i, k) => Field::BomLine(i, (k + 1).min(4)),
                    Field::BomExplodeQty => Field::BomExplodeQty,
                    Field::BomCopy(k) => Field::BomCopy((k + 1).min(1)),
                    Field::NoticeHead(k) => Field::NoticeHead((k + 1).min(7)),
                    Field::NoticeLine(i, k) => Field::NoticeLine(i, (k + 1).min(7)),
                    Field::WoAdd(k) => Field::WoAdd((k + 1).min(2)),
                    Field::WoTransfer(i) => {
                        let n = self.wo_transfer.as_ref().map(|v| v.len())
                            .unwrap_or(0);
                        if n == 0 { Field::Dead }
                        else { Field::WoTransfer((i + 1).min(n - 1)) }
                    }
                    Field::WoFinish(k) => Field::WoFinish((k + 1).min(2)),
                    Field::Tpl(i) => Field::Tpl(
                        (i + 1).min(self.tpl_texts.len().saturating_sub(1))),
                    Field::Path => Field::Path,
                    Field::ExportDir => Field::ExportDir,
                    Field::WoNewHead(k) => Field::WoNewHead((k + 1).min(5)),
                    Field::WoNewLine(i, k) => Field::WoNewLine(i, (k + 1).min(2)),
                };
            }
            _ => {
                // 键盘字符直输兜底：组字中（marked）不直输，交给 IME 提交。
                if self.marked_range.is_none()
                    && !ev.keystroke.modifiers.alt {
                    if let Some(ch) = &ev.keystroke.key_char {
                        if !ch.is_empty() && ch.chars().all(|c| !c.is_control()) {
                            self.insert_at_cursor(ch);
                            self.last_direct = Some((ch.clone(), std::time::Instant::now()));
                        }
                    }
                }
            }
        }
        cx.notify();
    }

    fn close_top_modal(&mut self) {
        if self.wo_new_form.is_some() { self.wo_new_form = None; }
        else if self.notice_form.is_some() { self.notice_form = None; }
        else if self.gen_form.is_some() { self.gen_form = None; }
        else if self.wo_detail.is_some() { self.wo_detail = None; }
        else if self.bom_form.is_some() { self.bom_form = None; }
        else if self.bom_copy.is_some() { self.bom_copy = None; }
        else if self.bom_explode.is_some() { self.bom_explode = None; }
        else if self.form.is_some() { self.form = None; }
        else if self.se_form.is_some() { self.se_form = None; }
        else if self.se_detail.is_some() { self.se_detail = None; }
        self.focus_field = Field::Search;
    }
    /// 删行后焦点跟随：焦点在被删行之后则前移一位，在被删行上则落到
    /// 同列的最后一行（或死区），不让焦点指向不存在的行写背景。
    fn fix_focus_after_delete(&mut self, kind: &str, deleted: usize,
                              remaining: usize) {
        let adjust = |i: usize, k: usize| -> Option<(usize, usize)> {
            if remaining == 0 {
                None
            } else if i > deleted {
                Some((i - 1, k))
            } else if i == deleted && i >= remaining {
                Some((remaining - 1, k))
            } else {
                Some((i, k))
            }
        };
        self.focus_field = match (kind, self.focus_field) {
            ("se", Field::Se(i, k)) => adjust(i, k)
                .map(|(i, k)| Field::Se(i, k)).unwrap_or(Field::Dead),
            ("bom", Field::BomLine(i, k)) => adjust(i, k)
                .map(|(i, k)| Field::BomLine(i, k)).unwrap_or(Field::Dead),
            ("notice", Field::NoticeLine(i, k)) => adjust(i, k)
                .map(|(i, k)| Field::NoticeLine(i, k)).unwrap_or(Field::Dead),
            ("wo_new", Field::WoNewLine(i, k)) => adjust(i, k)
                .map(|(i, k)| Field::WoNewLine(i, k)).unwrap_or(Field::Dead),
            _ => self.focus_field,
        };
        self.marked_range = None;
    }
    fn any_modal(&self) -> bool {
        self.wo_new_form.is_some() || self.notice_form.is_some() || self.gen_form.is_some()
            || self.wo_detail.is_some() || self.bom_form.is_some() || self.bom_copy.is_some()
            || self.bom_explode.is_some() || self.form.is_some() || self.se_form.is_some()
            || self.se_detail.is_some()
    }
    fn open_dropdown(&mut self, title: &str, options: Vec<(String, String)>,
                     on_pick: impl Fn(&mut Erp, String) + 'static) {
        self.dropdown = Some((title.to_string(), options, Rc::new(on_pick), 0, String::new()));
        self.marked_range = None;
    }
    fn render_dropdown(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let (title, options, on_pick, sel_idx, query) = self.dropdown.clone()?;
        let filtered: Vec<(String, String)> = options.iter()
            .filter(|(_, l)| query.is_empty()
                || l.to_lowercase().contains(&query.to_lowercase()))
            .cloned().collect();
        let total = filtered.len();
        let mut panel = div().id("dropdown-panel").w(px(460.)).max_h(gpui::DefiniteLength::Fraction(0.96)).p_4().rounded_lg()
            .bg(rgb(0xffffff)).shadow_lg().flex().flex_col().gap_2()
            .on_click(cx.listener(|_, _, _, cx| { cx.stop_propagation(); }))
            .child(div().text_lg().font_weight(gpui::FontWeight::BOLD).child(title))
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(format!(
                "点选一项，或输入搜索、↑↓ 选择、回车确认、Esc/点遮罩关闭（共 {total} 项）")))
            .child(div().h(px(34.)).px_3().flex().items_center().rounded_md()
                .border_1().border_color(rgb(0x2563eb)).bg(rgb(0xffffff)).text_sm()
                .child(if query.is_empty() {
                    "输入关键词搜索长名单…".to_string()
                } else { format!("{query}|") }));
        let mut list = div().id("dropdown-list").flex().flex_col().gap_1()
            .flex_1().min_h(px(0.)).max_h(px(420.)).overflow_y_scroll();
        if filtered.is_empty() {
            list = list.child(div().px_3().py_2().text_sm()
                .text_color(rgb(0x9aa8ba)).child("无匹配项，删减搜索词试试"));
        }
        for (j, (value, label)) in filtered.iter().enumerate() {
            let v = value.clone();
            let cb = on_pick.clone();
            list = list.child(div()
                .id(SharedString::from(format!("dropdown-opt-{j}")))
                .px_3().py_2().rounded_md().cursor_pointer().text_sm()
                .bg(if j == sel_idx { rgb(0xdbeafe) } else { rgb(0xf7fafc) })
                .hover(|d| d.bg(rgb(0xeef4ff)))
                .child(if label.is_empty() { "（空）".to_string() } else { label.clone() })
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.dropdown = None;
                    cb(this, v.clone());
                    window.focus(&this.focus, cx);
                    cx.notify();
                })));
        }
        panel = panel.child(list)
            .child(div().id("dropdown-cancel").flex_none().px_4().py_2().rounded_md()
                .bg(rgb(0xe8eef7)).cursor_pointer().text_sm().child("取消")
                .on_click(cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.dropdown = None;
                    window.focus(&this.focus, cx);
                    cx.notify();
                })));
        Some(div().id("dropdown-mask").absolute().inset_0().bg(gpui::rgba(0x0f1c2e88))
            .flex().items_center().justify_center()
            .on_click(cx.listener(|this, _, window, cx| {
                this.dropdown = None;
                window.focus(&this.focus, cx);
                cx.notify();
            }))
            .child(panel).into_any_element())
    }

    fn input_box(&self, field: Field, label: &str, value: &str, placeholder: &str, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.focus_field == field;
        let shown = if value.is_empty() {
            placeholder.to_string()
        } else if field == Field::Password {
            "•".repeat(value.chars().count())
        } else if active {
            self.shown_with_cursor(field, value)
        } else {
            value.to_string()
        };
        let entity: Entity<Self> = cx.entity();
        let focus = self.input_focus.clone();
        let track = self.input_focus.clone();
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(label.to_string()))
            .child(
                div()
                    .id(SharedString::from(format!("input-{label}-{field:?}")))
                    .when(active, |d| d.track_focus(&track))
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
                        window.focus(&this.input_focus, cx);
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
            (10, _) => Some(("equipment", "equipment", "设备")),
            (11, 0) => Some(("people", "basic", "人员")),
            (11, 1) => Some(("customers", "basic", "客户")),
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

    fn master_perm(table: &str) -> &'static str {
        match table { "items"=>"items","warehouses"=>"warehouses","batches"=>"batches",
            "equipment"=>"equipment", _=>"basic" }
    }
    fn master_delete_action(&mut self, table: &str, key: &str) {
        let label = match table { "items"=>"物料","warehouses"=>"仓库","batches"=>"批次",
            "people"=>"人员","customers"=>"客户","equipment"=>"设备", _=>"记录" };
        if !self.delete_perm_ok(Self::master_perm(table), label) {
            self.master_confirm.clear(); return;
        }
        if let Err(e) = snapshot_before_destructive("delete") {
            self.notice = e; self.master_confirm.clear(); return;
        }
        let mut raw = self.data.raw.clone();
        match delete_master(&mut raw, table, key) {
            Err(e) => { self.notice = e; self.master_confirm.clear(); }
            Ok(()) => {
                let counters = self.data.counters.clone();
                match save_data(&self.data, &raw, &counters) {
                    Ok(_) => {
                        self.master_confirm.clear();
                        self.selected_keys.retain(|k| !k.ends_with(&format!("|{key}")));
                        if self.form.as_ref().map(|f| f.table == table
                            && f.edit_key.as_deref() == Some(key)).unwrap_or(false) {
                            self.form = None; self.focus_field = Field::Search;
                        }
                        self.data = load_data(); self.refilter();
                        self.notice = format!("{label} {key} 已删除（操作前快照在 backup/pre_delete_*.db）{}", 
                            if table=="people" { "；预置签名人员下次启动可能自动补回" } else { "" });
                    }
                    Err(e) if e == "EXTERNAL_CHANGED" => {
                        self.master_confirm.clear(); self.data = load_data(); self.refilter();
                        self.notice = "数据已被其他程序更新，已刷新，请重新操作".into();
                    }
                    Err(e) => { self.notice = e; self.master_confirm.clear(); }
                }
            }
        }
    }
    fn bulk_disable_action(&mut self) {
        let Some((table, perm, name)) = self.writable() else { return };
        if !self.has_perm(perm) {
            self.notice = format!("操作人 {} 没有{name}模块权限", self.operator);
            self.master_confirm.clear(); return;
        }
        let prefix = format!("{}|{}|{}|", self.nav, self.basic_tab, self.equip_tab);
        let keys: Vec<String> = self.selected_keys.iter()
            .filter(|k| k.starts_with(&prefix)).map(|k| k[prefix.len()..].to_string()).collect();
        if keys.is_empty() { self.notice = "尚未勾选记录".into(); self.master_confirm.clear(); return; }
        if let Err(e) = snapshot_before_destructive("bulk_disable") {
            self.notice = e; self.master_confirm.clear(); return;
        }
        let mut raw = self.data.raw.clone();
        match bulk_disable_master(&mut raw, table, &keys) {
            Err(e) => { self.notice = e; self.master_confirm.clear(); }
            Ok(n) => {
                let counters = self.data.counters.clone();
                match save_data(&self.data, &raw, &counters) {
                    Ok(_) => {
                        self.master_confirm.clear();
                        self.selected_keys.retain(|k| !k.starts_with(&prefix));
                        self.data = load_data(); self.refilter();
                        self.notice = format!("已批量停用 {n} 条{name}（操作前快照在 backup/pre_bulk_disable_*.db）");
                    }
                    Err(e) if e == "EXTERNAL_CHANGED" => {
                        self.master_confirm.clear(); self.data = load_data(); self.refilter();
                        self.notice = "数据已被其他程序更新，已刷新，请重新操作".into();
                    }
                    Err(e) => { self.notice = e; self.master_confirm.clear(); }
                }
            }
        }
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
                ffo_new("group", "物料组（可选可录新值）", if g("group").is_empty() { "原材料".into() } else { g("group") },
                    self.distinct("items", "group")),
                ffo_new("category", "物料类别（可选可录新值）", g("category"),
                    self.distinct("items", "category")),
                ffo_new("uom", "单位（可选可录新值）", if g("uom").is_empty() { "个".into() } else { g("uom") },
                    self.distinct("items", "uom")),
                ff("spec", "规格", g("spec")),
                ff("description", "描述", g("description")),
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
                ff("id", "批号（新建空=自动；编辑不可改）", g("id")),
                ff("item_code", "物料编码 *（编辑不可改）", g("item_code")),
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
                    ffo_new("dept", "部门（可选可录新值）", g("dept"), self.distinct("people", "dept")),
                    ffo("role", "岗位", g("role"), self.distinct("people", "role")),
                    ff("phone", "电话", g("phone")),
                    ff("signature", "签名图片 data URI（可粘贴，空=无签名）", g("signature")),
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
            "customers" => {
                let pay: Vec<String> = cur.get("payment").and_then(|x| x.as_array())
                    .map(|a| a.iter().filter_map(|x| x.as_str().map(|v| v.to_string())).collect())
                    .unwrap_or_default();
                let mut fs = vec![
                    ff("name", "客户名称 *", g("name")),
                    ff("contact", "联系人", g("contact")),
                    ff("phone", "电话", g("phone")),
                    ff("address", "地址", g("address")),
                    ffo("salesman", "默认业务员（未停用人员）", g("salesman"), {
                        let mut v = vec![String::new()]; v.extend(self.people_names()); v
                    }),
                    ff("shipping", "默认发货", g("shipping")),
                    ff("freight", "默认运费", g("freight")),
                ];
                for (i, opt) in PAY_OPTS.iter().enumerate() {
                    fs.push(ffb(Box::leak(format!("pay_{i}").into_boxed_str()),
                        Box::leak(format!("默认付款-{opt}").into_boxed_str()),
                        pay.iter().any(|x| x == opt)));
                }
                // 旧付款值不在标准选项时原样保留展示/保存
                let extra: Vec<String> = pay.iter().filter(|x| !PAY_OPTS.contains(&x.as_str())).cloned().collect();
                fs.push(ff("payment_extra", "默认付款-其他（逗号分隔）", extra.join(",")));
                fs.push(ffb("disabled", "停用", gb("disabled")));
                fs
            }
            _ => vec![ // equipment
                ff("code", "设备编号 *", g("code")),
                ff("name", "设备名称 *", g("name")),
                ffo("kind", "类别", if g("kind").is_empty() {
                        if self.equip_tab == 1 { "检验设备".into() } else { "生产设备".into() }
                    } else { g("kind") },
                    vec!["生产设备".into(), "检验设备".into()]),
                ff("model", "型号", g("model")),
                ff("serial_no", "序列号", g("serial_no")),
                ff("manufacturer", "制造商", g("manufacturer")),
                ff("location", "所在位置", g("location")),
                ffo("status", "状态", if g("status").is_empty() { "在用".into() } else { g("status") },
                    vec!["在用".into(), "维修中".into(), "停用".into(), "报废".into()]),
                ff("purchase_date", "购入日期", g("purchase_date")),
                ffo("responsible", "责任人（未停用人员）", g("responsible"), {
                    let mut v = vec![String::new()]; v.extend(self.people_names()); v
                }),
                ff("calibration_cycle", "校准周期(天)", g("calibration_cycle")),
                ff("last_calibration", "上次校准", g("last_calibration")),
                ff("maint_cycle", "保养周期(天)", g("maint_cycle")),
                ff("last_maint", "上次保养", g("last_maint")),
                ff("done_date", "完成校准/保养日期（点下方按钮用此日期）", today_str()),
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
            // 选料一致性：编码栏/名称栏与已选物料对不上时拦截或按完整输入重匹配；
            // 编辑已有批次时绑定物料不可改，改成别的物料直接报错
            let orig_code = form.edit_key.as_ref().and_then(|k| {
                self.data.raw.get("batches")?.iter()
                    .find(|v| &key_of("batches", v) == k).map(|v| s(v, "item_code"))
            }).unwrap_or_default();
            if let Some(eid) = &form.edit_key {
                if get("id") != *eid {
                    if let Some(f) = &mut self.form {
                        f.error = format!("批号 {eid} 不可改（输入为 {}），要换批号请新建批次；本次未保存", get("id"));
                    }
                    return;
                }
            }
            let orig_name = self.item_of(&orig_code)
                .map(|v| s(&v, "name")).unwrap_or_default();
            let resolved = match resolve_picker(&self.data.raw, &get("item_code"),
                                                &get("item_name"), &orig_code,
                                                &orig_name, "批次物料") {
                Ok(c) => c,
                Err(e) => {
                    if let Some(f) = &mut self.form { f.error = e; }
                    return;
                }
            };
            if !orig_code.is_empty() && resolved != orig_code {
                if let Some(f) = &mut self.form {
                    f.error = format!(
                        "批次绑定物料 {orig_code} 不可改（输入对应 {resolved}），要换物料请新建批次；本次未保存");
                }
                return;
            }
            let mut raw = self.data.raw.clone();
            let mut counters = self.data.counters.clone();
            match upsert_batch(&mut raw, &mut counters, form.edit_key.as_deref(),
                               &get("id"), &resolved, &get("manufacturing_date"),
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
                let group = if get("group").is_empty() { "原材料".into() } else { get("group") };
                set(&mut obj, "group", Value::String(group.clone()));
                // 物料组/类别双字段：类别独立维护；新建类别空时默认=组，编辑清空类别即清零删除键
                if get("category").is_empty() {
                    if pos.is_none() { set(&mut obj, "category", Value::String(group)); }
                    else { obj.remove("category"); }
                } else {
                    set(&mut obj, "category", Value::String(get("category")));
                }
                set(&mut obj, "description", Value::String(get("description")));
                set(&mut obj, "uom", Value::String(if get("uom").is_empty() { "个".into() } else { get("uom") }));
                set(&mut obj, "spec", Value::String(get("spec")));
                // 最低库存/保质期：空=清除，填了必须是有限非负数，NaN/inf/负数报错不静默保留旧值
                if get("min_stock").is_empty() {
                    obj.insert("min_stock".into(), serde_json::json!(0));
                } else {
                    match parse_qty(&get("min_stock")) {
                        Some(n) if n >= 0.0 => {
                            obj.insert("min_stock".into(), serde_json::json!(n));
                        }
                        _ => return err(self, "最低库存请输入不小于 0 的数字".into()),
                    }
                }
                if get("shelf_life_days").is_empty() {
                    obj.insert("shelf_life_days".into(), serde_json::json!(0));
                } else {
                    match get("shelf_life_days").parse::<i64>() {
                        Ok(n) if n >= 0 => {
                            obj.insert("shelf_life_days".into(), serde_json::json!(n));
                        }
                        _ => return err(self, "保质期(天)请输入不小于 0 的整数".into()),
                    }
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
                let sig = get("signature");
                if !sig.is_empty() && !sig.starts_with("data:") {
                    return err(self, "签名须为 data URI 图片（data:image/...;base64,...），或清空表示无签名".into());
                }
                set(&mut obj, "signature", Value::String(sig));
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
                if let Err(e) = active_person(&self.data.raw, &get("salesman"), "默认业务员", false) {
                    return err(self, e);
                }
                for k in ["name", "contact", "phone", "address", "salesman", "shipping", "freight"] {
                    set(&mut obj, k, Value::String(get(k)));
                }
                let mut pay: Vec<Value> = PAY_OPTS.iter().enumerate()
                    .filter(|(i, _)| getb(&format!("pay_{i}")))
                    .map(|(_, o)| Value::String(o.to_string())).collect();
                for x in get("payment_extra").split([',', '，', '、']) {
                    let x = x.trim();
                    if !x.is_empty() && !pay.iter().any(|v| v.as_str() == Some(x)) {
                        pay.push(Value::String(x.into()));
                    }
                }
                if pay.is_empty() { obj.remove("payment"); }
                else { obj.insert("payment".into(), Value::Array(pay)); }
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
                if let Err(e) = active_person(&self.data.raw, &get("responsible"), "设备责任人", false) {
                    return err(self, e);
                }
                for k in ["code", "name", "kind", "model", "serial_no", "manufacturer", "location", "status",
                          "purchase_date", "responsible", "last_calibration", "last_maint", "remark"] {
                    set(&mut obj, k, Value::String(get(k)));
                }
                for k in ["calibration_cycle", "maint_cycle"] {
                    if get(k).is_empty() {
                        obj.insert(k.into(), serde_json::json!(0));
                    } else {
                        match get(k).parse::<i64>() {
                            Ok(n) if n >= 0 => {
                                obj.insert(k.into(), serde_json::json!(n));
                            }
                            _ => return err(self, format!(
                                "{}请输入不小于 0 的整数（天）",
                                if k == "calibration_cycle" { "校准周期" } else { "保养周期" })),
                        }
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
        // 可选完成日期 + 不丢未保存修改：把完成日期写回表单字段后走统一 save_form，
        // 表单里其它未保存修改一并保存；日期非法留在表单报错不落库。
        let Some(form) = self.form.clone() else { return };
        if form.edit_key.is_none() { return; }
        let get = |k: &str| form.fields.iter().find(|f| f.key == k)
            .map(|f| f.value.trim().to_string()).unwrap_or_default();
        let date = if get("done_date").is_empty() { today_str() } else { get("done_date") };
        if !valid_date(&date) {
            if let Some(f) = &mut self.form {
                f.error = format!("完成日期 {date} 格式不对，应为 2026-12-31");
            }
            return;
        }
        if let Some(f) = &mut self.form {
            for field in f.fields.iter_mut() {
                if calibrate && field.key == "last_calibration" { field.value = date.clone(); }
                if !calibrate && field.key == "last_maint" { field.value = date.clone(); }
            }
            f.error.clear();
        }
        self.save_form();
        if self.form.is_none() {
            self.notice = if calibrate {
                format!("已完成校准（{date}），表单修改一并保存，下次日期已按周期推算")
            } else {
                format!("已完成保养（{date}），表单修改一并保存，下次日期已按周期推算")
            };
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
            let code = match resolve_picker(&self.data.raw, &l.code_q, &l.name_q,
                                            &l.item_code, &l.item_name,
                                            &format!("第{}行", i + 1)) {
                Ok(c) => c,
                Err(e) => {
                    if let Some(f) = &mut self.se_form { f.error = e; }
                    return;
                }
            };
            let Some(qty) = parse_qty(&l.qty) else {
                if let Some(f) = &mut self.se_form {
                    f.error = format!("第{}行数量请输入数字或分数（如 1/25）", i + 1);
                }
                return;
            };
            lines.push(SeInputLine {
                item_code: code, qty,
                source_warehouse: l.source.clone(),
                target_warehouse: l.target.clone(),
                batch_no: l.batch.trim().to_string(),
                mfg_date: l.mfg_date.trim().to_string(),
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
        let shown = if value.is_empty() { if active { "|".to_string() } else { placeholder.to_string() } } else if active { self.shown_with_cursor(field, value) } else { value.to_string() };
        let entity: Entity<Self> = cx.entity();
        let focus = self.input_focus.clone();
        let track = self.input_focus.clone();
        div()
            .id(SharedString::from(format!("se-in-{field:?}")))
            .when(active, |d| d.track_focus(&track))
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
                window.focus(&this.input_focus, cx);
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
            .w_full().max_w(px(1020.)).mx_4().max_h(gpui::DefiniteLength::Fraction(0.96)).p_5().rounded_lg().bg(rgb(0xffffff)).shadow_lg()
            .flex().flex_col().gap_3().overflow_hidden()
            .child(div().text_lg().font_weight(gpui::FontWeight::BOLD)
                .child(format!("{}单（提交后不可改，错了冲销）", purpose_cn(&form.purpose))))
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(if receipt {
                "编码或名称输入片段即时筛选、点选带出（下拉显规格/组/库存）；数量可填分数如 1/25；批号留空自动生成，生产日期可填，到期日留空按保质期；选已有批次带出生产/到期日，改到期日与已有批次不一致将拦截提示。"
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
            .child(div().w(px(90.)).flex_none().child("数量(可分数)"))
            .child(div().w(px(56.)).flex_none().child("单位"))
            .when(!receipt, |d| d.child(div().w(px(120.)).flex_none().child("源仓库")))
            .when(!issue, |d| d.child(div().w(px(120.)).flex_none().child("目标仓库")))
            .child(div().w(px(150.)).flex_none().child(if receipt { "批号(可空)" } else { "批次(空=FEFO)" }))
            .when(receipt, |d| d.child(div().w(px(120.)).flex_none().child("生产日期")))
            .when(receipt, |d| d.child(div().w(px(120.)).flex_none().child("到期日"))));
        let mut lines_div = div().id("se-lines").flex().flex_col().gap_2().overflow_x_scroll()
            .flex_1().min_h(px(0.)).max_h(px(460.)).overflow_y_scroll();
        for (i, l) in form.lines.iter().enumerate() {
            let mut row = div().flex().gap_2().items_center()
                .child(self.se_input(Field::Se(i, 0), &l.code_q, "输入编码片段", 190., cx))
                .child(self.se_input(Field::Se(i, 1), &l.name_q, "输入名称片段", 250., cx))
                .child(self.se_input(Field::Se(i, 2), &l.qty, "数量/分数", 90., cx))
                .child(div().w(px(56.)).flex_none().text_sm().child(
                    if l.uom.is_empty() { "—".to_string() } else { l.uom.clone() }));
            // 仓库下拉选择
            let wh_btn = |label: String, is_source: bool, cx: &mut Context<Self>| {
                let whs = whs.clone();
                div().id(SharedString::from(format!("se-wh-{i}-{is_source}")))
                    .w(px(120.)).flex_none().h(px(32.)).px_2().flex().items_center()
                    .rounded_md().border_1().border_color(rgb(0xd4dce6)).bg(rgb(0xf7fafc))
                    .text_sm().cursor_pointer()
                    .child(div().whitespace_nowrap().overflow_hidden().text_ellipsis()
                        .child(format!("{label} ▾")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let opts = whs.iter().map(|w| (w.clone(), w.clone())).collect();
                        this.open_dropdown(if is_source { "选择源仓库" } else { "选择目标仓库" }, opts,
                            move |this, v| {
                                if let Some(f) = &mut this.se_form {
                                    if let Some(line) = f.lines.get_mut(i) {
                                        if is_source { line.source = v; } else { line.target = v; }
                                    }
                                }
                            });
                        cx.notify();
                    }))
            };
            if !receipt { row = row.child(wh_btn(l.source.clone(), true, cx)); }
            if !issue { row = row.child(wh_btn(l.target.clone(), false, cx)); }
            row = row.child(self.se_input(Field::Se(i, 3), &l.batch,
                if receipt { "批号" } else { "空=FEFO" }, 110., cx));
            // 已有批次下拉选择（该物料批次 + 空）
            let mut batch_opts: Vec<(String, String, String, String)> =
                vec![(String::new(), "（空，FEFO/自动）".into(), String::new(), String::new())];
            for b in &batches {
                if s(b, "item_code") == l.item_code && !l.item_code.is_empty() {
                    batch_opts.push((s(b, "id"),
                        format!("{} · 生产{} · 到期{}{}", s(b, "id"),
                            if s(b, "manufacturing_date").is_empty() { "—".into() } else { s(b, "manufacturing_date") },
                            if s(b, "expiry_date").is_empty() { "—".into() } else { s(b, "expiry_date") },
                            if fbool(b, "disabled") { " · 已停用" } else { "" }),
                        s(b, "manufacturing_date"), s(b, "expiry_date")));
                }
            }
            row = row.child(
                div().id(SharedString::from(format!("se-batch-pick-{i}")))
                    .w(px(32.)).flex_none().h(px(32.)).flex().items_center().justify_center()
                    .rounded_md().bg(rgb(0xe8eef7)).cursor_pointer().child("▾")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let opts = batch_opts.iter().map(|b| (b.0.clone(), b.1.clone())).collect();
                        let dates: HashMap<String, (String, String)> = batch_opts.iter()
                            .map(|b| (b.0.clone(), (b.2.clone(), b.3.clone()))).collect();
                        this.open_dropdown("选择批次（带出生产/到期日）", opts, move |this, v| {
                            if let Some(f) = &mut this.se_form {
                                if let Some(line) = f.lines.get_mut(i) {
                                    line.batch = v.clone();
                                    if let Some((mfg, exp)) = dates.get(&v) {
                                        if !mfg.is_empty() { line.mfg_date = mfg.clone(); }
                                        if !exp.is_empty() { line.expiry = exp.clone(); }
                                    }
                                }
                            }
                        });
                        cx.notify();
                    })));
            if receipt {
                row = row.child(self.se_input(Field::Se(i, 5), &l.mfg_date, "YYYY-MM-DD", 120., cx));
                row = row.child(self.se_input(Field::Se(i, 4), &l.expiry, "YYYY-MM-DD", 120., cx));
            }
            row = row.child(
                div().id(SharedString::from(format!("se-del-{i}")))
                    .px_2().py_1().rounded_md().bg(rgb(0xfee2e2)).text_color(rgb(0xb91c1c))
                    .cursor_pointer().child("删行")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let remaining = match &mut this.se_form {
                            Some(f) if f.lines.len() > 1 => {
                                f.lines.remove(i);
                                Some(f.lines.len())
                            }
                            _ => None,
                        };
                        if let Some(n) = remaining {
                            this.fix_focus_after_delete("se", i, n);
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
                    .take(9).cloned().collect();
                let mut dd = div().ml(px(8.)).w(px(760.)).rounded_md().border_1()
                    .border_color(rgb(0xd4dce6)).bg(rgb(0xffffff)).flex().flex_col()
                    .shadow_md();
                if matches.is_empty() {
                    dd = dd.child(div().px_3().py_2().text_sm().text_color(rgb(0x9aa8ba))
                        .child("无匹配物料，换个片段试试"));
                }
                for (j, v) in matches.iter().take(8).enumerate() {
                    let (code, name, uom) = (s(v, "code"), s(v, "name"), s(v, "uom"));
                    let detail = format!("规格{} · 组{} · 库存{} {}",
                        if s(v, "spec").is_empty() { "—".into() } else { s(v, "spec") },
                        if s(v, "group").is_empty() { "—".into() } else { s(v, "group") },
                        fmt_qty(rows_of(&self.data.raw, "ledger").iter()
                            .filter(|e| s(e, "item_code") == code).map(|e| fnum(e, "actual_qty")).sum::<f64>()), uom);
                    dd = dd.child(
                        div().id(SharedString::from(format!("se-pick-{i}-{j}")))
                            .flex().gap_2().px_3().py_2().cursor_pointer().text_sm()
                            .hover(|d| d.bg(rgb(0xeef4ff)))
                            .child(div().w(px(170.)).flex_none().whitespace_nowrap()
                                .overflow_hidden().text_ellipsis().child(code.clone()))
                            .child(div().w(px(240.)).flex_none().whitespace_nowrap().overflow_hidden()
                                .text_ellipsis().child(name.clone()))
                            .child(div().flex_1().whitespace_nowrap().overflow_hidden()
                                .text_ellipsis().text_color(rgb(0x5b6b7f)).child(detail))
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
                if matches.len() > 8 {
                    dd = dd.child(div().px_3().py_2().text_sm().text_color(rgb(0x92400e))
                        .child("还有更多匹配，请继续输入缩小范围"));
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
        panel = panel.child(div().flex_none().flex().gap_2().justify_end()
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
            .w_full().max_w(px(900.)).mx_4().max_h(gpui::DefiniteLength::Fraction(0.96)).p_5().rounded_lg().bg(rgb(0xffffff)).shadow_lg()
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
            .flex_1().min_h(px(0.)).max_h(px(480.)).overflow_y_scroll().text_sm();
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
        let mut foot = div().flex_none().flex().gap_2().justify_end().items_center();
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
            .max_h(gpui::DefiniteLength::Fraction(0.96))
            .p_5()
            .rounded_lg()
            .bg(rgb(0xffffff))
            .shadow_lg()
            .flex()
            .flex_col()
            .gap_3()
            .overflow_hidden()
            .child(div().flex().items_center().justify_between()
                .child(div().text_lg().font_weight(gpui::FontWeight::BOLD).child(form.title.clone()))
                .child(div().text_sm().text_color(rgb(0x5b6b7f)).child("右上角 × / Esc 关闭")));
        let mut body = div().id("form-body-scroll").flex_1().min_h(px(0.)).overflow_y_scroll()
            .flex().flex_col().gap_3();
        for (i, f) in form.fields.iter().enumerate() {
            if f.allow_new && !f.options.is_empty() {
                let opts = f.options.clone();
                body = body.child(div().flex().items_center().gap_3()
                    .child(div().w(px(150.)).flex_none().text_sm().text_color(rgb(0x5b6b7f)).child(f.label))
                    .child(div().flex_1().child(self.input_box(Field::Form(i), "", &f.value.clone(), "点选或直接录新值", cx)))
                    .child(div().id(SharedString::from(format!("opt-new-{i}")))
                        .w(px(44.)).flex_none().h(px(34.)).flex().items_center().justify_center()
                        .rounded_md().border_1().border_color(rgb(0xd4dce6)).bg(rgb(0xf7fafc))
                        .cursor_pointer().child("▾")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let options = opts.iter().map(|o| (o.clone(), o.clone())).collect();
                            this.open_dropdown("请选择（也可关闭后直接录新值）", options, move |this, v| {
                                if let Some(form) = &mut this.form { form.fields[i].value = v; }
                            });
                            cx.notify();
                        }))));
            } else if !f.options.is_empty() {
                let cur = f.value.clone();
                let opts = f.options.clone();
                body = body.child(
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
                                    let options = opts.iter().map(|o| (o.clone(), o.clone())).collect();
                                    this.open_dropdown("请选择", options, move |this, v| {
                                        if let Some(form) = &mut this.form {
                                            form.fields[i].value = v;
                                        }
                                    });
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
                body = body.child(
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
                    .take(9).collect();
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
                                    .text_ellipsis().child(format!("{} · 规格{} · 组{} · 库存{} {}",
                                        name.clone(),
                                        if s(v,"spec").is_empty(){"—".into()}else{s(v,"spec")},
                                        s(v,"group"),
                                        fmt_qty(rows_of(&self.data.raw,"ledger").iter().filter(|e|s(e,"item_code")==code).map(|e|fnum(e,"actual_qty")).sum::<f64>()),
                                        s(v,"uom"))))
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
                    if matches.len() > 8 {
                        dd = dd.child(div().px_3().py_2().text_sm().text_color(rgb(0x92400e))
                            .child("还有更多匹配，请继续输入缩小范围"));
                    }
                    body = body.child(dd);
                }
            }
        }
        panel = panel.child(body);
        if !form.error.is_empty() {
            panel = panel.child(div().text_sm().text_color(rgb(0xdc2626)).child(form.error.clone()));
        }
        let mut foot = div().flex_none().flex().gap_2().justify_end();
        if form.table == "equipment" && form.edit_key.is_some() {
            foot = foot
                .child(div().id("eq-cal").px_4().py_2().rounded_md().bg(rgb(0xe8eef7))
                    .cursor_pointer().child("完成校准")
                    .on_click(cx.listener(|this, _, _, cx| { this.equipment_done(true); cx.notify(); })))
                .child(div().id("eq-maint").px_4().py_2().rounded_md().bg(rgb(0xe8eef7))
                    .cursor_pointer().child("完成保养")
                    .on_click(cx.listener(|this, _, _, cx| { this.equipment_done(false); cx.notify(); })));
        }
        if let Some(edit_key) = form.edit_key.clone() {
            let confirm = format!("delete|{}|{}", form.table, edit_key);
            let confirming = self.master_confirm == confirm;
            let table = form.table;
            foot = foot.child(div().id("form-delete").px_4().py_2().rounded_md()
                .bg(if confirming { rgb(0xdc2626) } else { rgb(0xfee2e2) })
                .text_color(if confirming { rgb(0xffffff) } else { rgb(0xb91c1c) })
                .cursor_pointer().child(if confirming { "确认删除" } else { "删除" })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.master_confirm == confirm {
                        this.master_delete_action(table, &edit_key);
                    } else {
                        this.master_confirm = confirm.clone();
                        this.notice = "删除前会强制快照；有台账/引用将拦截。再点「确认删除」执行".into();
                    }
                    cx.notify();
                })));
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
                .text_color(rgb(0xffffff)).cursor_pointer().child(if form.edit_key.is_some() { "保存修改（Ctrl+S）" } else { "新建保存（Ctrl+S）" })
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
                    .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(if self.force_admin_setup {
                        "恢复完成：原会话已失效，请为未停用人员设置管理员密码后进入"
                    } else { "Rust + GPUI 原生版 v0.11.0" }))
                    .child(self.input_box(Field::Name, "姓名", &self.name_input.clone(), "输入姓名", cx))
                    .child(self.input_box(Field::Password, if self.force_admin_setup { "新管理员密码（至少6位）" } else { "登录密码" }, &self.password_input.clone(), "输入密码", cx))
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
                            .child(if self.force_admin_setup { "设置管理员密码并进入" } else { "登录" })
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.force_admin_setup { this.setup_admin_password(); }
                                else { this.try_login(); }
                                cx.notify();
                            })),
                    )
                    .child(div().text_xs().text_color(rgb(0x9aa8ba)).child(format!("数据库：{}", self.data.db_path))),
            )
    }

    fn render_module(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(module) = self.current_module().cloned() else {
            return div().child("暂无数据").into_any_element();
        };
        let rows = module.rows.clone();
        let entity: Entity<Self> = cx.entity();
        let can_edit = self.writable().is_some();
        let nav_now = self.nav;
        let cols = module.cols.clone();
        let filtered = self.filtered.clone();
        let total = filtered.len();
        let sel_prefix = format!("{}|{}|{}|", self.nav, self.basic_tab, self.equip_tab);
        let selected_count = self.selected_keys.iter().filter(|k| k.starts_with(&sel_prefix)).count();
        let selected_snapshot = Rc::new(self.selected_keys.clone());
        let master_table = self.writable().map(|x| x.0).unwrap_or("");
        let master_confirm_snapshot = self.master_confirm.clone();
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
                    .child(div().text_xl().font_weight(gpui::FontWeight::BOLD).child(
                        if self.nav == NAV_EQUIP { "设备管理" } else { module.title }))
                    .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(format!(
                        "共 {total} 条{}",
                        if self.writable().is_some() { " · 点行/修改编辑，勾选可批量停用/导出选中，删除需 delete 权限" }
                        else if self.nav == 9 { " · 页面显示最近500条，导出 Excel/CSV 为全部" }
                        else { " · 只读" }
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
                                .child(format!("＋ 新建{name}（Ctrl+N）"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_form(None);
                                    window.focus(&this.focus, cx);
                                    cx.notify();
                                })),
                        )
                    })
                    .child(
                        div()
                            .id("module-export-xlsx")
                            .px_4().py_1().rounded_md()
                            .bg(rgb(0xe8eef7))
                            .text_color(rgb(0x17233a))
                            .cursor_pointer()
                            .child(if self.nav == 9 { "导出全部 Excel" } else { "导出筛选 Excel" })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.export_module_xlsx();
                                cx.notify();
                            })),
                    )
                    .when(self.writable().is_some(), |d| {
                        d.child(div().id("module-export-selected").px_4().py_1().rounded_md()
                            .bg(rgb(0xe8eef7)).cursor_pointer()
                            .child(format!("导出选中 Excel（{selected_count}）"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.export_selected_xlsx(); cx.notify();
                            })))
                        .child(div().id("module-bulk-disable").px_4().py_1().rounded_md()
                            .bg(if self.master_confirm.starts_with("batch_disable") { rgb(0xdc2626) } else { rgb(0xfee2e2) })
                            .text_color(if self.master_confirm.starts_with("batch_disable") { rgb(0xffffff) } else { rgb(0xb91c1c) })
                            .cursor_pointer()
                            .child(if self.master_confirm.starts_with("batch_disable") {
                                format!("确认批量停用（{selected_count}）")
                            } else { format!("批量停用（{selected_count}）") })
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.master_confirm.starts_with("batch_disable") {
                                    this.bulk_disable_action();
                                } else if this.selected_keys.is_empty() {
                                    this.notice = "尚未勾选记录，请先勾选要批量停用的行".into();
                                } else {
                                    this.master_confirm = "batch_disable".into();
                                    this.notice = "批量停用前会强制快照，再点「确认批量停用」执行".into();
                                }
                                cx.notify();
                            })))
                    })
                    .when([1usize, 8, 9].contains(&self.nav), |d| {
                        let kind = match self.nav {
                            1 => "items.csv", 8 => "bin.csv", _ => "ledger.csv",
                        };
                        d.child(
                            div()
                                .id("module-export-csv")
                                .px_4().py_1().rounded_md()
                                .bg(rgb(0xe8eef7))
                                .text_color(rgb(0x17233a))
                                .cursor_pointer()
                                .child("导出全部 CSV")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.export_csv_file(kind);
                                    cx.notify();
                                })),
                        )
                    })
            );
        if !self.notice.is_empty() {
            root = root.child(div().text_sm().text_color(rgb(0x166534)).child(self.notice.clone()));
        }
        if self.nav == NAV_BASIC {
            root = root.child(
                div().flex().gap_2().children(["人员", "客户", "表单模板"].iter().enumerate()
                    .filter(|(i, _)| if *i == 2 { self.has_perm("templates") } else { self.has_perm("basic") })
                    .map(|(i, name)| {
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
        if self.nav == NAV_EQUIP {
            let counts: Vec<usize> = self.data.equip.iter()
                .map(|m| m.rows.len()).collect();
            root = root.child(
                div().flex().gap_2().children(
                    ["生产设备", "检验设备"].iter().enumerate().map(|(i, name)| {
                        let label = format!("{name}（{}）",
                            counts.get(i).copied().unwrap_or(0));
                        div()
                            .id(SharedString::from(format!("equip-tab-{i}")))
                            .px_4().py_1().rounded_md().cursor_pointer()
                            .bg(if self.equip_tab == i {
                                rgb(0x2563eb)
                            } else {
                                rgb(0xe8eef7)
                            })
                            .text_color(if self.equip_tab == i {
                                rgb(0xffffff)
                            } else {
                                rgb(0x17233a)
                            })
                            .child(label)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.equip_tab = i;
                                this.search.clear();
                                this.refilter();
                                window.focus(&this.focus, cx);
                                cx.notify();
                            }))
                    })),
            );
        }
        root.child(self.input_box(Field::Search, "搜索", &self.search.clone(), "输入关键词即时过滤（Ctrl+F 聚焦，支持中文）", cx))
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
                    .when(can_edit, |d| d.child(cell("勾选".into(), 44.)))
                    .children(cols.iter().map(|(name, w)| cell(name.to_string(), *w)))
                    .when(can_edit, |d| d.child(cell("操作".into(), 150.))),
            )
            .when(total == 0, |d| d.child(div().p_6().flex().justify_center()
                .rounded_lg().bg(rgb(0xffffff)).border_1().border_color(rgb(0xe2e8f2))
                .child(div().text_color(rgb(0x5b6b7f)).child(if self.search.trim().is_empty() {
                    "暂无数据，点上方「＋新建」添加第一条（Ctrl+N）"
                } else { "没有符合搜索的数据，清空搜索或换个关键词试试" }))))
            .child(
                uniform_list(
                    SharedString::from(format!("list-{}-{}-{}", self.nav, self.basic_tab, self.equip_tab)),
                    total,
                    move |range, _window, _cx| {
                        range
                            .map(|r| {
                                let row = &rows[filtered[r]];
                                let key = row.key.clone();
                                let entity = entity.clone();
                                let sel_key = format!("{sel_prefix}{key}");
                                let is_selected = selected_snapshot.contains(&sel_key);
                                let confirm_key = format!("delete|{master_table}|{key}");
                                let confirming = master_confirm_snapshot == confirm_key;
                                let entity_row = entity.clone();
                                let key_row = key.clone();
                                div()
                                    .id(SharedString::from(format!("row-{r}")))
                                    .when(can_edit, |d| d.cursor_pointer())
                                    .on_click(move |_, window, cx| {
                                        if can_edit && !key_row.is_empty() {
                                            let key = key_row.clone();
                                            entity_row.update(cx, |this, cx| {
                                                let _ = nav_now;
                                                this.open_form(Some(key));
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
                                    .when(can_edit, |d| {
                                        let entity2 = entity.clone();
                                        let sel_key2 = sel_key.clone();
                                        d.child(div().id(SharedString::from(format!("row-check-{r}")))
                                            .w(px(44.)).flex_none().cursor_pointer()
                                            .child(if is_selected { "☑" } else { "☐" })
                                            .on_click(move |_, window, cx| {
                                                cx.stop_propagation();
                                                entity2.update(cx, |this, cx| {
                                                    if let Some(pos) = this.selected_keys.iter().position(|k| k == &sel_key2) {
                                                        this.selected_keys.remove(pos);
                                                    } else {
                                                        this.selected_keys.push(sel_key2.clone());
                                                    }
                                                    cx.notify();
                                                });
                                                window.refresh();
                                            }))
                                    })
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
                                    .when(can_edit, |d| {
                                        let entity3 = entity.clone();
                                        let key3 = key.clone();
                                        let confirm3 = confirm_key.clone();
                                        d.child(div().flex().gap_1().flex_none()
                                            .child(div().px_3().py_1().rounded_md()
                                                .bg(rgb(0xdbeafe)).text_color(rgb(0x1d4ed8)).child("修改"))
                                            .child(div().id(SharedString::from(format!("row-delete-{r}")))
                                                .px_3().py_1().rounded_md().cursor_pointer()
                                                .bg(if confirming { rgb(0xdc2626) } else { rgb(0xfee2e2) })
                                                .text_color(if confirming { rgb(0xffffff) } else { rgb(0xb91c1c) })
                                                .child(if confirming { "确认删除" } else { "删除" })
                                                .on_click(move |_, window, cx| {
                                                    cx.stop_propagation();
                                                    entity3.update(cx, |this, cx| {
                                                        if this.master_confirm == confirm3 {
                                                            this.master_delete_action(master_table, &key3);
                                                        } else {
                                                            this.master_confirm = confirm3.clone();
                                                            this.notice = "删除前会强制快照；有台账/引用将拦截。再点「确认删除」执行".into();
                                                        }
                                                        cx.notify();
                                                    });
                                                    window.refresh();
                                                })))
                                    })
                            })
                            .collect()
                    },
                )
                .flex_1(),
            )
            .into_any_element()
    }

}

// ---------- BOM（v0.5.0，逐条对齐 Go 版 main.go / index.html / xlsx.go） ----------
#[derive(Clone, Default)]
struct BomLineUi {
    code_q: String,
    name_q: String,
    item_code: String,
    item_name: String,
    uom: String,
    qty: String,
    scrap: String,
    source_warehouse: String,
    remark: String,
}
#[derive(Clone)]
struct BomFormUi {
    edit_id: Option<String>,
    revise_of: Option<String>,
    is_sub: bool,
    parent: Option<Box<BomFormUi>>,
    locked_product: bool,
    heading: String,
    status_text: String,
    product_code: String,
    product_name: String,
    code_q: String,
    name_q: String,
    base_qty: String,
    customer: String,
    is_active: bool,
    is_default: bool,
    lines: Vec<BomLineUi>,
    error: String,
}
#[derive(Clone)]
struct BomCopyUi {
    src_id: String,
    code_q: String,
    name_q: String,
    item_code: String,
    item_name: String,
    error: String,
}

#[derive(Clone, Default)]
struct BomLineInput {
    item_code: String,
    qty: f64,
    scrap_pct: f64,
    source_warehouse: String,
    remark: String,
}
#[derive(Clone, Default)]
struct BomInput {
    item_code: String,
    qty: f64,
    customer: String,
    description: String,
    is_active: bool,
    is_default: bool,
    lines: Vec<BomLineInput>,
}

/// 用量输入：小数或分数（1/25 = 0.04，计数单位纸面分数用量可直接录入）。
fn parse_qty(text: &str) -> Option<f64> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    let v = if let Some((a, b)) = t.split_once('/') {
        let (a, b) = (a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok()?);
        if !a.is_finite() || !b.is_finite() || b == 0.0 {
            return None;
        }
        a / b
    } else {
        t.parse::<f64>().ok()?
    };
    // NaN/inf（含 1e999 溢出、inf/inf）一律拦截，绝不落库成 null/错账
    if v.is_finite() { Some(v) } else { None }
}
/// 选料一致性（v0.9.0 堵错料）：提交时校验可见输入（编码栏/名称栏）与隐藏
/// item_code/item_name 是否一致。点选后又改输入的：改成另一物料的完整编码或
/// 完整名称（唯一）时按输入重新匹配；只改成片段/对不上时拦截报错，绝不拿
/// 隐藏的旧编码静默提交错料。两栏都清空同样拦截。label 如「第2行」。
fn resolve_picker(raw: &HashMap<String, Vec<Value>>, code_q: &str, name_q: &str,
                  item_code: &str, item_name: &str, label: &str) -> Result<String, String> {
    let (cq, nq) = (code_q.trim(), name_q.trim());
    let items = rows_of(raw, "items");
    let exact_code = |q: &str| items.iter()
        .find(|v| s(v, "code").eq_ignore_ascii_case(q)).cloned();
    let exact_name = |q: &str| -> Vec<Value> {
        items.iter().filter(|v| s(v, "name") == q).cloned().collect()
    };
    if cq.is_empty() && nq.is_empty() {
        return Err(format!("{label}请先点选物料（编码或名称搜索）"));
    }
    // 输入栏给出的完整编码/完整名称（重新匹配候选）
    let by_code = if cq.is_empty() { None } else { exact_code(cq) };
    let by_name = if nq.is_empty() { Vec::new() } else { exact_name(nq) };
    if let (Some(a), Some(b)) = (&by_code, by_name.first()) {
        if by_name.len() == 1 && s(a, "code") != s(b, "code") {
            return Err(format!(
                "{label}编码栏「{cq}」与名称栏「{nq}」不是同一物料，请重新点选"));
        }
    }
    let rematched: Option<Value> = if let Some(a) = by_code {
        Some(a)
    } else if by_name.len() == 1 {
        Some(by_name[0].clone())
    } else if by_name.len() > 1 {
        // 名称重名：隐藏编码正好是其中之一且编码栏未改成别的完整编码时可保留
        if !item_code.is_empty()
            && by_name.iter().any(|v| s(v, "code") == item_code)
            && (cq.is_empty() || cq.eq_ignore_ascii_case(item_code)) {
            None
        } else {
            return Err(format!(
                "{label}名称「{nq}」对应 {} 个物料，请用编码栏点选确认是哪一个",
                by_name.len()));
        }
    } else {
        None
    };
    if let Some(v) = rematched {
        let code = s(&v, "code");
        // 另一栏若填了内容，必须与重新匹配到的物料相符（完整值或其片段），
        // 否则说明两栏指向不同物料，拦截。
        if !cq.is_empty() && !cq.eq_ignore_ascii_case(&code)
            && !code.to_lowercase().contains(&cq.to_lowercase()) {
            return Err(format!(
                "{label}输入编码「{cq}」与名称对应的物料 {code} 不一致，请重新点选"));
        }
        let name = s(&v, "name");
        if !nq.is_empty() && nq != name && !name.contains(nq) {
            return Err(format!(
                "{label}输入名称「{nq}」与编码对应的物料「{name}」不一致，请重新点选"));
        }
        return Ok(code);
    }
    // 没有完整匹配：只能在输入与隐藏已选完全一致时用隐藏编码
    if !item_code.is_empty()
        && (cq.is_empty() || cq.eq_ignore_ascii_case(item_code))
        && (nq.is_empty() || nq == item_name) {
        return Ok(item_code.to_string());
    }
    if !item_code.is_empty() {
        return Err(format!(
            "{label}输入与已选物料 {item_code}「{item_name}」不一致，请点选下拉确认（未按旧物料提交）"));
    }
    Err(format!("{label}请点选下拉中的物料（输入片段后点选带出）"))
}
fn fmt_full(n: f64) -> String {
    if n == n.trunc() && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}
fn json_num(n: f64) -> Value {
    if !n.is_finite() {
        return serde_json::json!(0);
    }
    if n == n.trunc() && n.abs() < 1e15 {
        serde_json::json!(n as i64)
    } else {
        serde_json::json!(n)
    }
}
fn bom_lines_of(bom: &Value) -> Vec<Value> {
    bom.get("items").and_then(|x| x.as_array()).cloned().unwrap_or_default()
}
/// 默认/现行 BOM（Go defaultBOM）：启用中 is_default 优先，否则最后一个启用版。
fn default_bom(raw: &HashMap<String, Vec<Value>>, item: &str) -> Option<Value> {
    let mut fallback: Option<Value> = None;
    for b in rows_of(raw, "boms") {
        if s(b, "item_code") == item && fbool(b, "is_active") {
            if fbool(b, "is_default") {
                return Some(b.clone());
            }
            fallback = Some(b.clone());
        }
    }
    fallback
}
/// 循环引用（Go bomCycle + 候选 BOM 覆盖自身查找：新建 A→B 而 B→A 时 A 尚不在库中也要拦截）。
fn bom_cycle(raw: &HashMap<String, Vec<Value>>, candidate: &Value) -> bool {
    fn walk(raw: &HashMap<String, Vec<Value>>, candidate: &Value, bom: &Value,
            visiting: &mut Vec<String>) -> bool {
        let code = s(bom, "item_code");
        if visiting.contains(&code) {
            return true;
        }
        visiting.push(code.clone());
        for ln in bom_lines_of(bom) {
            let lc = s(&ln, "item_code");
            if lc == code {
                visiting.pop();
                return true;
            }
            let sub = if lc == s(candidate, "item_code") {
                Some(candidate.clone())
            } else {
                default_bom(raw, &lc)
            };
            if let Some(sub) = sub {
                if walk(raw, candidate, &sub, visiting) {
                    visiting.pop();
                    return true;
                }
            }
        }
        visiting.pop();
        false
    }
    walk(raw, candidate, candidate, &mut Vec::new())
}
/// 校验（Go validateBOM）：成品/子件存在、基数与用量 >0、不能含自身、循环引用拦截；
/// 单位以物料主数据为准回填。同物料允许多行（不去重）。
fn validate_bom(raw: &HashMap<String, Vec<Value>>, bom: &mut serde_json::Map<String, Value>)
    -> Result<(), String> {
    let item_code = bom.get("item_code").and_then(|x| x.as_str()).unwrap_or_default().to_string();
    let it = active_item(raw, &item_code, "成品物料")?;
    let cust = bom.get("customer").and_then(|x| x.as_str()).unwrap_or_default().trim().to_string();
    if !cust.is_empty() { active_customer(raw, &cust)?; }
    let base_qty = bom.get("qty").and_then(|x| x.as_f64()).unwrap_or(0.0);
    if !base_qty.is_finite() || base_qty <= EPS {
        return Err("BOM 产量基数必须大于 0".into());
    }
    let mut lines = bom.get("items").and_then(|x| x.as_array()).cloned().unwrap_or_default();
    if lines.is_empty() {
        return Err("BOM 至少要有一行子件".into());
    }
    for (i, ln) in lines.iter_mut().enumerate() {
        let lc = s(ln, "item_code");
        let sub = active_item(raw, &lc, &format!("第 {} 行物料", i + 1))?;
        if lc == item_code {
            return Err("BOM 不能包含成品自身".into());
        }
        if !fnum(ln, "qty").is_finite() || fnum(ln, "qty") <= EPS {
            return Err(format!("第 {} 行用量必须大于 0", i + 1));
        }
        let scrap = fnum(ln, "scrap_pct");
        if !scrap.is_finite() || scrap < 0.0 {
            return Err(format!("第 {} 行损耗率必须是不小于 0 的数字", i + 1));
        }
        if let Some(o) = ln.as_object_mut() {
            o.insert("uom".into(), Value::String(s(&sub, "uom")));
        }
    }
    bom.insert("items".into(), Value::Array(lines));
    bom.insert("uom".into(), Value::String(s(&it, "uom")));
    if bom_cycle(raw, &Value::Object(bom.clone())) {
        return Err("BOM 存在循环引用（子件的 BOM 又包含本成品）".into());
    }
    Ok(())
}
fn bom_input_lines_json(input: &BomInput) -> Vec<Value> {
    input.lines.iter().map(|ln| {
        let mut o = serde_json::Map::new();
        o.insert("item_code".into(), Value::String(ln.item_code.clone()));
        o.insert("qty".into(), json_num(ln.qty));
        o.insert("uom".into(), Value::String(String::new()));
        set_opt(&mut o, "source_warehouse", ln.source_warehouse.trim());
        if ln.scrap_pct != 0.0 {
            o.insert("scrap_pct".into(), json_num(ln.scrap_pct));
        }
        set_opt(&mut o, "remark", ln.remark.trim());
        Value::Object(o)
    }).collect()
}
fn bom_to_input(bom: &Value) -> BomInput {
    BomInput {
        item_code: s(bom, "item_code"),
        qty: fnum(bom, "qty"),
        customer: s(bom, "customer"),
        description: s(bom, "description"),
        is_active: fbool(bom, "is_active"),
        is_default: fbool(bom, "is_default"),
        lines: bom_lines_of(bom).iter().map(|ln| BomLineInput {
            item_code: s(ln, "item_code"),
            qty: fnum(ln, "qty"),
            scrap_pct: fnum(ln, "scrap_pct"),
            source_warehouse: s(ln, "source_warehouse"),
            remark: s(ln, "remark"),
        }).collect(),
    }
}
/// 新建/编辑/升版（Go apiBOMs save）：
/// 新建 v1 草稿；升版新版本草稿、旧版留历史；编辑保留 id/产品/版本/状态/创建时间
/// （定版可直接修改且版本与定版状态不变）；is_default 时清同产品其它默认。
/// 在克隆上执行，校验失败不落半单。
fn save_bom(raw: &mut HashMap<String, Vec<Value>>, edit_id: Option<&str>,
            revise_of: Option<&str>, input: &BomInput) -> Result<String, String> {
    // 原始数值先校验：json_num 会把 NaN/inf 洗成 0，转换后校验拦不住
    if !input.qty.is_finite() || input.qty <= EPS {
        return Err("BOM 产量基数必须大于 0".into());
    }
    for (i, ln) in input.lines.iter().enumerate() {
        if !ln.qty.is_finite() || ln.qty <= EPS {
            return Err(format!("第 {} 行用量必须大于 0", i + 1));
        }
        if !ln.scrap_pct.is_finite() || ln.scrap_pct < 0.0 {
            return Err(format!("第 {} 行损耗率必须是不小于 0 的数字", i + 1));
        }
    }
    let mut r = raw.clone();
    let out = (|| -> Result<String, String> {
        let mut obj = serde_json::Map::new();
        let (id, item_code, version, status, created);
        match edit_id {
            Some(eid) => {
                let cur = find_in(&r, "boms", "id", eid)
                    .ok_or_else(|| format!("BOM {eid} 不存在"))?.clone();
                id = eid.to_string();
                item_code = s(&cur, "item_code");
                version = fnum(&cur, "version") as i64;
                let st = s(&cur, "status");
                status = if st.is_empty() { "草稿".into() } else { st };
                created = s(&cur, "created_at");
                if input.description.trim().is_empty() {
                    set_opt(&mut obj, "description", &s(&cur, "description"));
                }
            }
            None => {
                let mut ver = 1i64;
                let mut code = input.item_code.clone();
                if let Some(src) = revise_of {
                    let old = find_in(&r, "boms", "id", src)
                        .ok_or_else(|| format!("升版来源 BOM {src} 不存在"))?.clone();
                    code = s(&old, "item_code");
                    ver = fnum(&old, "version") as i64 + 1;
                    if input.description.trim().is_empty() {
                        set_opt(&mut obj, "description", &s(&old, "description"));
                    }
                }
                item_code = code;
                // 版本不重号：新建/升版取同产品最大版本+1（升版至少来源+1）
                let max_ver = rows_of(&r, "boms").iter()
                    .filter(|b| s(b, "item_code") == item_code)
                    .map(|b| fnum(b, "version") as i64).max().unwrap_or(0);
                version = ver.max(max_ver + 1);
                status = "草稿".into();
                created = now_str();
                let mut n = rows_of(&r, "boms").iter()
                    .filter(|b| s(b, "item_code") == item_code).count() as i64 + 1;
                loop {
                    let cand = format!("BOM-{item_code}-{n:03}");
                    if find_in(&r, "boms", "id", &cand).is_none() {
                        id = cand;
                        break;
                    }
                    n += 1;
                }
            }
        }
        obj.insert("id".into(), Value::String(id.clone()));
        obj.insert("item_code".into(), Value::String(item_code.clone()));
        obj.insert("qty".into(), json_num(input.qty));
        obj.insert("is_active".into(), Value::Bool(input.is_active));
        // 草稿不抢现行：只有已定版编辑可保持/设为现行；新建/升版/复制草稿强制非现行，定版时才成为现行
        let effective_default = edit_id.is_some() && status == "定版" && input.is_default;
        obj.insert("is_default".into(), Value::Bool(effective_default));
        obj.insert("version".into(), serde_json::json!(version));
        obj.insert("items".into(), Value::Array(bom_input_lines_json(input)));
        if !input.description.trim().is_empty() {
            obj.insert("description".into(), Value::String(input.description.trim().into()));
        }
        set_opt(&mut obj, "customer", input.customer.trim());
        obj.insert("status".into(), Value::String(status));
        obj.insert("created_at".into(), Value::String(created));
        validate_bom(&r, &mut obj)?;
        obj.insert("modified_at".into(), Value::String(now_str()));
        let boms = r.entry("boms".into()).or_default();
        if effective_default {
            for b in boms.iter_mut() {
                if s(b, "item_code") == item_code && s(b, "id") != id {
                    if let Some(o) = b.as_object_mut() {
                        o.insert("is_default".into(), Value::Bool(false));
                    }
                }
            }
        }
        match boms.iter().position(|b| s(b, "id") == id) {
            Some(pos) => boms[pos] = Value::Object(obj),
            None => boms.push(Value::Object(obj)),
        }
        Ok(id)
    })()?;
    *raw = r;
    Ok(out)
}
/// 定版（Go finalize）：定版 + 启用 + 现行版，清同产品其它默认。
fn finalize_bom(raw: &mut HashMap<String, Vec<Value>>, id: &str) -> Result<(), String> {
    let mut r = raw.clone();
    let bom = find_in(&r, "boms", "id", id)
        .ok_or_else(|| format!("BOM {id} 不存在"))?.clone();
    let item_code = s(&bom, "item_code");
    for b in r.entry("boms".into()).or_default().iter_mut() {
        let (bid, bitem) = (s(b, "id"), s(b, "item_code"));
        if let Some(o) = b.as_object_mut() {
            if bid == id {
                o.insert("status".into(), Value::String("定版".into()));
                o.insert("is_active".into(), Value::Bool(true));
                o.insert("is_default".into(), Value::Bool(true));
                o.insert("modified_at".into(), Value::String(now_str()));
            } else if bitem == item_code {
                o.insert("is_default".into(), Value::Bool(false));
            }
        }
    }
    *raw = r;
    Ok(())
}
/// 复制到其它产品：子件行原样复制，新 BOM 草稿（版本取目标产品最大+1）、不抢现行版。
fn copy_bom(raw: &mut HashMap<String, Vec<Value>>, src_id: &str, target: &str)
    -> Result<String, String> {
    let src = find_in(raw, "boms", "id", src_id)
        .ok_or_else(|| format!("BOM {src_id} 不存在"))?.clone();
    let mut input = bom_to_input(&src);
    input.item_code = target.to_string();
    input.is_default = false; // 复制为草稿，不抢目标产品现行版，定版后才成为现行
    save_bom(raw, None, None, &input)
}
/// 删除（Go DELETE）：已被未取消工单使用不能删，可改为停用。
fn delete_bom(raw: &mut HashMap<String, Vec<Value>>, id: &str) -> Result<(), String> {
    if find_in(raw, "boms", "id", id).is_none() {
        return Err(format!("BOM {id} 不存在"));
    }
    for wo in rows_of(raw, "work_orders") {
        if s(wo, "bom_id") == id && s(wo, "status") != "Cancelled" {
            return Err(format!("BOM {id} 已被工单 {} 使用，不能删除，可改为停用", s(wo, "id")));
        }
    }
    if let Some(boms) = raw.get_mut("boms") {
        boms.retain(|b| s(b, "id") != id);
    }
    Ok(())
}
#[allow(dead_code)]
struct ReqLine {
    item_code: String,
    qty: f64,
    uom: String,
    source_warehouse: String,
    level: i64,
}
/// 展开需求（Go explodeBOM）：explode=false 直接子件；true 递归到无 BOM 原材料汇总。
/// 损耗率计入；按物料+源仓库汇总（同物料多行在此合并，纸面仍分行）。
fn explode_bom(raw: &HashMap<String, Vec<Value>>, bom: &Value, produce_qty: f64,
               explode: bool) -> Vec<ReqLine> {
    fn walk(raw: &HashMap<String, Vec<Value>>, bom: &Value, qty: f64, level: i64,
            explode: bool, path: &mut Vec<String>, agg: &mut Vec<ReqLine>) {
        let base = fnum(bom, "qty");
        if base <= EPS {
            return;
        }
        for ln in bom_lines_of(bom) {
            let code = s(&ln, "item_code");
            let need = round_p(qty / base * fnum(&ln, "qty")
                * (1.0 + fnum(&ln, "scrap_pct") / 100.0), 6);
            let sub = default_bom(raw, &code);
            if explode {
                if let Some(sub) = sub {
                    if !path.contains(&code) {
                        path.push(code.clone());
                        walk(raw, &sub, need, level + 1, explode, path, agg);
                        path.pop();
                        continue;
                    }
                }
            }
            let wh = s(&ln, "source_warehouse");
            if let Some(r) = agg.iter_mut()
                .find(|r| r.item_code == code && r.source_warehouse == wh) {
                r.qty = round_p(r.qty + need, 6);
            } else {
                let uom = find_in(raw, "items", "code", &code)
                    .map(|it| s(it, "uom")).unwrap_or_else(|| s(&ln, "uom"));
                agg.push(ReqLine { item_code: code, qty: need, uom,
                    source_warehouse: wh, level });
            }
        }
    }
    let mut agg = Vec::new();
    walk(raw, bom, produce_qty, 1, explode, &mut vec![s(bom, "item_code")], &mut agg);
    agg
}
struct PaperRow {
    no: String,
    code: String,
    name: String,
    uom: String,
    qty_text: String,
    remark: String,
    sub: bool,
}
/// 单件用量显示（Go xlsx formatUnitQty）：计数单位分数 1/25，米等计量单位小数。
fn format_unit_qty(q: f64, uom: &str) -> String {
    if q > 0.0 && q < 1.0 && ["PCS", "个", "张", "片", "条"].contains(&uom) {
        let n = 1.0 / q;
        if (n - n.round()).abs() < 1e-9 && n >= 2.0 && n <= 100000.0 {
            return format!("1/{}", n.round() as i64);
        }
    }
    let t = format!("{q:.6}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}
/// 纸面行（Go bomPaperRows）：直接子件 1、2、3…，子件默认 BOM 展开 x.1、x.2 备注「子件」，
/// 用量按比例换算（不含损耗，同 Go 纸面口径）。
fn bom_paper_rows(raw: &HashMap<String, Vec<Value>>, bom: &Value) -> Vec<PaperRow> {
    let mut rows = Vec::new();
    let base = fnum(bom, "qty");
    let base = if base <= EPS { 1.0 } else { base };
    for (i, ln) in bom_lines_of(bom).iter().enumerate() {
        let code = s(ln, "item_code");
        let it = find_in(raw, "items", "code", &code);
        let name = it.map(|v| s(v, "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| code.clone());
        let uom = it.map(|v| s(v, "uom")).filter(|u| !u.is_empty()).unwrap_or_else(|| s(ln, "uom"));
        let unit_qty = fnum(ln, "qty") / base;
        rows.push(PaperRow { no: format!("{}", i + 1), code: code.clone(), name, uom: uom.clone(),
            qty_text: format_unit_qty(unit_qty, &uom), remark: s(ln, "remark"), sub: false });
        if let Some(sub) = default_bom(raw, &code) {
            if s(&sub, "id") != s(bom, "id") {
                let sub_base = fnum(&sub, "qty");
                let sub_base = if sub_base <= EPS { 1.0 } else { sub_base };
                for (j, sl) in bom_lines_of(&sub).iter().enumerate() {
                    let scode = s(sl, "item_code");
                    let sit = find_in(raw, "items", "code", &scode);
                    let sname = sit.map(|v| s(v, "name")).filter(|n| !n.is_empty())
                        .unwrap_or_else(|| scode.clone());
                    let suom = sit.map(|v| s(v, "uom")).filter(|u| !u.is_empty())
                        .unwrap_or_else(|| s(sl, "uom"));
                    let remark = s(sl, "remark");
                    rows.push(PaperRow { no: format!("{}.{}", i + 1, j + 1), code: scode,
                        name: sname, uom: suom.clone(),
                        qty_text: format_unit_qty(unit_qty * fnum(sl, "qty") / sub_base, &suom),
                        remark: if remark.is_empty() { "子件".into() } else { remark },
                        sub: true });
                }
            }
        }
    }
    rows
}

impl Erp {
    fn item_of(&self, code: &str) -> Option<Value> {
        find_in(&self.data.raw, "items", "code", code).cloned()
    }
    fn bom_perm_ok(&mut self) -> bool {
        if self.has_perm("boms") {
            true
        } else {
            self.notice = format!("操作人 {} 没有 BOM 权限，请在基础信息-人员里开通", self.operator);
            false
        }
    }
    /// 产品清单（Go index productList）：成品/半成品或已有 BOM 的物料，101 成品靠前。
    fn bom_products(&self) -> Vec<Value> {
        let has_bom: Vec<String> = rows_of(&self.data.raw, "boms").iter()
            .map(|b| s(b, "item_code")).collect();
        let mut out: Vec<Value> = rows_of(&self.data.raw, "items").iter()
            .filter(|v| !fbool(v, "disabled")
                && (s(v, "group") == "成品" || s(v, "group") == "半成品"
                    || has_bom.contains(&s(v, "code"))))
            .cloned().collect();
        let rank = |v: &Value| if s(v, "category").starts_with("101") && s(v, "group") == "成品" {
            2
        } else if s(v, "group") == "成品" { 1 } else { 0 };
        out.sort_by(|a, b| rank(b).cmp(&rank(a)).then(s(a, "code").cmp(&s(b, "code"))));
        out
    }
    fn bom_versions(&self, product: &str) -> Vec<Value> {
        let mut out: Vec<Value> = rows_of(&self.data.raw, "boms").iter()
            .filter(|b| s(b, "item_code") == product).cloned().collect();
        out.sort_by(|a, b| (fnum(b, "version") as i64).cmp(&(fnum(a, "version") as i64)));
        out
    }
    fn ensure_bom_selection(&mut self) {
        let products = self.bom_products();
        if self.bom_sel_product.is_empty()
            || self.item_of(&self.bom_sel_product).is_none() {
            let first = products.iter().find(|p| s(p, "code") == "GP202M-PC")
                .or_else(|| products.first());
            self.bom_sel_product = first.map(|p| s(p, "code")).unwrap_or_default();
            self.bom_sel_id = default_bom(&self.data.raw, &self.bom_sel_product)
                .map(|b| s(&b, "id")).unwrap_or_default();
        }
        let versions = self.bom_versions(&self.bom_sel_product);
        if !versions.iter().any(|b| s(b, "id") == self.bom_sel_id) {
            self.bom_sel_id = default_bom(&self.data.raw, &self.bom_sel_product)
                .map(|b| s(&b, "id")).unwrap_or_default();
        }
    }
    fn current_bom(&self) -> Option<Value> {
        self.bom_versions(&self.bom_sel_product).into_iter()
            .find(|b| s(b, "id") == self.bom_sel_id)
            .or_else(|| default_bom(&self.data.raw, &self.bom_sel_product))
    }
    /// 保存并刷新；EXTERNAL_CHANGED 时已刷新数据并提示（并发检测/每日备份在 save_data）。
    fn persist_bom(&mut self, raw: HashMap<String, Vec<Value>>) -> Result<(), String> {
        let counters = self.data.counters.clone();
        match save_data(&self.data, &raw, &counters) {
            Ok(_) => {
                self.data = load_data();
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
    fn bom_line_ui(&self, ln: &Value) -> BomLineUi {
        let code = s(ln, "item_code");
        let it = self.item_of(&code);
        BomLineUi {
            code_q: code.clone(),
            name_q: it.as_ref().map(|v| s(v, "name")).unwrap_or_default(),
            item_code: code,
            item_name: it.as_ref().map(|v| s(v, "name")).unwrap_or_default(),
            uom: it.as_ref().map(|v| s(v, "uom"))
                .filter(|u| !u.is_empty()).unwrap_or_else(|| s(ln, "uom")),
            qty: fmt_full(fnum(ln, "qty")),
            scrap: fmt_full(fnum(ln, "scrap_pct")),
            source_warehouse: s(ln, "source_warehouse"),
            remark: s(ln, "remark"),
        }
    }
    fn open_bom_new(&mut self, preset: &str) {
        if !self.bom_perm_ok() { return; }
        let it = if preset.is_empty() { None } else { self.item_of(preset) };
        self.bom_form = Some(BomFormUi {
            edit_id: None, revise_of: None, is_sub: false, parent: None,
            locked_product: !preset.is_empty(),
            heading: "新建 BOM".into(), status_text: "新建草稿（版本自动取该产品最大版本+1，不抢现行版，定版后成为现行）".into(),
            product_code: preset.into(),
            product_name: it.as_ref().map(|v| s(v, "name")).unwrap_or_default(),
            code_q: preset.into(),
            name_q: it.as_ref().map(|v| s(v, "name")).unwrap_or_default(),
            base_qty: "1".into(), customer: String::new(),
            is_active: true, is_default: false,
            lines: vec![BomLineUi { qty: "1".into(), scrap: "0".into(), ..Default::default() }],
            error: String::new(),
        });
        self.focus_field = if preset.is_empty() { Field::BomHead(0) } else { Field::BomLine(0, 0) };
        self.marked_range = None;
    }
    fn open_bom_edit(&mut self, id: &str, revise: bool) {
        if !self.bom_perm_ok() { return; }
        let Some(bom) = find_in(&self.data.raw, "boms", "id", id).cloned() else { return };
        let code = s(&bom, "item_code");
        let it = self.item_of(&code);
        let version = fnum(&bom, "version") as i64;
        let status = s(&bom, "status");
        let mut lines: Vec<BomLineUi> = bom_lines_of(&bom).iter()
            .map(|ln| self.bom_line_ui(ln)).collect();
        if lines.is_empty() {
            lines.push(BomLineUi { qty: "1".into(), scrap: "0".into(), ..Default::default() });
        }
        self.bom_form = Some(BomFormUi {
            edit_id: if revise { None } else { Some(id.into()) },
            revise_of: if revise { Some(id.into()) } else { None },
            is_sub: false, parent: None, locked_product: true,
            heading: if revise { "BOM 升版（新版本草稿）".into() } else { "修改 BOM".into() },
            status_text: if revise {
                format!("由 v{version}.0 升版为 v{}.0 草稿，旧版保留历史，定版后成为现行版", version + 1)
            } else if status == "定版" {
                format!("v{version}.0 · 定版（可直接修改，版本与定版状态不变）")
            } else {
                format!("v{version}.0 · {}", if status.is_empty() { "草稿" } else { &status })
            },
            product_code: code.clone(),
            product_name: it.as_ref().map(|v| s(v, "name")).unwrap_or_default(),
            code_q: code,
            name_q: it.as_ref().map(|v| s(v, "name")).unwrap_or_default(),
            base_qty: fmt_full(fnum(&bom, "qty")),
            customer: s(&bom, "customer"),
            is_active: fbool(&bom, "is_active"),
            // 升版草稿默认不抢现行版，定版时自动成为现行版（可手动改是）
            is_default: if revise { false } else { fbool(&bom, "is_default") },
            lines,
            error: String::new(),
        });
        self.focus_field = Field::BomLine(0, 0);
        self.marked_range = None;
    }
    /// 子件 BOM：为该行物料单独建/改，保存后回到上级 BOM（纸面 x.1/x.2 展开，后续 BOM 直接调用）。
    fn open_sub_bom(&mut self, line_idx: usize) {
        if !self.bom_perm_ok() { return; }
        let Some(parent) = self.bom_form.clone() else { return };
        let Some(line) = parent.lines.get(line_idx) else { return };
        let code = match resolve_picker(&self.data.raw, &line.code_q, &line.name_q,
                                        &line.item_code, &line.item_name, "该行") {
            Ok(c) => c,
            Err(e) => {
                if let Some(f) = &mut self.bom_form {
                    f.error = format!("{e}，再建它的子件 BOM");
                }
                return;
            }
        };
        let sub = default_bom(&self.data.raw, &code);
        match sub {
            Some(bom) => {
                let id = s(&bom, "id");
                self.open_bom_edit(&id, false);
            }
            None => self.open_bom_new(&code),
        }
        if let Some(f) = &mut self.bom_form {
            f.is_sub = true;
            f.parent = Some(Box::new(parent));
            f.heading = format!("子件 BOM · {}", f.heading);
            f.status_text = format!("{} · 保存后回到上级 BOM，纸面按主件序号展开为 x.1、x.2…备注「子件」",
                f.status_text);
        }
    }
    fn submit_bom_form(&mut self) {
        let Some(form) = self.bom_form.clone() else { return };
        let product = if form.locked_product {
            form.product_code.clone()
        } else {
            match resolve_picker(&self.data.raw, &form.code_q, &form.name_q,
                                 &form.product_code, &form.product_name, "成品物料") {
                Ok(c) => c,
                Err(e) => {
                    if let Some(f) = &mut self.bom_form { f.error = e; }
                    return;
                }
            }
        };
        if product.is_empty() {
            if let Some(f) = &mut self.bom_form { f.error = "请先点选成品物料（编码或名称搜索）".into(); }
            return;
        }
        let Some(base_qty) = parse_qty(&form.base_qty) else {
            if let Some(f) = &mut self.bom_form { f.error = "产量基数请输入数字".into(); }
            return;
        };
        let mut lines = Vec::new();
        for (i, l) in form.lines.iter().enumerate() {
            let code = match resolve_picker(&self.data.raw, &l.code_q, &l.name_q,
                                            &l.item_code, &l.item_name,
                                            &format!("第{}行", i + 1)) {
                Ok(c) => c,
                Err(e) => {
                    if let Some(f) = &mut self.bom_form { f.error = e; }
                    return;
                }
            };
            let Some(qty) = parse_qty(&l.qty) else {
                if let Some(f) = &mut self.bom_form {
                    f.error = format!("第{}行用量请输入数字或分数（如 1/25）", i + 1);
                }
                return;
            };
            let scrap = if l.scrap.trim().is_empty() { 0.0 } else {
                match parse_qty(&l.scrap) {
                    Some(v) => v,
                    None => {
                        if let Some(f) = &mut self.bom_form {
                            f.error = format!("第{}行损耗率请输入数字", i + 1);
                        }
                        return;
                    }
                }
            };
            lines.push(BomLineInput { item_code: code, qty, scrap_pct: scrap,
                source_warehouse: l.source_warehouse.clone(), remark: l.remark.clone() });
        }
        let input = BomInput { item_code: product.clone(), qty: base_qty,
            customer: form.customer.clone(), description: String::new(),
            is_active: form.is_active, is_default: form.is_default, lines };
        let mut raw = self.data.raw.clone();
        match save_bom(&mut raw, form.edit_id.as_deref(), form.revise_of.as_deref(), &input) {
            Err(e) => {
                if let Some(f) = &mut self.bom_form { f.error = e; }
            }
            Ok(id) => match self.persist_bom(raw) {
                Ok(()) => {
                    if form.is_sub {
                        self.bom_form = form.parent.map(|p| *p);
                        self.notice = format!("子件 BOM {id} 已保存，已回到上级 BOM（纸面将展开子件行）");
                    } else {
                        self.bom_form = None;
                        self.focus_field = Field::Search;
                        self.bom_sel_product = product;
                        self.bom_sel_id = id.clone();
                        self.bom_confirm.clear();
                        self.notice = if form.revise_of.is_some() {
                            format!("新版本 {id} 已保存（草稿），定版后成为现行版")
                        } else {
                            format!("BOM {id} 已保存")
                        };
                    }
                }
                Err(e) if e == "EXTERNAL_CHANGED" => {
                    self.bom_form = None;
                    self.focus_field = Field::Search;
                }
                Err(e) => {
                    if let Some(f) = &mut self.bom_form { f.error = e; }
                }
            },
        }
    }
    fn bom_finalize_action(&mut self, id: &str) {
        if !self.bom_perm_ok() { return; }
        let mut raw = self.data.raw.clone();
        match finalize_bom(&mut raw, id) {
            Err(e) => self.notice = e,
            Ok(()) => match self.persist_bom(raw) {
                Ok(()) => {
                    self.bom_sel_id = id.into();
                    self.bom_confirm.clear();
                    self.notice = format!("BOM {id} 已定版，为现行版");
                }
                Err(e) if e == "EXTERNAL_CHANGED" => { self.bom_confirm.clear(); }
                Err(e) => self.notice = e,
            },
        }
    }
    fn bom_toggle_active(&mut self, id: &str) {
        if !self.bom_perm_ok() { return; }
        let Some(bom) = find_in(&self.data.raw, "boms", "id", id).cloned() else { return };
        let mut input = bom_to_input(&bom);
        input.is_active = !input.is_active;
        let now_active = input.is_active;
        let mut raw = self.data.raw.clone();
        match save_bom(&mut raw, Some(id), None, &input) {
            Err(e) => self.notice = e,
            Ok(_) => match self.persist_bom(raw) {
                Ok(()) => {
                    self.bom_sel_id = id.into();
                    self.notice = format!("BOM {id} 已{}", if now_active { "启用" } else { "停用" });
                }
                Err(e) if e == "EXTERNAL_CHANGED" => {}
                Err(e) => self.notice = e,
            },
        }
    }
    fn bom_delete_action(&mut self, id: &str) {
        if !self.delete_perm_ok("boms", "BOM") {
            self.bom_confirm.clear();
            return;
        }
        if let Err(e) = snapshot_before_destructive("delete_bom") {
            self.notice = e; self.bom_confirm.clear(); return;
        }
        let mut raw = self.data.raw.clone();
        match delete_bom(&mut raw, id) {
            Err(e) => { self.notice = e; self.bom_confirm.clear(); }
            Ok(()) => match self.persist_bom(raw) {
                Ok(()) => {
                    self.bom_sel_id = default_bom(&self.data.raw, &self.bom_sel_product)
                        .map(|b| s(&b, "id")).unwrap_or_default();
                    self.bom_confirm.clear();
                    self.notice = format!("BOM {id} 已删除");
                }
                Err(e) if e == "EXTERNAL_CHANGED" => { self.bom_confirm.clear(); }
                Err(e) => self.notice = e,
            },
        }
    }
    fn submit_bom_copy(&mut self) {
        let Some(copy) = self.bom_copy.clone() else { return };
        if !self.bom_perm_ok() { return; }
        let target = match resolve_picker(&self.data.raw, &copy.code_q, &copy.name_q,
                                          &copy.item_code, &copy.item_name, "目标产品") {
            Ok(c) => c,
            Err(e) => {
                if let Some(c) = &mut self.bom_copy { c.error = e; }
                return;
            }
        };
        let mut raw = self.data.raw.clone();
        match copy_bom(&mut raw, &copy.src_id, &target) {
            Err(e) => {
                if let Some(c) = &mut self.bom_copy { c.error = e; }
            }
            Ok(id) => match self.persist_bom(raw) {
                Ok(()) => {
                    self.bom_copy = None;
                    self.focus_field = Field::Search;
                    self.bom_sel_product = target.clone();
                    self.bom_sel_id = id.clone();
                    let ver = find_in(&self.data.raw, "boms", "id", &id).map(|b| fnum(b, "version") as i64).unwrap_or(1);
                    self.notice = format!("BOM 已复制到 {target}（{id}，草稿 v{ver}.0，不抢现行版，定版后才成为现行）");
                }
                Err(e) if e == "EXTERNAL_CHANGED" => {
                    self.bom_copy = None;
                    self.focus_field = Field::Search;
                }
                Err(e) => {
                    if let Some(c) = &mut self.bom_copy { c.error = e; }
                }
            },
        }
    }
}

impl Erp {
    fn bom_btn(&self, id: String, label: String, bg: u32, fg: u32) -> gpui::Stateful<gpui::Div> {
        div().id(SharedString::from(id)).px_3().py_1().rounded_md().bg(rgb(bg))
            .text_color(rgb(fg)).text_sm().cursor_pointer().flex_none()
            .child(label)
    }
    /// 选料下拉匹配：编码/名称分两栏，当前输入栏片段即时筛选（同库存单据选料）。
    fn picker_matches(&self, field_code: Field, field_name: Field, code_q: &str,
                      name_q: &str, item_code: &str, item_name: &str) -> Option<Vec<Value>> {
        let by_code = self.focus_field == field_code
            && !code_q.trim().is_empty() && item_code != code_q.trim();
        let by_name = self.focus_field == field_name
            && !name_q.trim().is_empty() && item_name != name_q.trim();
        if !by_code && !by_name {
            return None;
        }
        let q = if by_code { code_q.trim().to_lowercase() } else { name_q.trim().to_lowercase() };
        Some(rows_of(&self.data.raw, "items").iter()
            .filter(|v| !fbool(v, "disabled"))
            .filter(|v| if by_code {
                s(v, "code").to_lowercase().contains(&q)
            } else {
                s(v, "name").to_lowercase().contains(&q)
            })
            .take(9).cloned().collect())
    }
    fn picker_dropdown(&self, id_prefix: &str, matches: &[Value],
                       cx: &mut Context<Self>,
                       on_pick: impl Fn(&mut Self, String, String, String, &mut Window, &mut Context<Self>) + 'static)
        -> gpui::AnyElement {
        let on_pick = Rc::new(on_pick);
        let mut stock: HashMap<String, f64> = HashMap::new();
        for e in rows_of(&self.data.raw, "ledger") {
            *stock.entry(s(e, "item_code")).or_default() += fnum(e, "actual_qty");
        }
        let mut dd = div().ml(px(8.)).w(px(760.)).rounded_md().border_1()
            .border_color(rgb(0xd4dce6)).bg(rgb(0xffffff)).flex().flex_col().shadow_md();
        if matches.is_empty() {
            dd = dd.child(div().px_3().py_2().text_sm().text_color(rgb(0x9aa8ba))
                .child("无匹配物料，换个片段试试"));
        }
        for (j, v) in matches.iter().take(8).enumerate() {
            let (code, name, uom) = (s(v, "code"), s(v, "name"), s(v, "uom"));
            let detail = format!("规格{} · 组{} · 库存{} {}",
                if s(v, "spec").is_empty() { "—".into() } else { s(v, "spec") },
                if s(v, "group").is_empty() { "—".into() } else { s(v, "group") },
                fmt_qty(stock.get(&code).copied().unwrap_or(0.0)), uom);
            let on_pick = on_pick.clone();
            dd = dd.child(
                div().id(SharedString::from(format!("{id_prefix}-{j}")))
                    .flex().gap_2().px_3().py_2().cursor_pointer().text_sm()
                    .hover(|d| d.bg(rgb(0xeef4ff)))
                    .child(div().w(px(170.)).flex_none().whitespace_nowrap()
                        .overflow_hidden().text_ellipsis().child(code.clone()))
                    .child(div().w(px(240.)).flex_none().whitespace_nowrap().overflow_hidden()
                        .text_ellipsis().child(name.clone()))
                    .child(div().flex_1().whitespace_nowrap().overflow_hidden()
                        .text_ellipsis().text_color(rgb(0x5b6b7f)).child(detail))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        on_pick(this, code.clone(), name.clone(), uom.clone(), window, cx);
                        cx.notify();
                    })));
        }
        if matches.len() > 8 {
            dd = dd.child(div().px_3().py_2().text_sm().text_color(rgb(0x92400e))
                .child("还有更多匹配，请继续输入缩小范围"));
        }
        let _ = cx;
        dd.into_any_element()
    }

    fn render_bom_form(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(form) = self.bom_form.clone() else { return div().into_any_element() };
        let whs = self.usable_warehouses();
        let customers: Vec<String> = rows_of(&self.data.raw, "customers").iter()
            .filter(|v| !fbool(v, "disabled")).map(|v| s(v, "name")).collect();
        let mut panel = div()
            .w_full().max_w(px(1080.)).mx_4().max_h(gpui::DefiniteLength::Fraction(0.96)).p_5().rounded_lg().bg(rgb(0xffffff)).shadow_lg()
            .flex().flex_col().gap_3().overflow_hidden()
            .child(div().text_lg().font_weight(gpui::FontWeight::BOLD).child(form.heading.clone()))
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(format!(
                "{} · 物料编码/名称输入片段即时筛选点选带出单位；每行可点「＋子件」给该物料单独建子件 BOM；用量可填分数如 1/25；同物料允许多行。",
                form.status_text)));
        // 表头：产品双栏选料 / 产量基数 / 客户下拉 / 状态 / 现行版
        let mut head = div().flex().gap_2().items_center().flex_wrap()
            .child(div().w(px(70.)).flex_none().text_sm().text_color(rgb(0x5b6b7f)).child("成品物料 *"));
        if form.locked_product {
            head = head
                .child(div().w(px(190.)).flex_none().h(px(32.)).px_2().flex().items_center()
                    .rounded_md().bg(rgb(0xf1f5f9)).text_sm()
                    .child(div().whitespace_nowrap().overflow_hidden().text_ellipsis()
                        .child(form.product_code.clone())))
                .child(div().w(px(250.)).flex_none().h(px(32.)).px_2().flex().items_center()
                    .rounded_md().bg(rgb(0xf1f5f9)).text_sm()
                    .child(div().whitespace_nowrap().overflow_hidden().text_ellipsis()
                        .child(form.product_name.clone())));
        } else {
            head = head
                .child(self.se_input(Field::BomHead(0), &form.code_q, "输入编码片段", 190., cx))
                .child(self.se_input(Field::BomHead(1), &form.name_q, "输入名称片段", 250., cx));
        }
        head = head
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child("产量基数"))
            .child(self.se_input(Field::BomHead(2), &form.base_qty, "1", 64., cx))
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child("客户"))
            .child(self.se_input(Field::BomHead(3), &form.customer, "客户名称", 150., cx))
            .child(div().id("bom-customer-pick").w(px(32.)).flex_none().h(px(32.))
                .flex().items_center().justify_center().rounded_md().bg(rgb(0xe8eef7))
                .cursor_pointer().child("▾")
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut opts = vec![String::new()];
                    opts.extend(customers.clone());
                    let options = opts.iter().map(|o| (o.clone(), o.clone())).collect();
                    this.open_dropdown("选择客户", options, |this, v| {
                        if let Some(f) = &mut this.bom_form { f.customer = v; }
                    });
                    cx.notify();
                })))
            .child(self.bom_btn("bom-active".into(),
                format!("状态：{}", if form.is_active { "启用" } else { "停用" }),
                if form.is_active { 0xdcfce7 } else { 0xfee2e2 }, 0x17233a)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(f) = &mut this.bom_form { f.is_active = !f.is_active; }
                    cx.notify();
                })))
            .child(self.bom_btn("bom-default".into(),
                format!("现行版：{}", if form.is_default { "是" } else { "否" }),
                if form.is_default { 0xdbeafe } else { 0xe8eef7 }, 0x17233a)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(f) = &mut this.bom_form { f.is_default = !f.is_default; }
                    cx.notify();
                })));
        panel = panel.child(head);
        if !form.locked_product {
            if let Some(matches) = self.picker_matches(Field::BomHead(0), Field::BomHead(1),
                &form.code_q, &form.name_q, &form.product_code, &form.product_name) {
                panel = panel.child(self.picker_dropdown("bom-prod-pick", &matches, cx,
                    |this, code, name, _uom, window, cx| {
                        if let Some(f) = &mut this.bom_form {
                            f.product_code = code.clone();
                            f.product_name = name.clone();
                            f.code_q = code;
                            f.name_q = name;
                        }
                        this.focus_field = Field::BomLine(0, 0);
                        window.focus(&this.focus, cx);
                    }));
            }
        }
        panel = panel.child(div().flex().gap_2().text_sm()
            .font_weight(gpui::FontWeight::BOLD).text_color(rgb(0x5b6b7f))
            .child(div().w(px(190.)).flex_none().child("物料编码"))
            .child(div().w(px(250.)).flex_none().child("物料名称"))
            .child(div().w(px(56.)).flex_none().child("单位"))
            .child(div().w(px(84.)).flex_none().child("用量"))
            .child(div().w(px(64.)).flex_none().child("损耗%"))
            .child(div().w(px(118.)).flex_none().child("默认源仓库"))
            .child(div().w(px(140.)).flex_none().child("备注")));
        let mut lines_div = div().id("bom-lines").flex().flex_col().gap_2().overflow_x_scroll()
            .flex_1().min_h(px(0.)).max_h(px(400.)).overflow_y_scroll();
        for (i, l) in form.lines.iter().enumerate() {
            let sub_count = if l.item_code.is_empty() {
                None
            } else {
                default_bom(&self.data.raw, &l.item_code)
                    .map(|b| bom_lines_of(&b).len())
            };
            let mut wh_opts = vec![String::new()];
            wh_opts.extend(whs.clone());
            if !l.source_warehouse.is_empty() && !wh_opts.contains(&l.source_warehouse) {
                wh_opts.push(l.source_warehouse.clone());
            }
            let wh_label = if l.source_warehouse.is_empty() {
                "（工单源仓库）".to_string()
            } else {
                l.source_warehouse.clone()
            };
            let row = div().flex().gap_2().items_center()
                .child(self.se_input(Field::BomLine(i, 0), &l.code_q, "输入编码片段", 190., cx))
                .child(self.se_input(Field::BomLine(i, 1), &l.name_q, "输入名称片段", 250., cx))
                .child(div().w(px(56.)).flex_none().text_sm().child(
                    if l.uom.is_empty() { "—".to_string() } else { l.uom.clone() }))
                .child(self.se_input(Field::BomLine(i, 2), &l.qty, "用量", 84., cx))
                .child(self.se_input(Field::BomLine(i, 3), &l.scrap, "0", 64., cx))
                .child(div().id(SharedString::from(format!("bom-wh-{i}")))
                    .w(px(118.)).flex_none().h(px(32.)).px_2().flex().items_center()
                    .rounded_md().border_1().border_color(rgb(0xd4dce6)).bg(rgb(0xf7fafc))
                    .text_sm().cursor_pointer()
                    .child(div().whitespace_nowrap().overflow_hidden().text_ellipsis()
                        .child(format!("{wh_label} ▾")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let options = wh_opts.iter().map(|w| (w.clone(),
                            if w.is_empty() { "（工单源仓库）".into() } else { w.clone() })).collect();
                        this.open_dropdown("选择默认源仓库", options, move |this, v| {
                            if let Some(f) = &mut this.bom_form {
                                if let Some(line) = f.lines.get_mut(i) {
                                    line.source_warehouse = v;
                                }
                            }
                        });
                        cx.notify();
                    })))
                .child(self.se_input(Field::BomLine(i, 4), &l.remark, "备注", 140., cx))
                .child(self.bom_btn(format!("bom-sub-{i}"),
                    match sub_count { Some(n) => format!("＋子件({n})"), None => "＋子件".into() },
                    0xe8eef7, 0x17233a)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_sub_bom(i);
                        window.focus(&this.focus, cx);
                        cx.notify();
                    })))
                .child(self.bom_btn(format!("bom-del-{i}"), "删行".into(), 0xfee2e2, 0xb91c1c)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let remaining = match &mut this.bom_form {
                            Some(f) if f.lines.len() > 1 => {
                                f.lines.remove(i);
                                Some(f.lines.len())
                            }
                            _ => None,
                        };
                        if let Some(n) = remaining {
                            this.fix_focus_after_delete("bom", i, n);
                        }
                        cx.notify();
                    })));
            lines_div = lines_div.child(row);
            if let Some(matches) = self.picker_matches(Field::BomLine(i, 0), Field::BomLine(i, 1),
                &l.code_q, &l.name_q, &l.item_code, &l.item_name) {
                lines_div = lines_div.child(self.picker_dropdown(
                    &format!("bom-pick-{i}"), &matches, cx,
                    move |this, code, name, uom, window, cx| {
                        if let Some(f) = &mut this.bom_form {
                            if let Some(line) = f.lines.get_mut(i) {
                                line.item_code = code.clone();
                                line.item_name = name.clone();
                                line.uom = uom;
                                line.code_q = code;
                                line.name_q = name;
                            }
                        }
                        this.focus_field = Field::BomLine(i, 2);
                        window.focus(&this.focus, cx);
                    }));
            }
        }
        panel = panel.child(lines_div);
        panel = panel.child(div().flex().gap_3().items_center()
            .child(self.bom_btn("bom-add-line".into(), "＋ 添加子件".into(), 0xe8eef7, 0x17233a)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(f) = &mut this.bom_form {
                        f.lines.push(BomLineUi { qty: "1".into(), scrap: "0".into(),
                            ..Default::default() });
                    }
                    cx.notify();
                })))
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(format!(
                "共 {} 行子件 · 用量为每产量基数的用量，纸面单件用量=用量÷基数", form.lines.len()))));
        if !form.error.is_empty() {
            panel = panel.child(div().text_sm().text_color(rgb(0xdc2626)).child(form.error.clone()));
        }
        panel = panel.child(div().flex_none().flex().gap_2().justify_end()
            .child(self.bom_btn("bom-cancel".into(),
                if form.is_sub { "返回上级 BOM".into() } else { "取消".into() },
                0xe8eef7, 0x17233a)
                .on_click(cx.listener(|this, _, _, cx| {
                    let parent = this.bom_form.as_mut().and_then(|f| f.parent.take());
                    match parent {
                        Some(p) => this.bom_form = Some(*p),
                        None => {
                            this.bom_form = None;
                            this.focus_field = Field::Search;
                        }
                    }
                    cx.notify();
                })))
            .child(self.bom_btn("bom-save".into(),
                if form.revise_of.is_some() { "保存新版本".into() } else { "保存 BOM".into() },
                0x2563eb, 0xffffff)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.submit_bom_form();
                    cx.notify();
                }))));
        div().absolute().inset_0().bg(gpui::rgba(0x0f1c2e88))
            .flex().items_center().justify_center().child(panel).into_any_element()
    }

    fn render_bom_copy(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(copy) = self.bom_copy.clone() else { return div().into_any_element() };
        let mut panel = div()
            .w(px(640.)).max_h(gpui::DefiniteLength::Fraction(0.96))
            .p_5().rounded_lg().bg(rgb(0xffffff)).shadow_lg()
            .flex().flex_col().gap_3().overflow_hidden()
            .child(div().text_lg().font_weight(gpui::FontWeight::BOLD).child("复制 BOM 到其它产品"))
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(format!(
                "源 {} · 子件行原样复制，新 BOM 为草稿 v1.0", copy.src_id)))
            .child(div().flex().gap_2().items_center()
                .child(self.se_input(Field::BomCopy(0), &copy.code_q, "输入编码片段", 200., cx))
                .child(self.se_input(Field::BomCopy(1), &copy.name_q, "输入名称片段", 320., cx)));
        if let Some(matches) = self.picker_matches(Field::BomCopy(0), Field::BomCopy(1),
            &copy.code_q, &copy.name_q, &copy.item_code, &copy.item_name) {
            panel = panel.child(self.picker_dropdown("bom-copy-pick", &matches, cx,
                |this, code, name, _uom, window, cx| {
                    if let Some(c) = &mut this.bom_copy {
                        c.item_code = code.clone();
                        c.item_name = name.clone();
                        c.code_q = code;
                        c.name_q = name;
                    }
                    window.focus(&this.focus, cx);
                }));
        }
        if !copy.error.is_empty() {
            panel = panel.child(div().text_sm().text_color(rgb(0xdc2626)).child(copy.error.clone()));
        }
        panel = panel.child(div().flex_none().flex().gap_2().justify_end()
            .child(self.bom_btn("bom-copy-cancel".into(), "取消".into(), 0xe8eef7, 0x17233a)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.bom_copy = None;
                    this.focus_field = Field::Search;
                    cx.notify();
                })))
            .child(self.bom_btn("bom-copy-save".into(), "复制".into(), 0x2563eb, 0xffffff)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.submit_bom_copy();
                    cx.notify();
                }))));
        div().absolute().inset_0().bg(gpui::rgba(0x0f1c2e88))
            .flex().items_center().justify_center().child(panel).into_any_element()
    }

    fn render_bom_explode(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(id) = self.bom_explode.clone() else { return div().into_any_element() };
        let Some(bom) = find_in(&self.data.raw, "boms", "id", &id).cloned()
            else { return div().into_any_element() };
        let produce = parse_qty(&self.bom_explode_qty).filter(|q| *q > 0.0)
            .unwrap_or_else(|| fnum(&bom, "qty"));
        let direct = explode_bom(&self.data.raw, &bom, produce, false);
        let exploded = explode_bom(&self.data.raw, &bom, produce, true);
        let mut stock: HashMap<String, f64> = HashMap::new();
        for ((code, _, _), (q, _, _)) in compute_bins(&self.data.raw) {
            *stock.entry(code).or_default() += q;
        }
        let prod_name = self.item_of(&s(&bom, "item_code"))
            .map(|v| s(&v, "name")).unwrap_or_default();
        let tbl = |rows: &[ReqLine], title: &str| {
            let mut t = div().flex().flex_col().gap_1()
                .child(div().font_weight(gpui::FontWeight::BOLD).child(title.to_string()))
                .child(div().flex().gap_2().text_sm()
                    .font_weight(gpui::FontWeight::BOLD).text_color(rgb(0x5b6b7f))
                    .child(div().w(px(180.)).flex_none().child("物料编码"))
                    .child(div().w(px(300.)).flex_none().child("物料名称"))
                    .child(div().w(px(110.)).flex_none().child("需求量"))
                    .child(div().w(px(60.)).flex_none().child("单位"))
                    .child(div().w(px(110.)).flex_none().child("源仓库"))
                    .child(div().w(px(110.)).flex_none().child("现有库存"))
                    .child(div().flex_1().child("缺口")));
            for r in rows {
                let name = self.item_of(&r.item_code)
                    .map(|v| s(&v, "name")).unwrap_or_default();
                let have = stock.get(&r.item_code).copied().unwrap_or(0.0);
                t = t.child(div().flex().gap_2().text_sm()
                    .child(div().w(px(180.)).flex_none().whitespace_nowrap()
                        .overflow_hidden().text_ellipsis().child(r.item_code.clone()))
                    .child(div().w(px(300.)).flex_none().whitespace_nowrap()
                        .overflow_hidden().text_ellipsis().child(name))
                    .child(div().w(px(110.)).flex_none().child(fmt_qty(r.qty)))
                    .child(div().w(px(60.)).flex_none().child(r.uom.clone()))
                    .child(div().w(px(110.)).flex_none().child(
                        if r.source_warehouse.is_empty() { "—".into() } else { r.source_warehouse.clone() }))
                    .child(div().w(px(110.)).flex_none().child(fmt_qty(have)))
                    .child(div().flex_1().text_color(
                        if have < r.qty { rgb(0xb91c1c) } else { rgb(0x166534) })
                        .child(if have < r.qty {
                            format!("缺 {}", fmt_qty(round_p(r.qty - have, 6)))
                        } else { "充足".into() })));
            }
            t
        };
        let panel = div()
            .w_full().max_w(px(960.)).mx_4().max_h(gpui::DefiniteLength::Fraction(0.96)).p_5().rounded_lg().bg(rgb(0xffffff)).shadow_lg()
            .flex().flex_col().gap_3().overflow_hidden()
            .child(div().text_lg().font_weight(gpui::FontWeight::BOLD)
                .child(format!("{id} 展开需求")))
            .child(div().flex().gap_2().items_center()
                .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(format!(
                    "{} {} · 基数 {} {} · 按生产数量展开（含损耗率）",
                    s(&bom, "item_code"), prod_name, fmt_qty(fnum(&bom, "qty")), s(&bom, "uom"))))
                .child(self.se_input(Field::BomExplodeQty, &self.bom_explode_qty.clone(),
                    "1000", 100., cx))
                .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(s(&bom, "uom"))))
            .child(div().id("bom-explode-body").flex().flex_col().gap_4()
                .flex_1().min_h(px(0.)).max_h(px(520.)).overflow_y_scroll()
                .child(tbl(&direct, "直接子件需求"))
                .child(tbl(&exploded, "多级展开到原材料（汇总）")))
            .child(div().flex_none().flex().justify_end()
                .child(self.bom_btn("bom-explode-close".into(), "关闭".into(), 0xe8eef7, 0x17233a)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.bom_explode = None;
                        this.focus_field = Field::Search;
                        cx.notify();
                    }))));
        div().absolute().inset_0().bg(gpui::rgba(0x0f1c2e88))
            .flex().items_center().justify_center().child(panel).into_any_element()
    }
}

impl Erp {
    /// 纸面缩放档位（70%/85%/100%/130%，内存记住选择；100% 为 mm 真比例）。
    fn paper_zoom_bar(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let mut bar = div().flex().items_center().gap_2().flex_wrap()
            .child(div().text_sm().text_color(rgb(0x5b6b7f))
                .child("纸面缩放（按模板页面 mm 真比例，1mm=3.7795px）"));
        for z in PAPER_ZOOMS {
            let active = (self.paper_zoom - z).abs() < 0.001;
            bar = bar.child(self.bom_btn(format!("paper-zoom-{}", (z * 100.0) as i32),
                format!("{}%", (z * 100.0) as i32),
                if active { 0x2563eb } else { 0xe8eef7 },
                if active { 0xffffff } else { 0x17233a })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.paper_zoom = z;
                    cx.notify();
                })));
        }
        bar.into_any_element()
    }
    /// 模型与设置外层（v0.8.0 B）：导出目录设置 + 无种子引导，内层仍 v070 设置页。
    fn render_settings_wrapped(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let seed_path = seed_db_path();
        let seed_ok = seed_path.exists();
        let current = export_dir();
        let mut top = div().flex().flex_col().gap_2().rounded_lg()
            .bg(rgb(0xffffff)).border_1().border_color(rgb(0xe2e8f2)).p_4()
            .child(div().font_weight(gpui::FontWeight::BOLD).child("导出目录"))
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(format!(
                "当前导出目录：{}（Excel/PDF/CSV/备份都保存到这里）",
                current.display())))
            .child(div().flex().items_end().gap_2().flex_wrap()
                .child(div().flex().flex_col().gap_1()
                    .child(div().text_sm().text_color(rgb(0x5b6b7f))
                        .child("导出路径（完整文件夹路径，留空恢复默认 exe 同目录 export/）"))
                    .child(self.se_input(Field::ExportDir,
                        &self.export_dir_input.clone(),
                        "如 D:\\荃鼎ERP\\导出", 520., cx)))
                .child(self.bom_btn("export-dir-save".into(), "保存导出目录".into(),
                    0x2563eb, 0xffffff)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.has_perm("model") {
                            match set_export_dir(std::path::Path::new(
                                this.export_dir_input.trim())) {
                                Ok(dir) => {
                                    this.export_dir_input =
                                        dir.display().to_string();
                                    this.notice = format!("导出目录已保存：{}",
                                        dir.display());
                                }
                                Err(e) => this.notice = format!("导出目录保存失败：{e}"),
                            }
                        } else {
                            this.notice = format!(
                                "操作人 {} 没有模型与设置权限，请在基础信息-人员里开通",
                                this.operator);
                        }
                        cx.notify();
                    }))));
        if !seed_ok {
            top = top.child(div().rounded_md().bg(rgb(0xfff7ed)).border_1()
                .border_color(rgb(0xfdba74)).p_3().text_sm()
                .text_color(rgb(0x9a3412))
                .child(seed_missing_guidance(&seed_path,
                    db_path().exists())));
        }
        div().flex().flex_col().gap_3().size_full()
            .child(top)
            .child(div().flex_1().overflow_hidden().child(self.render_settings(cx)))
            .into_any_element()
    }
    /// 表单模板外层：纸面缩放档位 + v070 模板编辑（BOM/通知单纸面走 mm 缩放）。
    fn render_templates_wrapped(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        div().flex().flex_col().gap_2().size_full()
            .child(self.paper_zoom_bar(cx))
            .child(div().flex_1().overflow_hidden().child(self.render_templates(cx)))
            .into_any_element()
    }
    /// BOM 纸面（BOM.xlsx 版式）：标题 18 粗（屏显 24px）、右上文件编号/版本/制定日期 8 号（11px）、
    /// 客户/产品编码/产品名称、表头序号/物料编码/物料名称/单位/单件用量/备注、
    /// 编制/审核/批准、页脚表单编号（模板 form_no，默认 QP-032 FM060）。不显示金额。
    fn render_bom_paper(&self, bom: &Value, prod: &Value) -> gpui::AnyElement {
        self.render_bom_paper_tpl(bom, prod, None)
    }
    fn render_bom_paper_tpl(&self, bom: &Value, prod: &Value,
                            tpl_override: Option<&Value>) -> gpui::AnyElement {
        let tpl = tpl_override.cloned()
            .unwrap_or_else(|| template_of(&self.data.raw, "bom"));
        let title = Some(s(&tpl, "title"))
            .filter(|t| !t.is_empty()).unwrap_or_else(|| "BOM物料清单".into());
        let form_no = Some(s(&tpl, "form_no"))
            .filter(|t| !t.is_empty()).unwrap_or_else(|| "QP-032 FM060".into());
        // mm 精确缩放：页面/边距照模板，列宽% 按内容区 mm 比例，字号随缩放档
        let geom = paper_geom(&tpl, self.paper_zoom);
        let z = geom.zoom;
        let row_h = tpl_row_min_px(&tpl, 26.0) as f32 * z;
        let mut col_defs: Vec<(String, String, f64)> = tpl
            .get("cols").and_then(|c| c.as_array()).cloned()
            .map(|arr| arr.iter().map(|c| (
                s(c, "header"), s(c, "field"), fnum(c, "width"))).collect())
            .unwrap_or_default();
        if col_defs.is_empty() {
            col_defs = vec![
                ("序号".into(), "no".into(), 5.1), ("物料编码".into(), "code".into(), 14.4),
                ("物料名称".into(), "name".into(), 47.6), ("单位".into(), "uom".into(), 9.6),
                ("单件用量".into(), "qty".into(), 11.3), ("备注".into(), "remark".into(), 12.0),
            ];
        }
        let widths = geom.col_widths(
            &col_defs.iter().map(|c| c.2).collect::<Vec<_>>());
        let cols: Vec<(String, String, f32)> = col_defs.into_iter()
            .zip(widths).map(|((h, f, _), w)| (h, f, w)).collect();
        let rows = bom_paper_rows(&self.data.raw, bom);
        let date = s(bom, "created_at").chars().take(10).collect::<String>().replace('-', "/");
        let version = fnum(bom, "version") as i64;
        let pad_x = tpl_pad_x(&tpl) as f32 * z;
        let pad_y = tpl_pad_y(&tpl) as f32 * z;
        let lh = tpl_param(&tpl, "line_height", 1.5, 1.0, 3.0) as f32;
        // 行高作最小高，长文本换行增高不截断（同 Excel/PDF）
        let cell = |text: String, w: f32, center: bool, h: f32| {
            let mut d = div().w(px(w)).flex_none().min_h(px(h))
                .px(px(pad_x)).py(px(pad_y))
                .line_height(px(13.33 * z * lh))
                .flex().items_center().border_r_1().border_color(rgb(0x9aa5b1))
                .whitespace_normal();
            if center {
                d = d.justify_center().text_center();
            }
            d.child(text)
        };
        let row_h_of = |texts: &[String], ws: &[f32], min_h: f32| -> f32 {
            let cells: Vec<(String, f64)> = texts.iter().cloned()
                .zip(ws.iter().map(|w| *w as f64)).collect();
            est_row_h(&cells, 13.33 * z as f64, lh as f64,
                      pad_x as f64, pad_y as f64, min_h as f64) as f32
        };
        // 左上 logo：exe 同目录 logo.png（约 76.7×15.8mm 同 Go 纸面 290px 宽），
        // 无图回退文字抬头
        let logo_el: gpui::AnyElement = match &self.logo_image {
            Some(img) => div().w(px(geom.mm(76.7))).flex_none().flex().items_center()
                .child(gpui::img(img.clone())
                    .w(px(geom.mm(76.7))).h(px(geom.mm(15.8))))
                .into_any_element(),
            None => div().w(px(geom.mm(76.7))).flex_none().flex().flex_col()
                .child(div().text_size(px(20. * z)).font_weight(gpui::FontWeight::BOLD)
                    .child(Some(s(&tpl, "company"))
                        .filter(|c| !c.is_empty())
                        .unwrap_or_else(|| "东莞市荃鼎医疗用品有限公司".into())))
                .into_any_element(),
        };
        let cw = geom.content_w();
        let mut paper = div().flex_1().w(px(cw))
            .flex().flex_col().text_color(rgb(0x111111))
            .child(div().flex().items_center().gap(px(12. * z))
                .child(logo_el)
                .child(div().flex_1().flex().justify_center()
                    .child(div().text_size(px(24. * z)).font_weight(gpui::FontWeight::BOLD)
                        .text_center().child(title)))
                .child(div().w(px(geom.mm(60.9))).flex_none().flex().flex_col()
                    .gap(px(4. * z))
                    .text_size(px(11. * z)).font_weight(gpui::FontWeight::BOLD)
                    .child(format!("文件编号 ：{}", s(bom, "item_code")))
                    .child(format!("版本：{version}.0"))
                    .child(format!("制定日期：{date}"))))
            .child(div().h(px(2. * z)).bg(rgb(0x111111)).mt(px(8. * z)))
            .child(div().flex().gap(px(12. * z)).py(px(8. * z))
                .text_size(px(13.33 * z))
                .font_weight(gpui::FontWeight::BOLD)
                .child(div().w(px(cw * 0.36)).flex_none()
                    .child(format!("客户名称：{}", s(bom, "customer"))))
                .child(div().w(px(cw * 0.27)).flex_none()
                    .child(format!("产品编码：{}", s(bom, "item_code"))))
                .child(div().flex_1()
                    .child(format!("产品名称：{}", s(prod, "name")))));
        // 表头
        let col_ws: Vec<f32> = cols.iter().map(|c| c.2).collect();
        let head_h = row_h_of(
            &cols.iter().map(|c| c.0.clone()).collect::<Vec<_>>(),
            &col_ws, row_h);
        let mut head = div().flex().bg(rgb(0xf2f4f7)).border_1()
            .border_color(rgb(0x9aa5b1)).text_size(px(13.33 * z))
            .font_weight(gpui::FontWeight::BOLD);
        for (label, _, w) in &cols {
            head = head.child(cell(label.clone(), *w, true, head_h));
        }
        paper = paper.child(head);
        let custom_of: Vec<String> = tpl.get("cols").and_then(|c| c.as_array())
            .map(|arr| arr.iter().map(|c| s(c, "custom")).collect())
            .unwrap_or_default();
        for r in &rows {
            let mut texts: Vec<(String, bool)> = Vec::new();
            for (ci, (_, field, _)) in cols.iter().enumerate() {
                let (text, center) = match field.as_str() {
                    "no" => (r.no.clone(), true),
                    "code" => (r.code.clone(), true),
                    "name" => (r.name.clone(), false),
                    "uom" => (r.uom.clone(), true),
                    "qty" => (r.qty_text.clone(), true),
                    "remark" => (r.remark.clone(), true),
                    "custom" => (custom_of.get(ci).cloned().unwrap_or_default(), true),
                    _ => (String::new(), true),
                };
                texts.push((text, center));
            }
            let rh = row_h_of(
                &texts.iter().map(|x| x.0.clone()).collect::<Vec<_>>(),
                &col_ws, row_h);
            let mut row = div().flex().border_l_1().border_r_1().border_b_1()
                .border_color(rgb(0x9aa5b1)).text_size(px(13.33 * z))
                .bg(if r.sub { rgb(0xfbfcfe) } else { rgb(0xffffff) });
            for ((text, center), (_, _, w)) in texts.into_iter().zip(cols.iter()) {
                row = row.child(cell(text, *w, center, rh));
            }
            paper = paper.child(row);
        }
        paper = paper.child(div().flex_1());
        if tpl.get("show_sign").and_then(|x| x.as_bool()).unwrap_or(true) {
            paper = paper.child(div().flex().items_center().h(px(52. * z))
                .text_size(px(13.33 * z))
                .child(div().w(px(cw * 0.34)).flex_none().child("编制："))
                .child(div().w(px(cw * 0.23)).flex_none().flex().justify_center().child("审核："))
                .child(div().flex_1().flex().justify_center().child("批准：")));
        }
        // 页脚 9 号字同 Excel/PDF；预览按内容高估算总页数（与导出分页口径一致）
        let est_pages = ((rows.len() as f32 * row_h + 180. * z) / geom.content_h().max(1.0)).ceil().max(1.0) as i64;
        paper = paper.child(div().flex().justify_between().text_size(px(12. * z))
            .text_color(rgb(0x333333))
            .child(div().w(px(cw * 0.21)).flex_none())
            .child(div().child(format!("第 1 / {est_pages} 页")))
            .child(div().child(format!("表单编号：{form_no}"))));
        paper_shell(&geom, tpl_override.is_some(), paper)
    }

    /// BOM 页上下两栏：上产品清单（一产品只列现行版，旧版历史版本切换），下纸面。
    fn render_boms(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        self.ensure_bom_selection();
        let products_all = self.bom_products();
        let q = self.search.trim().to_lowercase();
        let products: Vec<Value> = products_all.iter()
            .filter(|p| q.is_empty()
                || format!("{} {} {} {}", s(p, "code"), s(p, "name"), s(p, "spec"), s(p, "category"))
                    .to_lowercase().contains(&q))
            .cloned().collect();
        let prod = self.item_of(&self.bom_sel_product)
            .unwrap_or(Value::Object(Default::default()));
        let bom = self.current_bom();
        let versions = self.bom_versions(&self.bom_sel_product);
        let allowed = self.has_perm("boms");
        let btn_bg = if allowed { 0x2563eb } else { 0xb9c6d8 };
        let mut root = div().flex().flex_col().gap_3().size_full()
            .child(div().flex().items_center().gap_3()
                .child(div().text_xl().font_weight(gpui::FontWeight::BOLD).child("BOM 物料清单"))
                .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(format!(
                    "{} 个产品 · 点行看该产品 BOM；一产品只列现行版，旧版在「历史版本」里切换",
                    products_all.len())))
                .child(self.bom_btn("bom-new-product".into(), "＋ 新增产品".into(), btn_bg, 0xffffff)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_bom_new("");
                        window.focus(&this.focus, cx);
                        cx.notify();
                    }))));
        if !self.notice.is_empty() {
            root = root.child(div().text_sm().text_color(rgb(0x166534)).child(self.notice.clone()));
        }
        root = root.child(self.input_box(Field::Search, "搜索产品",
            &self.search.clone(), "输入产品编码 / 名称 / 规格即时过滤", cx));
        // 上栏：产品清单
        let cols: Vec<(&str, f32)> = vec![
            ("#", 44.), ("产品编码", 190.), ("产品名称", 370.), ("规格型号", 180.),
            ("物料组", 150.), ("版本", 80.), ("状态", 90.),
        ];
        let cell = |text: String, w: f32| div().w(px(w)).flex_none().pr_2()
            .whitespace_nowrap().overflow_hidden().text_ellipsis().child(text);
        let rows_data: Vec<Vec<String>> = products.iter().enumerate().map(|(i, p)| {
            let d = default_bom(&self.data.raw, &s(p, "code"));
            vec![
                format!("{}", i + 1),
                s(p, "code"),
                s(p, "name"),
                if s(p, "spec").is_empty() { "—".into() } else { s(p, "spec") },
                if s(p, "category").is_empty() { s(p, "group") } else { s(p, "category") },
                match &d {
                    Some(b) => format!("v{}.0", fnum(b, "version") as i64),
                    None => "未建BOM".into(),
                },
                match &d {
                    Some(b) => {
                        let st = s(b, "status");
                        if st.is_empty() { "草稿".into() } else { st }
                    }
                    None => String::new(),
                },
            ]
        }).collect();
        let codes: Vec<String> = products.iter().map(|p| s(p, "code")).collect();
        let sel = self.bom_sel_product.clone();
        let entity: Entity<Self> = cx.entity();
        let rows_rc = Rc::new(rows_data);
        let codes_rc = Rc::new(codes);
        let total = rows_rc.len();
        root = root.child(
            div().flex().flex_col().rounded_lg().bg(rgb(0xffffff)).border_1()
                .border_color(rgb(0xe2e8f2)).p_3().gap_2()
                .child(div().flex().px_3().py_2().rounded_md().bg(rgb(0xe8eef7))
                    .text_sm().font_weight(gpui::FontWeight::BOLD).overflow_hidden()
                    .children(cols.iter().map(|(name, w)| cell(name.to_string(), *w))))
                .child(uniform_list("bom-products", total, move |range, _window, _cx| {
                    range.map(|r| {
                        let row = &rows_rc[r];
                        let code = codes_rc[r].clone();
                        let entity = entity.clone();
                        div().id(SharedString::from(format!("bom-prod-{r}")))
                            .flex().items_center().px_3().h(px(32.)).overflow_hidden()
                            .border_b_1().border_color(rgb(0xeef2f7)).cursor_pointer()
                            .bg(if code == sel { rgb(0xeaf2fc) }
                                else if r % 2 == 0 { rgb(0xffffff) } else { rgb(0xf7fafc) })
                            .text_sm()
                            .on_click(move |_, window, cx| {
                                let code = code.clone();
                                entity.update(cx, |this, cx| {
                                    this.bom_sel_product = code;
                                    this.bom_sel_id = default_bom(&this.data.raw, &this.bom_sel_product)
                                        .map(|b| s(&b, "id")).unwrap_or_default();
                                    this.bom_confirm.clear();
                                    cx.notify();
                                });
                                window.refresh();
                            })
                            .children(row.iter().zip(cols.iter())
                                .map(|(text, (_, w))| cell(text.clone(), *w)))
                    }).collect()
                }).h(px(190.))));
        // 下栏：工具条 + 纸面 / 未建 BOM
        match bom {
            None => {
                let preset = self.bom_sel_product.clone();
                root = root.child(div().rounded_lg().bg(rgb(0xffffff)).border_1()
                    .border_color(rgb(0xe2e8f2)).p_6().flex().flex_col().gap_3().items_center()
                    .child(div().text_color(rgb(0x5b6b7f)).child(format!(
                        "产品「{}」还没有 BOM。", s(&prod, "name"))))
                    .child(self.bom_btn("bom-new-for-product".into(), "为该产品新建 BOM".into(),
                        btn_bg, 0xffffff)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_bom_new(&preset);
                            window.focus(&this.focus, cx);
                            cx.notify();
                        }))));
            }
            Some(bom) => {
                let id = s(&bom, "id");
                let version = fnum(&bom, "version") as i64;
                let status = s(&bom, "status");
                let status = if status.is_empty() { "草稿".to_string() } else { status };
                let paper_rows = bom_paper_rows(&self.data.raw, &bom).len();
                let mut bar = div().flex().items_center().gap_2().flex_wrap()
                    .child(div().font_weight(gpui::FontWeight::BOLD).child(s(&prod, "name")))
                    .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(format!(
                        "产品编码 {} · 版本 v{version}.0 · {paper_rows} 行（含子件）",
                        s(&bom, "item_code"))))
                    .child(div().px_2().py_1().rounded_md().text_sm()
                        .bg(if status == "定版" { rgb(0xdcfce7) } else { rgb(0xfef3c7) })
                        .child(status.clone()))
                    .when(fbool(&bom, "is_default"), |d| d.child(
                        div().px_2().py_1().rounded_md().text_sm().bg(rgb(0xdbeafe)).child("现行版")))
                    .when(!fbool(&bom, "is_active"), |d| d.child(
                        div().px_2().py_1().rounded_md().text_sm().bg(rgb(0xfee2e2)).child("已停用")));
                // 历史版本下拉选择
                let ver_ids: Vec<(String, String)> = versions.iter().map(|b| {
                    let st = s(b, "status");
                    (s(b, "id"), format!("v{}.0（{}）{}",
                        fnum(b, "version") as i64,
                        if st.is_empty() { "草稿".into() } else { st },
                        if fbool(b, "is_default") { " 现行版" } else { "" }))
                }).collect();
                bar = bar.child(self.bom_btn("bom-history".into(),
                    format!("历史版本 v{version}.0（{status}）▾"), 0xe8eef7, 0x17233a)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_dropdown("选择历史版本", ver_ids.clone(), |this, v| {
                            this.bom_sel_id = v;
                            this.bom_confirm.clear();
                        });
                        cx.notify();
                    })));
                let id_edit = id.clone();
                bar = bar.child(self.bom_btn("bom-edit".into(), "修改".into(), btn_bg, 0xffffff)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_bom_edit(&id_edit, false);
                        window.focus(&this.focus, cx);
                        cx.notify();
                    })));
                if status != "定版" {
                    if self.bom_confirm == "finalize" {
                        let id_fin = id.clone();
                        bar = bar
                            .child(div().text_sm().text_color(rgb(0xb91c1c))
                                .child("定版后该 BOM 成为现行版，确认？"))
                            .child(self.bom_btn("bom-finalize-yes".into(), "确认定版".into(),
                                0x0f766e, 0xffffff)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.bom_finalize_action(&id_fin);
                                    cx.notify();
                                })))
                            .child(self.bom_btn("bom-finalize-no".into(), "取消".into(),
                                0xe8eef7, 0x17233a)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.bom_confirm.clear();
                                    cx.notify();
                                })));
                    } else {
                        bar = bar.child(self.bom_btn("bom-finalize".into(), "定版".into(),
                            0x0f766e, 0xffffff)
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.bom_perm_ok() {
                                    this.bom_confirm = "finalize".into();
                                }
                                cx.notify();
                            })));
                    }
                }
                let id_rev = id.clone();
                bar = bar.child(self.bom_btn("bom-revise".into(), "升版".into(), 0xe8eef7, 0x17233a)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_bom_edit(&id_rev, true);
                        window.focus(&this.focus, cx);
                        cx.notify();
                    })));
                let id_copy = id.clone();
                bar = bar.child(self.bom_btn("bom-copy".into(), "复制到其它产品".into(),
                    0xe8eef7, 0x17233a)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if this.bom_perm_ok() {
                            this.bom_copy = Some(BomCopyUi { src_id: id_copy.clone(),
                                code_q: String::new(), name_q: String::new(),
                                item_code: String::new(), item_name: String::new(),
                                error: String::new() });
                            this.focus_field = Field::BomCopy(0);
                            window.focus(&this.focus, cx);
                        }
                        cx.notify();
                    })));
                let id_exp = id.clone();
                bar = bar.child(self.bom_btn("bom-explode".into(), "展开需求".into(),
                    0xe8eef7, 0x17233a)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.bom_explode = Some(id_exp.clone());
                        this.focus_field = Field::BomExplodeQty;
                        window.focus(&this.focus, cx);
                        cx.notify();
                    })));
                let id_xlsx = id.clone();
                bar = bar.child(self.bom_btn("bom-export-xlsx".into(),
                    "导出选中 Excel".into(), 0xe8eef7, 0x17233a)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.export_bom(&id_xlsx, false);
                        cx.notify();
                    })));
                let id_pdf = id.clone();
                bar = bar.child(self.bom_btn("bom-export-pdf".into(),
                    "导出选中 PDF 打印".into(), 0xe8eef7, 0x17233a)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.export_bom(&id_pdf, true);
                        cx.notify();
                    })));
                let id_tgl = id.clone();
                bar = bar.child(self.bom_btn("bom-toggle".into(),
                    if fbool(&bom, "is_active") { "停用".into() } else { "启用".into() },
                    0xe8eef7, 0x17233a)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.bom_toggle_active(&id_tgl);
                        cx.notify();
                    })));
                if self.bom_confirm == "delete" {
                    let id_del = id.clone();
                    bar = bar
                        .child(div().text_sm().text_color(rgb(0xb91c1c))
                            .child(format!("确认删除 BOM {id}？")))
                        .child(self.bom_btn("bom-delete-yes".into(), "确认删除".into(),
                            0xdc2626, 0xffffff)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.bom_delete_action(&id_del);
                                cx.notify();
                            })))
                        .child(self.bom_btn("bom-delete-no".into(), "取消".into(),
                            0xe8eef7, 0x17233a)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.bom_confirm.clear();
                                cx.notify();
                            })));
                } else {
                    bar = bar.child(self.bom_btn("bom-delete".into(), "删除".into(),
                        0xfee2e2, 0xb91c1c)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.bom_perm_ok() {
                                this.bom_confirm = "delete".into();
                            }
                            cx.notify();
                        })));
                }
                root = root.child(div().flex().flex_col().gap_2().flex_1().overflow_hidden()
                    .child(bar)
                    .child(self.paper_zoom_bar(cx))
                    .child(div().id("bom-paper-wrap").flex_1()
                        .overflow_y_scroll().overflow_x_scroll()
                        .bg(rgb(0xe8edf2)).rounded_lg().p_4()
                        .child(self.render_bom_paper(&bom, &prod))));
            }
        }
        root.into_any_element()
    }
}

// ---------- 生产通知单 / 工单核心（v0.6.0，逐条对齐 Go 版 main.go / index.html） ----------
// save/generate/transfer/finish/cancel/close/delete 均在克隆上执行，成功才提交回
// raw/counters：整单拒绝、不落半单（同 Go mutate 回滚）。台账只追加，单据类型同 Go：
// 领料 Material Transfer for Manufacture / 完工 Manufacture / 退料 Material Return。
#[derive(Clone, Default)]
struct NoticeLineInput {
    line_id: String, // 行稳定 id（删行后锁定行不错位；空=新行，保存时生成）
    item_code: String,
    spec_desc: String,
    gel_spec: String,
    substrate: String,
    qty: f64,
    uom: String,
    due_date: String,
    remark: String,
}
#[derive(Clone, Default)]
struct NoticeInput {
    id: String, // 空=自动生成 QDW+日期+6位序号（Go saveNotice）
    customer: String,
    order_no: String, // 空=通知单号
    salesman: String,
    date: String,
    lines: Vec<NoticeLineInput>,
    spare_note: String,
    payment: Vec<String>,
    shipping: String,
    freight: String,
    auditor: String,
    maker: String,
}
fn notice_lines_of(n: &Value) -> Vec<Value> {
    n.get("lines").and_then(|x| x.as_array()).cloned().unwrap_or_default()
}
fn wo_items_of(w: &Value) -> Vec<Value> {
    w.get("items").and_then(|x| x.as_array()).cloned().unwrap_or_default()
}
/// 通知单状态（Go noticeStatus）：草稿/待生产/生产中/已完成。
fn notice_status(raw: &HashMap<String, Vec<Value>>, n: &Value) -> &'static str {
    let lines = notice_lines_of(n);
    if lines.is_empty() {
        return "草稿";
    }
    let (mut done, mut started) = (0usize, 0usize);
    for ln in &lines {
        if let Some(wo) = find_in(raw, "work_orders", "id", &s(ln, "work_order_id")) {
            if !s(ln, "work_order_id").is_empty() && s(wo, "status") != "Cancelled" {
                started += 1;
                if ["Completed", "Closed"].contains(&s(wo, "status").as_str()) {
                    done += 1;
                }
            }
        }
    }
    if started == 0 {
        "待生产"
    } else if done == lines.len() {
        "已完成"
    } else {
        "生产中"
    }
}
/// 新建/编辑生产通知单（Go saveNotice + validateNotice）。
/// 已生成工单的行：工单关联保留、产品/数量锁定，且不能删行。锁定按行稳定
/// line_id 匹配（v0.9.0），删掉前面的未锁定行不会让锁定错位到下一行；
/// 旧数据无 line_id 时用 legacy-行序 占位（界面打开时同样生成），保存后落正式 id。
/// 注意 Go 版 NoticeLine 结构没有 line_id，Go 版编辑保存会丢掉它，之后 GPUI
/// 再编辑只能按 legacy-行序 对位（Go 共性，本批只改 GPUI）。
fn save_notice(raw: &mut HashMap<String, Vec<Value>>,
               counters: &mut serde_json::Map<String, Value>,
               edit_id: Option<&str>, input: &NoticeInput) -> Result<String, String> {
    let mut r = raw.clone();
    let mut c = counters.clone();
    let out = (|| -> Result<String, String> {
        let customer = input.customer.trim().to_string();
        active_customer(&r, &customer)?;
        active_person(&r, &input.salesman, "业务员", false)?;
        active_person(&r, &input.maker, "制表", false)?;
        active_person(&r, &input.auditor, "审核", false)?;
        if input.lines.is_empty() {
            return Err("至少要有一行产品".into());
        }
        let cur = match edit_id {
            Some(eid) => Some(find_in(&r, "notices", "id", eid)
                .ok_or_else(|| format!("生产通知单 {eid} 不存在"))?.clone()),
            None => None,
        };
        let cur_lines = cur.as_ref().map(notice_lines_of).unwrap_or_default();
        // 现有行有效 id：有 line_id 用它，没有用 legacy-原行序（与界面打开时一致）
        let cur_id = |idx: usize, cl: &Value| {
            let id = s(cl, "line_id");
            if id.is_empty() { format!("legacy-{idx}") } else { id }
        };
        // 输入行 id 不得重复（重复会让锁定匹配串行）
        {
            let mut seen: Vec<String> = Vec::new();
            for ln in &input.lines {
                let id = ln.line_id.trim();
                if !id.is_empty() {
                    if seen.iter().any(|x| x == id) {
                        return Err("通知单行标识重复，请关闭重开再编辑".into());
                    }
                    seen.push(id.to_string());
                }
            }
        }
        // 全部输入行都没带 id（旧调用方式）时按行序对位，兼容既有行为；
        // 带了 id 时严格按 id 匹配，删行不错位
        let positional = input.lines.iter().all(|ln| ln.line_id.trim().is_empty());
        let find_cur = |i: usize, ln: &NoticeLineInput| -> Option<Value> {
            if positional {
                cur_lines.get(i).cloned()
            } else if ln.line_id.trim().is_empty() {
                None
            } else {
                cur_lines.iter().enumerate()
                    .find(|(idx, cl)| cur_id(*idx, cl) == ln.line_id.trim())
                    .map(|(_, cl)| cl.clone())
            }
        };
        // 已生成工单的锁定行不能删除：按 id 查不到对应输入行即拦截
        for (idx, cl) in cur_lines.iter().enumerate() {
            let wo_id = s(cl, "work_order_id");
            if wo_id.is_empty()
                || find_in(&r, "work_orders", "id", &wo_id).is_none() {
                continue;
            }
            if wo_is_cancelled(&r, &wo_id) { continue; }
            let present = if positional {
                idx < input.lines.len()
            } else {
                input.lines.iter().any(|ln| ln.line_id.trim() == cur_id(idx, cl))
            };
            if !present {
                return Err(format!("已生成工单 {wo_id} 的行不能删除"));
            }
        }
        let mut lines_json: Vec<Value> = Vec::new();
        let mut used_ids: Vec<String> = Vec::new();
        for (i, ln) in input.lines.iter().enumerate() {
            let matched = find_cur(i, ln);
            let locked = matched.clone().filter(|cl| notice_line_locked(&r, cl));
            let (code, qty) = match &locked {
                Some(cl) => (s(cl, "item_code"), fnum(cl, "qty")),
                None => (ln.item_code.trim().to_string(), ln.qty),
            };
            let it = active_item(&r, &code, &format!("第 {} 行产品", i + 1))?;
            if !qty.is_finite() || qty <= EPS {
                return Err(format!("第 {} 行订单数量必须大于 0", i + 1));
            }
            let mut o = serde_json::Map::new();
            // 行稳定 id：沿用输入/原行 id，新行生成 NL-日期-序号，全单唯一
            let mut line_id = ln.line_id.trim().to_string();
            if line_id.is_empty() {
                if let Some(cl) = &matched {
                    line_id = cur_id(i, cl);
                }
            }
            if line_id.is_empty() || used_ids.contains(&line_id) {
                loop {
                    line_id = next_id(&mut c, "NL");
                    if !used_ids.contains(&line_id) { break; }
                }
            }
            used_ids.push(line_id.clone());
            o.insert("line_id".into(), Value::String(line_id));
            o.insert("item_code".into(), Value::String(code));
            set_opt(&mut o, "spec_desc", ln.spec_desc.trim());
            set_opt(&mut o, "gel_spec", ln.gel_spec.trim());
            set_opt(&mut o, "substrate", ln.substrate.trim());
            o.insert("qty".into(), json_num(qty));
            let uom = if ln.uom.trim().is_empty() { s(&it, "uom") } else { ln.uom.trim().into() };
            set_opt(&mut o, "uom", &uom);
            set_opt(&mut o, "due_date", ln.due_date.trim());
            set_opt(&mut o, "remark", ln.remark.trim());
            if let Some(cl) = &locked {
                o.insert("work_order_id".into(), Value::String(s(cl, "work_order_id")));
            }
            lines_json.push(Value::Object(o));
        }
        let (id, created) = match (&cur, edit_id) {
            (Some(cur), Some(eid)) => (eid.to_string(), s(cur, "created_at")),
            _ => {
                let mut id = input.id.trim().to_string();
                if id.is_empty() {
                    let n = c.get("QDW").and_then(|x| x.as_i64()).unwrap_or(0) + 1;
                    c.insert("QDW".into(), serde_json::json!(n));
                    id = format!("QDW{}{:06}", today_str().replace('-', ""), n);
                }
                if find_in(&r, "notices", "id", &id).is_some() {
                    return Err(format!("生产通知单号 {id} 已存在"));
                }
                (id, now_str())
            }
        };
        let mut o = serde_json::Map::new();
        o.insert("id".into(), Value::String(id.clone()));
        o.insert("customer".into(), Value::String(customer));
        let order_no = if input.order_no.trim().is_empty() && cur.is_none() {
            id.clone()
        } else {
            input.order_no.trim().to_string()
        };
        set_opt(&mut o, "order_no", &order_no);
        set_opt(&mut o, "salesman", input.salesman.trim());
        let date = if input.date.trim().is_empty() { today_str() } else { input.date.trim().into() };
        o.insert("date".into(), Value::String(date));
        o.insert("lines".into(), Value::Array(lines_json));
        set_opt(&mut o, "spare_note", input.spare_note.trim());
        // 部门确认固定格式打印签名、不填写（Go 纸面固定两行）；已有 confirm 数据原样保留
        if let Some(cur) = &cur {
            for k in ["confirm", "confirm_date"] {
                if let Some(v) = cur.get(k) {
                    if v.as_object().map(|m| !m.is_empty()).unwrap_or(false) {
                        o.insert(k.into(), v.clone());
                    }
                }
            }
        }
        let payment: Vec<Value> = input.payment.iter()
            .map(|p| Value::String(p.clone())).collect();
        if !payment.is_empty() {
            o.insert("payment".into(), Value::Array(payment));
        }
        set_opt(&mut o, "shipping", input.shipping.trim());
        set_opt(&mut o, "freight", input.freight.trim());
        set_opt(&mut o, "auditor", input.auditor.trim());
        set_opt(&mut o, "maker", input.maker.trim());
        o.insert("created_at".into(), Value::String(created));
        o.insert("modified_at".into(), Value::String(now_str()));
        let notices = r.entry("notices".into()).or_default();
        match notices.iter().position(|v| s(v, "id") == id) {
            Some(pos) => notices[pos] = Value::Object(o),
            None => notices.push(Value::Object(o)),
        }
        Ok(id)
    })()?;
    *raw = r;
    *counters = c;
    Ok(out)
}
/// 删除通知单（Go DELETE）：已生成未取消工单不能删。
fn delete_notice(raw: &mut HashMap<String, Vec<Value>>, id: &str) -> Result<(), String> {
    let n = find_in(raw, "notices", "id", id)
        .ok_or_else(|| format!("生产通知单 {id} 不存在"))?.clone();
    for ln in notice_lines_of(&n) {
        let wo_id = s(&ln, "work_order_id");
        if let Some(wo) = find_in(raw, "work_orders", "id", &wo_id) {
            if !wo_id.is_empty() && s(wo, "status") != "Cancelled" {
                return Err(format!("已生成工单 {wo_id}，不能删除通知单"));
            }
        }
    }
    if let Some(notices) = raw.get_mut("notices") {
        notices.retain(|v| s(v, "id") != id);
    }
    Ok(())
}

#[derive(Clone, Default)]
struct WoCreateInput {
    production_item: String,
    bom_id: String, // 空=默认 BOM（no_bom 时忽略）
    no_bom: bool,
    qty: f64,
    source_warehouse: String,
    wip_warehouse: String,
    fg_warehouse: String,
    skip_transfer: bool, // 直接消耗源仓
    explode: bool,       // 多级展开到原材料
    notice_id: String,
    planned_start: String,
    planned_end: String,
    description: String,
}
/// 建工单（Go createWorkOrder）：有 BOM 按所选/默认 BOM 生成需求（直接子件或
/// 多级展开），无 BOM（no_bom）需求手工添加、可不加物料直接完工。
fn create_work_order(raw: &mut HashMap<String, Vec<Value>>,
                     counters: &mut serde_json::Map<String, Value>,
                     input: &WoCreateInput) -> Result<String, String> {
    let mut r = raw.clone();
    let mut c = counters.clone();
    let out = (|| -> Result<String, String> {
        let it = active_item(&r, &input.production_item, "生产物料")?;
        let _ = &it;
        if !input.qty.is_finite() || input.qty <= EPS {
            return Err("工单数量必须大于 0".into());
        }
        if !input.skip_transfer
            && input.source_warehouse.trim() == input.wip_warehouse.trim()
            && !input.source_warehouse.trim().is_empty() {
            return Err(format!(
                "源仓库与在制仓不能相同（都是「{}」）：标准领料要从源仓领到在制仓，请改源仓库或在制仓；直接消耗模式可勾选「直接消耗源仓」",
                input.source_warehouse.trim()));
        }
        let mut bom: Option<Value> = None;
        let mut bom_id = String::new();
        if !input.no_bom {
            let found = if input.bom_id.trim().is_empty() {
                default_bom(&r, &input.production_item)
            } else {
                find_in(&r, "boms", "id", input.bom_id.trim()).cloned()
            };
            let b = found.ok_or_else(|| if input.bom_id.trim().is_empty() {
                format!("物料 {} 没有可用的 BOM，请先建 BOM，或勾选不引用 BOM", input.production_item)
            } else {
                format!("BOM {} 不存在", input.bom_id.trim())
            })?;
            if s(&b, "item_code") != input.production_item {
                return Err(format!("所选 BOM 不属于物料 {}", input.production_item));
            }
            if !fbool(&b, "is_active") {
                return Err("所选 BOM 已停用".into());
            }
            bom_id = s(&b, "id");
            bom = Some(b);
        }
        for wh in [&input.source_warehouse, &input.wip_warehouse, &input.fg_warehouse] {
            check_warehouse_usable(&r, wh)?;
        }
        let mut items_json: Vec<Value> = Vec::new();
        if let Some(b) = &bom {
            for req in explode_bom(&r, b, input.qty, input.explode) {
                active_item(&r, &req.item_code, "BOM 需求物料")?;
                if !req.qty.is_finite() || req.qty <= EPS {
                    return Err(format!(
                        "物料 {} 展开需求数量异常，请检查 BOM 用量/损耗率", req.item_code));
                }
                let src = if req.source_warehouse.is_empty() {
                    input.source_warehouse.clone()
                } else {
                    req.source_warehouse.clone()
                };
                let mut o = serde_json::Map::new();
                o.insert("item_code".into(), Value::String(req.item_code));
                o.insert("required_qty".into(), serde_json::json!(req.qty));
                o.insert("transferred_qty".into(), serde_json::json!(0));
                o.insert("consumed_qty".into(), serde_json::json!(0));
                o.insert("source_warehouse".into(), Value::String(src));
                o.insert("uom".into(), Value::String(req.uom));
                items_json.push(Value::Object(o));
            }
        }
        let id = next_id(&mut c, "WO");
        let mut o = serde_json::Map::new();
        o.insert("id".into(), Value::String(id.clone()));
        o.insert("production_item".into(), Value::String(input.production_item.clone()));
        o.insert("bom_id".into(), Value::String(bom_id));
        o.insert("qty".into(), json_num(input.qty));
        o.insert("produced_qty".into(), serde_json::json!(0));
        o.insert("status".into(), Value::String("Not Started".into()));
        set_opt(&mut o, "planned_start", input.planned_start.trim());
        set_opt(&mut o, "planned_end", input.planned_end.trim());
        o.insert("source_warehouse".into(), Value::String(input.source_warehouse.clone()));
        o.insert("wip_warehouse".into(), Value::String(input.wip_warehouse.clone()));
        o.insert("fg_warehouse".into(), Value::String(input.fg_warehouse.clone()));
        o.insert("skip_transfer".into(), Value::Bool(input.skip_transfer));
        o.insert("explode".into(), Value::Bool(input.explode));
        if input.no_bom {
            o.insert("no_bom".into(), Value::Bool(true));
        }
        o.insert("items".into(), Value::Array(items_json));
        set_opt(&mut o, "description", input.description.trim());
        set_opt(&mut o, "notice_id", input.notice_id.trim());
        o.insert("created_at".into(), Value::String(now_str()));
        o.insert("modified_at".into(), Value::String(now_str()));
        r.entry("work_orders".into()).or_default().push(Value::Object(o));
        Ok(id)
    })()?;
    *raw = r;
    *counters = c;
    Ok(out)
}
/// 独立新建工单（不经生产通知单，Go POST /work-orders + 手工需求行）：
/// 有 BOM 按所选/默认 BOM 生成需求，无 BOM（no_bom）需求手工添加、可不加物料
/// 直接完工；手工行在建单时一并加入（有 BOM 时为追加需求）。整单在克隆上执行，
/// 任一手工行校验失败（物料不存在/数量≤0/仓库不可用）整单回滚、不落半单。
/// manual=(物料编码, 需求数量, 源仓库)，源仓库空=工单源仓库。
fn create_standalone_work_order(raw: &mut HashMap<String, Vec<Value>>,
                                counters: &mut serde_json::Map<String, Value>,
                                input: &WoCreateInput,
                                manual: &[(String, f64, String)])
    -> Result<String, String> {
    let mut r = raw.clone();
    let mut c = counters.clone();
    let id = create_work_order(&mut r, &mut c, input)?;
    for (code, qty, wh) in manual {
        add_wo_item(&mut r, &id, code, *qty, wh)?;
    }
    *raw = r;
    *counters = c;
    Ok(id)
}
/// 为通知单指定行生成工单（Go generateNoticeWOs 的逐行版：每行可选所选/默认 BOM
/// 或不引用 BOM）。choices=(行序, bom选择) bom选择 ""=默认、"NONE"=不引用、其余=BOM id；
/// choices 为空=全部未生成行按默认 BOM（无 BOM 自动不引用，同 Go 批量生成）。
fn generate_notice_wos(raw: &mut HashMap<String, Vec<Value>>,
                       counters: &mut serde_json::Map<String, Value>,
                       notice_id: &str, choices: &[(usize, String)],
                       src_wh: &str, wip_wh: &str, fg_wh: &str,
                       explode: bool, skip_transfer: bool)
    -> Result<Vec<String>, String> {
    let mut r = raw.clone();
    let mut c = counters.clone();
    let out = (|| -> Result<Vec<String>, String> {
        let n = find_in(&r, "notices", "id", notice_id)
            .ok_or_else(|| format!("生产通知单 {notice_id} 不存在"))?.clone();
        let lines = notice_lines_of(&n);
        let targets: Vec<(usize, String)> = if choices.is_empty() {
            lines.iter().enumerate()
                .filter(|(_, ln)| !notice_line_locked(&r, ln))
                .map(|(i, _)| (i, String::new())).collect()
        } else {
            choices.to_vec()
        };
        if targets.is_empty() {
            return Err("没有可生成工单的行（都已生成过）".into());
        }
        let mut created: Vec<String> = Vec::new();
        for (idx, choice) in &targets {
            let ln = lines.get(*idx)
                .ok_or_else(|| format!("第 {} 行不存在", idx + 1))?.clone();
            let wo_id = s(&ln, "work_order_id");
            if notice_line_locked(&r, &ln) {
                return Err(format!("第 {} 行已生成工单 {wo_id}", idx + 1));
            }
            let code = s(&ln, "item_code");
            let (no_bom, bom_id) = if choice == "NONE" {
                (true, String::new())
            } else if choice.trim().is_empty() {
                (default_bom(&r, &code).is_none(), String::new())
            } else {
                (false, choice.trim().to_string())
            };
            let new_wo = create_work_order(&mut r, &mut c, &WoCreateInput {
                production_item: code,
                bom_id,
                no_bom,
                qty: fnum(&ln, "qty"),
                source_warehouse: src_wh.into(),
                wip_warehouse: wip_wh.into(),
                fg_warehouse: fg_wh.into(),
                skip_transfer,
                explode,
                notice_id: notice_id.into(),
                planned_start: String::new(),
                planned_end: s(&ln, "due_date"),
                description: format!("生产通知单 {notice_id}"),
            })?;
            if let Some(notices) = r.get_mut("notices") {
                if let Some(nv) = notices.iter_mut().find(|v| s(v, "id") == notice_id) {
                    if let Some(arr) = nv.get_mut("lines").and_then(|x| x.as_array_mut()) {
                        if let Some(o) = arr[*idx].as_object_mut() {
                            o.insert("work_order_id".into(), Value::String(new_wo.clone()));
                        }
                    }
                    if let Some(o) = nv.as_object_mut() {
                        o.insert("modified_at".into(), Value::String(now_str()));
                    }
                }
            }
            created.push(new_wo);
        }
        Ok(created)
    })()?;
    *raw = r;
    *counters = c;
    Ok(out)
}
/// 手工添加需求物料（Go POST /work-orders/{id}/items）。
fn add_wo_item(raw: &mut HashMap<String, Vec<Value>>, wo_id: &str,
               item_code: &str, qty: f64, source_wh: &str) -> Result<(), String> {
    let mut r = raw.clone();
    let out = (|| -> Result<(), String> {
        let wo = find_in(&r, "work_orders", "id", wo_id)
            .ok_or_else(|| format!("工单 {wo_id} 不存在"))?.clone();
        if ["Completed", "Closed", "Cancelled"].contains(&s(&wo, "status").as_str()) {
            return Err("工单已结束，不能再加需求物料".into());
        }
        let it = active_item(&r, item_code, "需求物料")?;
        if !qty.is_finite() || qty <= EPS {
            return Err("需求数量必须大于 0".into());
        }
        let src = if source_wh.trim().is_empty() {
            s(&wo, "source_warehouse")
        } else {
            source_wh.trim().to_string()
        };
        check_warehouse_usable(&r, &src)?;
        if let Some(wos) = r.get_mut("work_orders") {
            if let Some(wv) = wos.iter_mut().find(|v| s(v, "id") == wo_id) {
                let mut o = serde_json::Map::new();
                o.insert("item_code".into(), Value::String(item_code.into()));
                o.insert("required_qty".into(), json_num(qty));
                o.insert("transferred_qty".into(), serde_json::json!(0));
                o.insert("consumed_qty".into(), serde_json::json!(0));
                o.insert("source_warehouse".into(), Value::String(src));
                o.insert("uom".into(), Value::String(s(&it, "uom")));
                if let Some(arr) = wv.get_mut("items").and_then(|x| x.as_array_mut()) {
                    arr.push(Value::Object(o));
                } else if let Some(obj) = wv.as_object_mut() {
                    obj.insert("items".into(), Value::Array(vec![Value::Object(o)]));
                }
                if let Some(obj) = wv.as_object_mut() {
                    obj.insert("modified_at".into(), Value::String(now_str()));
                }
            }
        }
        Ok(())
    })()?;
    *raw = r;
    Ok(out)
}
fn update_wo(raw: &mut HashMap<String, Vec<Value>>, wo_id: &str,
             f: impl FnOnce(&mut serde_json::Map<String, Value>)) {
    if let Some(wos) = raw.get_mut("work_orders") {
        if let Some(wv) = wos.iter_mut().find(|v| s(v, "id") == wo_id) {
            if let Some(obj) = wv.as_object_mut() {
                f(obj);
                obj.insert("modified_at".into(), Value::String(now_str()));
            }
        }
    }
}
/// 领料（Go transferMaterial）：源仓→在制仓，FEFO、过期拦截、部分领料；
/// lines=(需求行序, 本次数量)。源仓即在制仓的行物料已在在制仓，只记已领不走台账
/// （Go 版此情形会报源/目标仓相同；此处按已在在制仓处理，结存不变）。
fn transfer_material(raw: &mut HashMap<String, Vec<Value>>,
                     counters: &mut serde_json::Map<String, Value>,
                     wo_id: &str, lines: &[(usize, f64)]) -> Result<String, String> {
    let mut r = raw.clone();
    let mut c = counters.clone();
    let out = (|| -> Result<String, String> {
        let wo = find_in(&r, "work_orders", "id", wo_id)
            .ok_or_else(|| format!("工单 {wo_id} 不存在"))?.clone();
        if fbool(&wo, "skip_transfer") {
            return Err("该工单为直接消耗模式，不需要领料，完工时直接扣原材料仓".into());
        }
        if !["Not Started", "In Process"].contains(&s(&wo, "status").as_str()) {
            return Err(format!("工单状态为 {}，不能领料", s(&wo, "status")));
        }
        let items = wo_items_of(&wo);
        let wip = s(&wo, "wip_warehouse");
        let mut se_lines: Vec<SeInputLine> = Vec::new();
        let mut updates: Vec<(usize, f64)> = Vec::new();
        for (idx, qty) in lines {
            if !qty.is_finite() || *qty < 0.0 {
                return Err(format!("需求第 {} 行领料数量必须是不小于 0 的数字", idx + 1));
            }
            if *qty <= EPS {
                continue;
            }
            let it = items.get(*idx)
                .ok_or_else(|| format!("需求第 {} 行不存在", idx + 1))?.clone();
            let remain = fnum(&it, "required_qty") - fnum(&it, "transferred_qty");
            if *qty > remain + 1e-6 {
                return Err(format!("物料 {} 领料 {} 超过未领需求 {}",
                    s(&it, "item_code"), fmt_qty(*qty), fmt_qty(round_p(remain, 6))));
            }
            if s(&it, "source_warehouse") != wip {
                se_lines.push(SeInputLine {
                    item_code: s(&it, "item_code"), qty: *qty,
                    source_warehouse: s(&it, "source_warehouse"),
                    target_warehouse: wip.clone(),
                    ..Default::default()
                });
            }
            updates.push((*idx, *qty));
        }
        if updates.is_empty() {
            return Err("没有要领的物料".into());
        }
        let se_id = if se_lines.is_empty() {
            String::new() // 全部已在在制仓：无台账移动
        } else {
            create_stock_entry_wo(&mut r, &mut c,
                "Material Transfer for Manufacture", wo_id,
                &format!("工单领料 {wo_id}"), &se_lines)?
        };
        update_wo(&mut r, wo_id, |obj| {
            if let Some(arr) = obj.get_mut("items").and_then(|x| x.as_array_mut()) {
                for (idx, qty) in &updates {
                    if let Some(o) = arr[*idx].as_object_mut() {
                        let cur = o.get("transferred_qty").and_then(|x| x.as_f64()).unwrap_or(0.0);
                        o.insert("transferred_qty".into(),
                            serde_json::json!(round_p(cur + qty, 6)));
                    }
                }
            }
            obj.insert("status".into(), Value::String("In Process".into()));
            if obj.get("actual_start").and_then(|x| x.as_str()).unwrap_or("").is_empty() {
                obj.insert("actual_start".into(), Value::String(now_str()));
            }
        });
        Ok(se_id)
    })()?;
    *raw = r;
    *counters = c;
    Ok(out)
}
/// 完工入库（Go finishWorkOrder）：按完工比例消耗在制仓（直接消耗模式扣源仓），
/// 成品入成品仓生成批次；分批完工，未领足/超额完工拦截；无需求物料可直接完工。
fn finish_work_order(raw: &mut HashMap<String, Vec<Value>>,
                     counters: &mut serde_json::Map<String, Value>,
                     wo_id: &str, qty: f64, batch_no: &str, expiry_date: &str)
    -> Result<String, String> {
    let mut r = raw.clone();
    let mut c = counters.clone();
    let out = (|| -> Result<String, String> {
        let wo = find_in(&r, "work_orders", "id", wo_id)
            .ok_or_else(|| format!("工单 {wo_id} 不存在"))?.clone();
        if !["Not Started", "In Process"].contains(&s(&wo, "status").as_str()) {
            return Err(format!("工单状态为 {}，不能完工", s(&wo, "status")));
        }
        if !qty.is_finite() || qty <= EPS {
            return Err("完工数量必须大于 0".into());
        }
        let wo_qty = fnum(&wo, "qty");
        let produced = fnum(&wo, "produced_qty");
        if !wo_qty.is_finite() || wo_qty <= EPS || !produced.is_finite() {
            return Err("工单数量数据异常，不能完工".into());
        }
        if produced + qty > wo_qty + 1e-6 {
            return Err(format!("完工数量超过工单剩余 {}", fmt_qty(round_p(wo_qty - produced, 6))));
        }
        check_warehouse_usable(&r, &s(&wo, "fg_warehouse"))
            .map_err(|e| format!("完工复查成品仓失败：{e}"))?;
        active_item(&r, &s(&wo, "production_item"), "生产物料")?;
        for it in wo_items_of(&wo) {
            active_item(&r, &s(&it, "item_code"), "工单需求物料")?;
        }
        let skip = fbool(&wo, "skip_transfer");
        let wip = s(&wo, "wip_warehouse");
        let items = wo_items_of(&wo);
        // 先算各物料本次应耗并校验（已领足 + FEFO 可用、过期拦截），全部通过才过账
        let mut cons: Vec<(usize, f64, Vec<(String, f64)>)> = Vec::new();
        for (i, it) in items.iter().enumerate() {
            let mut target = round_p(fnum(it, "required_qty") * (produced + qty) / wo_qty, 6);
            if produced + qty >= wo_qty - EPS {
                target = fnum(it, "required_qty");
            }
            let need = round_p(target - fnum(it, "consumed_qty"), 6);
            if need <= EPS {
                continue;
            }
            if !skip && fnum(it, "transferred_qty") + 1e-6 < target {
                return Err(format!(
                    "物料 {} 已领 {}，不足以完工 {}（累计需耗 {}），请先领料",
                    s(it, "item_code"), fmt_qty(fnum(it, "transferred_qty")),
                    fmt_qty(qty), fmt_qty(target)));
            }
            let wh = if skip { s(it, "source_warehouse") } else { wip.clone() };
            let allocs = allocate(&r, &s(it, "item_code"), &wh, need, "", true)?;
            cons.push((i, need, allocs));
        }
        let fg_item = find_in(&r, "items", "code", &s(&wo, "production_item"))
            .ok_or_else(|| format!("生产物料 {} 不存在", s(&wo, "production_item")))?.clone();
        let fg_batch = ensure_batch(&mut r, &mut c, &fg_item, batch_no, &today_str(), expiry_date)?;
        let se_id = next_id(&mut c, "SE");
        let mut details: Vec<Value> = Vec::new();
        let mut total_cost = 0.0;
        for (idx, _need, allocs) in &cons {
            let it = &items[*idx];
            let wh = if skip { s(it, "source_warehouse") } else { wip.clone() };
            for (batch, q) in allocs {
                let rate = post_sle(&mut r, &mut c, &se_id, "Manufacture", wo_id,
                    &s(it, "item_code"), &wh, batch, -*q, 0.0)?;
                let amt = round_p(q * rate, 4);
                total_cost += amt;
                let mut d = serde_json::Map::new();
                d.insert("item_code".into(), Value::String(s(it, "item_code")));
                d.insert("qty".into(), serde_json::json!(q));
                d.insert("uom".into(), Value::String(s(it, "uom")));
                d.insert("source_warehouse".into(), Value::String(wh.clone()));
                d.insert("batch_no".into(), Value::String(batch.clone()));
                d.insert("rate".into(), serde_json::json!(round_p(rate, 6)));
                d.insert("amount".into(), serde_json::json!(amt));
                details.push(Value::Object(d));
            }
        }
        let fg_rate = if qty > EPS { round_p(total_cost / qty, 6) } else { 0.0 };
        post_sle(&mut r, &mut c, &se_id, "Manufacture", wo_id,
            &s(&wo, "production_item"), &s(&wo, "fg_warehouse"), &fg_batch, qty, fg_rate)?;
        let mut d = serde_json::Map::new();
        d.insert("item_code".into(), Value::String(s(&wo, "production_item")));
        d.insert("qty".into(), json_num(qty));
        d.insert("uom".into(), Value::String(s(&fg_item, "uom")));
        d.insert("target_warehouse".into(), Value::String(s(&wo, "fg_warehouse")));
        d.insert("batch_no".into(), Value::String(fg_batch));
        d.insert("rate".into(), serde_json::json!(fg_rate));
        d.insert("amount".into(), serde_json::json!(round_p(total_cost, 4)));
        details.push(Value::Object(d));
        let mut se = serde_json::Map::new();
        se.insert("id".into(), Value::String(se_id.clone()));
        se.insert("purpose".into(), Value::String("Manufacture".into()));
        se.insert("posting_date".into(), Value::String(today_str()));
        se.insert("work_order_id".into(), Value::String(wo_id.into()));
        se.insert("status".into(), Value::String("Submitted".into()));
        se.insert("details".into(), Value::Array(details));
        se.insert("remarks".into(), Value::String(format!("工单完工 {wo_id}")));
        se.insert("created_at".into(), Value::String(now_str()));
        r.entry("stock_entries".into()).or_default().push(Value::Object(se));
        let new_produced = round_p(produced + qty, 6);
        update_wo(&mut r, wo_id, |obj| {
            if let Some(arr) = obj.get_mut("items").and_then(|x| x.as_array_mut()) {
                for (idx, need, _) in &cons {
                    if let Some(o) = arr[*idx].as_object_mut() {
                        let cur = o.get("consumed_qty").and_then(|x| x.as_f64()).unwrap_or(0.0);
                        o.insert("consumed_qty".into(),
                            serde_json::json!(round_p(cur + need, 6)));
                    }
                }
            }
            obj.insert("produced_qty".into(), serde_json::json!(new_produced));
            if obj.get("actual_start").and_then(|x| x.as_str()).unwrap_or("").is_empty() {
                obj.insert("actual_start".into(), Value::String(now_str()));
            }
            if new_produced >= wo_qty - EPS {
                obj.insert("status".into(), Value::String("Completed".into()));
                obj.insert("actual_end".into(), Value::String(now_str()));
            } else {
                obj.insert("status".into(), Value::String("In Process".into()));
            }
        });
        Ok(se_id)
    })()?;
    *raw = r;
    *counters = c;
    Ok(out)
}
/// 取消/关闭退料：已领未耗自动退回源仓（Material Return，过期批也可退回）；
/// 源仓即在制仓的行物料本就在源仓，不走台账。
fn return_wo_materials(r: &mut HashMap<String, Vec<Value>>,
                       c: &mut serde_json::Map<String, Value>,
                       wo: &Value, remarks: &str) -> Result<(), String> {
    if fbool(wo, "skip_transfer") {
        return Ok(());
    }
    let wip = s(wo, "wip_warehouse");
    let mut lines: Vec<SeInputLine> = Vec::new();
    for it in wo_items_of(wo) {
        let back = round_p(fnum(&it, "transferred_qty") - fnum(&it, "consumed_qty"), 6);
        if back > EPS && s(&it, "source_warehouse") != wip {
            lines.push(SeInputLine {
                item_code: s(&it, "item_code"), qty: back,
                source_warehouse: wip.clone(),
                target_warehouse: s(&it, "source_warehouse"),
                ..Default::default()
            });
        }
    }
    if !lines.is_empty() {
        create_stock_entry_wo(r, c, "Material Return", &s(wo, "id"), remarks, &lines)?;
    }
    Ok(())
}
/// 取消工单（Go cancelWorkOrder）：已完工不能取消、只能关闭；已领未耗退回源仓。
fn cancel_work_order(raw: &mut HashMap<String, Vec<Value>>,
                     counters: &mut serde_json::Map<String, Value>,
                     wo_id: &str) -> Result<(), String> {
    let mut r = raw.clone();
    let mut c = counters.clone();
    let out = (|| -> Result<(), String> {
        let wo = find_in(&r, "work_orders", "id", wo_id)
            .ok_or_else(|| format!("工单 {wo_id} 不存在"))?.clone();
        if ["Completed", "Cancelled", "Closed"].contains(&s(&wo, "status").as_str()) {
            return Err(format!("工单状态为 {}，不能取消", s(&wo, "status")));
        }
        if fnum(&wo, "produced_qty") > EPS {
            return Err(format!("工单已完工 {}，不能取消；可改为关闭（剩余不再生产）",
                fmt_qty(fnum(&wo, "produced_qty"))));
        }
        return_wo_materials(&mut r, &mut c, &wo, &format!("工单取消退料 {wo_id}"))?;
        update_wo(&mut r, wo_id, |obj| {
            obj.insert("status".into(), Value::String("Cancelled".into()));
        });
        Ok(())
    })()?;
    *raw = r;
    *counters = c;
    Ok(out)
}
/// 关闭工单（Go closeWorkOrder）：剩余不再生产，在制仓余料退回源仓。
fn close_work_order(raw: &mut HashMap<String, Vec<Value>>,
                    counters: &mut serde_json::Map<String, Value>,
                    wo_id: &str) -> Result<(), String> {
    let mut r = raw.clone();
    let mut c = counters.clone();
    let out = (|| -> Result<(), String> {
        let wo = find_in(&r, "work_orders", "id", wo_id)
            .ok_or_else(|| format!("工单 {wo_id} 不存在"))?.clone();
        if ["Completed", "Cancelled", "Closed"].contains(&s(&wo, "status").as_str()) {
            return Err(format!("工单状态为 {}，不能关闭", s(&wo, "status")));
        }
        return_wo_materials(&mut r, &mut c, &wo, &format!("工单关闭退料 {wo_id}"))?;
        update_wo(&mut r, wo_id, |obj| {
            obj.insert("status".into(), Value::String("Closed".into()));
            obj.insert("actual_end".into(), Value::String(now_str()));
        });
        Ok(())
    })()?;
    *raw = r;
    *counters = c;
    Ok(out)
}
/// 删除工单（Go DELETE）：只有未开工可删。
fn delete_work_order(raw: &mut HashMap<String, Vec<Value>>, wo_id: &str) -> Result<(), String> {
    let wo = find_in(raw, "work_orders", "id", wo_id)
        .ok_or_else(|| format!("工单 {wo_id} 不存在"))?.clone();
    if s(&wo, "status") != "Not Started" || fnum(&wo, "produced_qty") > 0.0 {
        return Err("只有未开工工单可删除，其余请取消/关闭".into());
    }
    if let Some(wos) = raw.get_mut("work_orders") {
        wos.retain(|v| s(v, "id") != wo_id);
    }
    Ok(())
}
/// 人员签名 data URI 解码（people.signature，SVG/PNG 等 base64）供 GPUI img 显示；
/// 无签名/格式不对返回 None，纸面回退显示姓名。
fn decode_signature(data_uri: &str) -> Option<(gpui::ImageFormat, Vec<u8>)> {
    let (head, b64) = data_uri.split_once(',')?;
    if !head.starts_with("data:") || !head.ends_with(";base64") {
        return None;
    }
    let mime = head.trim_start_matches("data:").trim_end_matches(";base64");
    let format = gpui::ImageFormat::from_mime_type(mime)?;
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
    if out.is_empty() { None } else { Some((format, out)) }
}


// ---------- 生产通知单 / 工单界面（v0.6.0） ----------
const PAY_OPTS: [&str; 7] = ["阿里平台", "货到付款", "现金", "含税", "月结", "全款",
    "订金 % +尾款出货前付清"];
const SHIP_OPTS: [&str; 3] = ["快递", "物流", "国际货代"];
const FREIGHT_OPTS: [&str; 3] = ["我司承担", "到付", "客户已预付"];
#[derive(Clone, Default)]
struct NoticeLineUi {
    line_id: String,
    code_q: String,
    name_q: String,
    item_code: String,
    item_name: String,
    uom: String,
    spec_desc: String,
    gel_spec: String,
    substrate: String,
    qty: String,
    due_date: String,
    remark: String,
    locked_wo: String, // 已生成工单：产品/数量锁定、不能删行
}
#[derive(Clone)]
struct NoticeFormUi {
    edit_id: Option<String>,
    id: String,
    customer: String,
    order_no: String,
    salesman: String,
    date: String,
    maker: String,
    auditor: String,
    spare_note: String,
    payment: Vec<String>,
    shipping: String,
    freight: String,
    lines: Vec<NoticeLineUi>,
    error: String,
}
#[derive(Clone)]
struct GenLineUi {
    idx: usize,
    item_code: String,
    item_name: String,
    qty: f64,
    uom: String,
    bom_choice: String, // ""=默认 BOM、"NONE"=不引用、其余=BOM id
    bom_options: Vec<String>,
}
#[derive(Clone)]
struct GenFormUi {
    notice_id: String,
    lines: Vec<GenLineUi>,
    source_warehouse: String,
    wip_warehouse: String,
    fg_warehouse: String,
    explode: bool,
    skip_transfer: bool,
    error: String,
}
#[derive(Clone, Default)]
struct WoAddUi {
    code_q: String,
    name_q: String,
    item_code: String,
    item_name: String,
    uom: String,
    qty: String,
    source_warehouse: String,
}
#[derive(Clone, Default)]
struct WoNewLineUi {
    code_q: String,
    name_q: String,
    item_code: String,
    item_name: String,
    uom: String,
    qty: String,
    source_warehouse: String,
}
#[derive(Clone)]
struct WoNewFormUi {
    code_q: String,
    name_q: String,
    item_code: String,
    item_name: String,
    uom: String,
    qty: String,
    bom_choice: String, // ""=默认 BOM、"NONE"=不引用、其余=BOM id
    source_warehouse: String,
    wip_warehouse: String,
    fg_warehouse: String,
    explode: bool,
    skip_transfer: bool,
    planned_start: String,
    planned_end: String,
    description: String,
    lines: Vec<WoNewLineUi>,
    error: String,
}

impl Erp {
    fn wo_perm_ok(&mut self) -> bool {
        if self.has_perm("workorders") {
            true
        } else {
            self.notice = format!("操作人 {} 没有生产通知单/工单权限，请在基础信息-人员里开通",
                self.operator);
            false
        }
    }
    /// 保存并刷新（并发检测/每日备份在 save_data，同 BOM persist）。
    fn persist(&mut self, raw: HashMap<String, Vec<Value>>,
               counters: serde_json::Map<String, Value>) -> Result<(), String> {
        match save_data(&self.data, &raw, &counters) {
            Ok(_) => {
                self.data = load_data();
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
    fn people_names(&self) -> Vec<String> {
        rows_of(&self.data.raw, "people").iter()
            .filter(|v| !fbool(v, "disabled"))
            .map(|v| s(v, "name")).filter(|n| !n.is_empty()).collect()
    }
    fn bin_qty_wh(&self, code: &str, wh: &str) -> f64 {
        compute_bins(&self.data.raw).iter()
            .filter(|((c, w, _), _)| c == code && w == wh)
            .map(|(_, (q, _, _))| *q).sum()
    }
    fn ensure_notice_selection(&mut self) {
        let notices = rows_of(&self.data.raw, "notices");
        if !notices.iter().any(|n| s(n, "id") == self.notice_sel) {
            self.notice_sel = notices.last().map(|n| s(n, "id")).unwrap_or_default();
        }
    }
    fn open_notice_new(&mut self) {
        if !self.wo_perm_ok() { return; }
        self.notice_form = Some(NoticeFormUi {
            edit_id: None, id: String::new(), customer: String::new(),
            order_no: String::new(), salesman: String::new(), date: today_str(),
            maker: String::new(), auditor: String::new(), spare_note: String::new(),
            payment: Vec::new(), shipping: "快递".into(), freight: "我司承担".into(),
            lines: vec![NoticeLineUi { qty: String::new(), due_date: today_str(),
                ..Default::default() }],
            error: String::new(),
        });
        self.focus_field = Field::NoticeHead(1);
        self.marked_range = None;
    }
    fn open_notice_edit(&mut self, id: &str) {
        if !self.wo_perm_ok() { return; }
        let Some(n) = find_in(&self.data.raw, "notices", "id", id).cloned() else { return };
        let mut lines: Vec<NoticeLineUi> = notice_lines_of(&n).iter().enumerate().map(|(idx, ln)| {
            let code = s(ln, "item_code");
            let it = self.item_of(&code);
            let wo_id = s(ln, "work_order_id");
            NoticeLineUi {
                // 旧数据/Go 版编辑过的行没有 line_id：用原行序 legacy-N 占位，
                // 本次删行后仍能对上锁定行，保存后落为正式 line_id
                line_id: {
                    let id = s(ln, "line_id");
                    if id.is_empty() { format!("legacy-{idx}") } else { id }
                },
                code_q: code.clone(),
                name_q: it.as_ref().map(|v| s(v, "name")).unwrap_or_default(),
                item_code: code,
                item_name: it.as_ref().map(|v| s(v, "name")).unwrap_or_default(),
                uom: s(ln, "uom"),
                spec_desc: s(ln, "spec_desc"),
                gel_spec: s(ln, "gel_spec"),
                substrate: s(ln, "substrate"),
                qty: fmt_full(fnum(ln, "qty")),
                due_date: s(ln, "due_date"),
                remark: s(ln, "remark"),
                locked_wo: if notice_line_locked(&self.data.raw, ln) {
                    wo_id
                } else { String::new() },
            }
        }).collect();
        if lines.is_empty() {
            lines.push(NoticeLineUi::default());
        }
        self.notice_form = Some(NoticeFormUi {
            edit_id: Some(id.into()), id: id.into(),
            customer: s(&n, "customer"), order_no: s(&n, "order_no"),
            salesman: s(&n, "salesman"), date: s(&n, "date"),
            maker: s(&n, "maker"), auditor: s(&n, "auditor"),
            spare_note: s(&n, "spare_note"),
            payment: n.get("payment").and_then(|x| x.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(|v| v.to_string()))
                    .filter(|v| !v.is_empty()).collect())
                .unwrap_or_default(),
            shipping: if s(&n, "shipping").is_empty() { "快递".into() } else { s(&n, "shipping") },
            freight: if s(&n, "freight").is_empty() { "我司承担".into() } else { s(&n, "freight") },
            lines, error: String::new(),
        });
        self.focus_field = Field::NoticeHead(1);
        self.marked_range = None;
    }
    /// 选客户带出：联系人/电话/地址显示，默认业务员（空时）/付款/发货/运费（Go noticeForm）。
    fn apply_customer_defaults(&mut self, name: &str) {
        let cust = rows_of(&self.data.raw, "customers").iter()
            .find(|v| s(v, "name") == name && !fbool(v, "disabled")).cloned();
        if let (Some(c), Some(f)) = (cust, &mut self.notice_form) {
            if f.salesman.trim().is_empty() && !s(&c, "salesman").is_empty() {
                f.salesman = s(&c, "salesman");
            }
            if !s(&c, "shipping").is_empty() {
                f.shipping = s(&c, "shipping");
            }
            if !s(&c, "freight").is_empty() {
                f.freight = s(&c, "freight");
            }
            if let Some(pay) = c.get("payment").and_then(|x| x.as_array()) {
                let pay: Vec<String> = pay.iter()
                    .filter_map(|x| x.as_str().map(|v| v.to_string()))
                    .filter(|v| !v.is_empty()).collect();
                if !pay.is_empty() {
                    f.payment = pay;
                }
            }
        }
    }
    fn submit_notice_form(&mut self) {
        let Some(form) = self.notice_form.clone() else { return };
        let mut lines: Vec<NoticeLineInput> = Vec::new();
        for (i, l) in form.lines.iter().enumerate() {
            // 已生成工单的锁定行产品/数量不可改，直接用锁定编码（核心再强制回原值）
            let code = if !l.locked_wo.is_empty() {
                l.item_code.clone()
            } else {
                match resolve_picker(&self.data.raw, &l.code_q, &l.name_q,
                                     &l.item_code, &l.item_name,
                                     &format!("第{}行", i + 1)) {
                    Ok(c) => c,
                    Err(e) => {
                        if let Some(f) = &mut self.notice_form { f.error = e; }
                        return;
                    }
                }
            };
            let Some(qty) = parse_qty(&l.qty) else {
                if let Some(f) = &mut self.notice_form {
                    f.error = format!("第{}行订单数量请输入数字", i + 1);
                }
                return;
            };
            // 按输入重新匹配到另一物料时，单位/规格跟着新物料走，不留旧物料的
            let (mut uom, mut spec_desc) = (l.uom.clone(), l.spec_desc.clone());
            if code != l.item_code {
                if let Some(it) = self.item_of(&code) {
                    if !s(&it, "uom").is_empty() { uom = s(&it, "uom"); }
                    let old_spec = self.item_of(&l.item_code)
                        .map(|v| s(&v, "spec")).unwrap_or_default();
                    if spec_desc.trim().is_empty() || spec_desc == old_spec {
                        spec_desc = s(&it, "spec");
                    }
                }
            }
            lines.push(NoticeLineInput {
                line_id: l.line_id.clone(),
                item_code: code, spec_desc,
                gel_spec: l.gel_spec.clone(), substrate: l.substrate.clone(),
                qty, uom, due_date: l.due_date.clone(),
                remark: l.remark.clone(),
            });
        }
        let input = NoticeInput {
            id: form.id.clone(), customer: form.customer.clone(),
            order_no: form.order_no.clone(), salesman: form.salesman.clone(),
            date: form.date.clone(), lines, spare_note: form.spare_note.clone(),
            payment: form.payment.clone(), shipping: form.shipping.clone(),
            freight: form.freight.clone(), auditor: form.auditor.clone(),
            maker: form.maker.clone(),
        };
        let mut raw = self.data.raw.clone();
        let mut counters = self.data.counters.clone();
        match save_notice(&mut raw, &mut counters, form.edit_id.as_deref(), &input) {
            Err(e) => {
                if let Some(f) = &mut self.notice_form { f.error = e; }
            }
            Ok(id) => match self.persist(raw, counters) {
                Ok(()) => {
                    self.notice_form = None;
                    self.focus_field = Field::Search;
                    self.notice_sel = id.clone();
                    self.notice_confirm_delete = false;
                    self.notice = format!("生产通知单 {id} 已保存");
                }
                Err(e) if e == "EXTERNAL_CHANGED" => {
                    self.notice_form = None;
                    self.focus_field = Field::Search;
                }
                Err(e) => {
                    if let Some(f) = &mut self.notice_form { f.error = e; }
                }
            },
        }
    }
    fn delete_notice_action(&mut self, id: &str) {
        if !self.delete_perm_ok("workorders", "生产通知单") {
            self.notice_confirm_delete = false;
            return;
        }
        if let Err(e) = snapshot_before_destructive("delete_notice") {
            self.notice = e; self.notice_confirm_delete = false; return;
        }
        let mut raw = self.data.raw.clone();
        let counters = self.data.counters.clone();
        match delete_notice(&mut raw, id) {
            Err(e) => { self.notice = e; self.notice_confirm_delete = false; }
            Ok(()) => match self.persist(raw, counters) {
                Ok(()) => {
                    self.notice_confirm_delete = false;
                    self.notice_sel.clear();
                    self.ensure_notice_selection();
                    self.notice = format!("生产通知单 {id} 已删除");
                }
                Err(e) if e == "EXTERNAL_CHANGED" => { self.notice_confirm_delete = false; }
                Err(e) => { self.notice = e; self.notice_confirm_delete = false; }
            },
        }
    }
    /// 打开生成工单：only_idx=Some 时只生成该行，None=全部未生成行；每行可选
    /// 默认 BOM / 指定版本 / 不引用 BOM，需求直接子件或多级展开，标准领料或直接消耗。
    fn open_generate(&mut self, notice_id: &str, only_idx: Option<usize>) {
        if !self.wo_perm_ok() { return; }
        let Some(n) = find_in(&self.data.raw, "notices", "id", notice_id).cloned() else { return };
        let whs = self.usable_warehouses();
        let pick = |want: &str| if whs.iter().any(|w| w == want) {
            want.to_string()
        } else {
            whs.first().cloned().unwrap_or_default()
        };
        let mut lines: Vec<GenLineUi> = Vec::new();
        for (i, ln) in notice_lines_of(&n).iter().enumerate() {
            if only_idx.map(|x| x != i).unwrap_or(false) {
                continue;
            }
            if notice_line_locked(&self.data.raw, ln) {
                continue;
            }
            let code = s(ln, "item_code");
            let mut bom_options = vec![String::new(), "NONE".to_string()];
            for b in rows_of(&self.data.raw, "boms") {
                if s(b, "item_code") == code && fbool(b, "is_active") {
                    bom_options.push(s(b, "id"));
                }
            }
            lines.push(GenLineUi {
                idx: i, item_code: code.clone(),
                item_name: self.item_of(&code).map(|v| s(&v, "name")).unwrap_or_default(),
                qty: fnum(ln, "qty"), uom: s(ln, "uom"),
                bom_choice: String::new(), bom_options,
            });
        }
        if lines.is_empty() {
            self.notice = "没有可生成工单的行（都已生成过）".into();
            return;
        }
        self.focus_field = Field::Dead;
        self.marked_range = None;
        self.gen_form = Some(GenFormUi {
            notice_id: notice_id.into(), lines,
            source_warehouse: pick("原材料仓"), wip_warehouse: pick("在制仓"),
            fg_warehouse: pick("成品仓"), explode: false, skip_transfer: false,
            error: String::new(),
        });
    }
    fn submit_generate(&mut self) {
        let Some(form) = self.gen_form.clone() else { return };
        let choices: Vec<(usize, String)> = form.lines.iter()
            .map(|l| (l.idx, l.bom_choice.clone())).collect();
        let mut raw = self.data.raw.clone();
        let mut counters = self.data.counters.clone();
        match generate_notice_wos(&mut raw, &mut counters, &form.notice_id, &choices,
            &form.source_warehouse, &form.wip_warehouse, &form.fg_warehouse,
            form.explode, form.skip_transfer) {
            Err(e) => {
                if let Some(f) = &mut self.gen_form { f.error = e; }
            }
            Ok(created) => match self.persist(raw, counters) {
                Ok(()) => {
                    self.gen_form = None;
                    self.notice_sel = form.notice_id.clone();
                    self.notice = format!("已生成工单 {}（{} 张），点「详情/领料/完工」执行",
                        created.join("、"), created.len());
                }
                Err(e) if e == "EXTERNAL_CHANGED" => { self.gen_form = None; }
                Err(e) => {
                    if let Some(f) = &mut self.gen_form { f.error = e; }
                }
            },
        }
    }
    /// 独立新建工单入口（不经生产通知单）：选产品/数量/仓库/BOM 版本或不引用，
    /// 需求可手工添加行，也可不加物料创建后直接完工。
    fn open_wo_new(&mut self) {
        if !self.wo_perm_ok() { return; }
        let whs = self.usable_warehouses();
        let pick = |want: &str| if whs.iter().any(|w| w == want) {
            want.to_string()
        } else {
            whs.first().cloned().unwrap_or_default()
        };
        let source = pick("原材料仓");
        self.wo_new_form = Some(WoNewFormUi {
            code_q: String::new(), name_q: String::new(),
            item_code: String::new(), item_name: String::new(), uom: String::new(),
            qty: "1000".into(), bom_choice: String::new(),
            source_warehouse: source.clone(), wip_warehouse: pick("在制仓"),
            fg_warehouse: pick("成品仓"), explode: false, skip_transfer: false,
            planned_start: today_str(), planned_end: String::new(),
            description: String::new(),
            lines: vec![WoNewLineUi { qty: "1".into(),
                source_warehouse: source, ..Default::default() }],
            error: String::new(),
        });
        self.focus_field = Field::WoNewHead(0);
        self.marked_range = None;
    }
    /// 提交独立工单；finish_now=true 时创建后立即全量完工（无需求或直接消耗
    /// 模式；需先领料的需求会整单拦截回滚，提示先创建再领料）。
    fn submit_wo_new(&mut self, finish_now: bool) {
        let Some(form) = self.wo_new_form.clone() else { return };
        let fail = |this: &mut Self, msg: String| {
            if let Some(f) = &mut this.wo_new_form { f.error = msg; }
        };
        let code = match resolve_picker(&self.data.raw, &form.code_q, &form.name_q,
                                        &form.item_code, &form.item_name, "生产产品") {
            Ok(c) => c,
            Err(e) => { fail(self, e); return; }
        };
        let Some(qty) = parse_qty(&form.qty).filter(|q| *q > 0.0) else {
            fail(self, "工单数量请输入大于 0 的数字".into());
            return;
        };
        let mut manual: Vec<(String, f64, String)> = Vec::new();
        for (i, l) in form.lines.iter().enumerate() {
            if l.code_q.trim().is_empty() && l.name_q.trim().is_empty()
                && l.item_code.is_empty() {
                continue; // 空行跳过：可不加物料直接完工
            }
            let lcode = match resolve_picker(&self.data.raw, &l.code_q, &l.name_q,
                                             &l.item_code, &l.item_name,
                                             &format!("手工需求第{}行", i + 1)) {
                Ok(c) => c,
                Err(e) => { fail(self, e); return; }
            };
            let Some(lqty) = parse_qty(&l.qty).filter(|q| *q > 0.0) else {
                fail(self, format!("手工需求第{}行数量请输入大于 0 的数字", i + 1));
                return;
            };
            manual.push((lcode, lqty, l.source_warehouse.clone()));
        }
        let (no_bom, bom_id) = if form.bom_choice == "NONE" {
            (true, String::new())
        } else {
            (false, form.bom_choice.clone())
        };
        let input = WoCreateInput {
            production_item: code, bom_id, no_bom, qty,
            source_warehouse: form.source_warehouse.clone(),
            wip_warehouse: form.wip_warehouse.clone(),
            fg_warehouse: form.fg_warehouse.clone(),
            skip_transfer: form.skip_transfer, explode: form.explode,
            notice_id: String::new(),
            planned_start: form.planned_start.clone(),
            planned_end: form.planned_end.clone(),
            description: form.description.clone(),
        };
        let mut raw = self.data.raw.clone();
        let mut counters = self.data.counters.clone();
        let created = create_standalone_work_order(&mut raw, &mut counters,
            &input, &manual).and_then(|id| {
                if finish_now {
                    finish_work_order(&mut raw, &mut counters, &id, qty, "", "")
                        .map(|_| id)
                } else {
                    Ok(id)
                }
            });
        match created {
            Err(e) => fail(self, if finish_now {
                format!("直接完工未执行（整单未创建）：{e}。可先点「创建工单」，再领料后完工。")
            } else { e }),
            Ok(id) => match self.persist(raw, counters) {
                Ok(()) => {
                    self.wo_new_form = None;
                    self.notice = if finish_now {
                        format!("独立工单 {id} 已创建并直接完工入库")
                    } else {
                        format!("独立工单 {id} 已创建（不经生产通知单），在工单详情领料/完工")
                    };
                    self.open_wo_detail(&id);
                }
                Err(e) if e == "EXTERNAL_CHANGED" => { self.wo_new_form = None; }
                Err(e) => fail(self, e),
            },
        }
    }
    fn open_wo_detail(&mut self, wo_id: &str) {
        self.wo_detail = Some(wo_id.into());
        self.wo_transfer = None;
        self.wo_finish = None;
        self.wo_confirm.clear();
        self.wo_error.clear();
        let src = find_in(&self.data.raw, "work_orders", "id", wo_id)
            .map(|w| s(w, "source_warehouse")).unwrap_or_default();
        self.wo_add = Some(WoAddUi { qty: "1".into(), source_warehouse: src,
            ..Default::default() });
        self.focus_field = Field::WoAdd(0);
        self.marked_range = None;
    }
    fn wo_action_persist(&mut self, raw: HashMap<String, Vec<Value>>,
                         counters: serde_json::Map<String, Value>,
                         ok_msg: String) {
        match self.persist(raw, counters) {
            Ok(()) => {
                self.wo_transfer = None;
                self.wo_finish = None;
                self.wo_confirm.clear();
                self.wo_error.clear();
                self.notice = ok_msg;
                // 工单已删除时关闭详情
                if let Some(id) = self.wo_detail.clone() {
                    if find_in(&self.data.raw, "work_orders", "id", &id).is_none() {
                        self.wo_detail = None;
                    } else {
                        let src = find_in(&self.data.raw, "work_orders", "id", &id)
                            .map(|w| s(w, "source_warehouse")).unwrap_or_default();
                        self.wo_add = Some(WoAddUi { qty: "1".into(),
                            source_warehouse: src, ..Default::default() });
                    }
                }
            }
            Err(e) if e == "EXTERNAL_CHANGED" => {
                self.wo_transfer = None;
                self.wo_finish = None;
                self.wo_confirm.clear();
            }
            Err(e) => { self.wo_error = e; self.wo_confirm.clear(); }
        }
    }
    fn submit_wo_add(&mut self) {
        let Some(wo_id) = self.wo_detail.clone() else { return };
        let Some(add) = self.wo_add.clone() else { return };
        let code = match resolve_picker(&self.data.raw, &add.code_q, &add.name_q,
                                        &add.item_code, &add.item_name, "要添加的物料") {
            Ok(c) => c,
            Err(e) => { self.wo_error = e; return; }
        };
        let Some(qty) = parse_qty(&add.qty) else {
            self.wo_error = "需求数量请输入数字".into();
            return;
        };
        let mut raw = self.data.raw.clone();
        let counters = self.data.counters.clone();
        match add_wo_item(&mut raw, &wo_id, &code, qty, &add.source_warehouse) {
            Err(e) => self.wo_error = e,
            Ok(()) => self.wo_action_persist(raw, counters,
                format!("需求物料 {code} 已添加")),
        }
    }
    fn submit_wo_transfer(&mut self) {
        let Some(wo_id) = self.wo_detail.clone() else { return };
        let Some(qtys) = self.wo_transfer.clone() else { return };
        let mut lines: Vec<(usize, f64)> = Vec::new();
        for (i, q) in qtys.iter().enumerate() {
            if q.trim().is_empty() {
                lines.push((i, 0.0));
            } else {
                match parse_qty(q) {
                    Some(v) => lines.push((i, v)),
                    None => {
                        self.wo_error = format!("需求第{}行领料数量请输入数字", i + 1);
                        return;
                    }
                }
            }
        }
        let mut raw = self.data.raw.clone();
        let mut counters = self.data.counters.clone();
        match transfer_material(&mut raw, &mut counters, &wo_id, &lines) {
            Err(e) => self.wo_error = e,
            Ok(se_id) => self.wo_action_persist(raw, counters, if se_id.is_empty() {
                "领料完成（物料已在在制仓，无台账移动）".into()
            } else {
                format!("领料完成，单据 {se_id} 已生成台账（源仓→在制仓）")
            }),
        }
    }
    fn submit_wo_finish(&mut self) {
        let Some(wo_id) = self.wo_detail.clone() else { return };
        let Some((qty_s, batch, expiry)) = self.wo_finish.clone() else { return };
        let Some(qty) = parse_qty(&qty_s) else {
            self.wo_error = "完工数量请输入数字".into();
            return;
        };
        let mut raw = self.data.raw.clone();
        let mut counters = self.data.counters.clone();
        match finish_work_order(&mut raw, &mut counters, &wo_id, qty,
            batch.trim(), expiry.trim()) {
            Err(e) => self.wo_error = e,
            Ok(se_id) => self.wo_action_persist(raw, counters,
                format!("完工入库完成，单据 {se_id} 已生成台账（成品入成品仓）")),
        }
    }
    fn wo_cancel_close_delete(&mut self, action: &str) {
        let Some(wo_id) = self.wo_detail.clone() else { return };
        if action == "delete" {
            if !self.delete_perm_ok("workorders", "工单") {
                self.wo_confirm.clear();
                return;
            }
        } else if !self.wo_perm_ok() {
            return;
        }
        if action == "delete" {
            if let Err(e) = snapshot_before_destructive("delete_wo") {
                self.wo_error = e; self.wo_confirm.clear(); return;
            }
        }
        let mut raw = self.data.raw.clone();
        let mut counters = self.data.counters.clone();
        let result = match action {
            "cancel" => cancel_work_order(&mut raw, &mut counters, &wo_id)
                .map(|_| format!("工单 {wo_id} 已取消，已领未耗物料已退回源仓")),
            "close" => close_work_order(&mut raw, &mut counters, &wo_id)
                .map(|_| format!("工单 {wo_id} 已关闭，在制仓余料已退回源仓")),
            _ => delete_work_order(&mut raw, &wo_id)
                .map(|_| format!("工单 {wo_id} 已删除")),
        };
        match result {
            Err(e) => { self.wo_error = e; self.wo_confirm.clear(); }
            Ok(msg) => self.wo_action_persist(raw, counters, msg),
        }
    }
    /// 下拉按钮：点开真下拉列表点选（open_dropdown）。
    fn cycle_btn(&self, id: String, label: String, w: f32) -> gpui::Stateful<gpui::Div> {
        div().id(SharedString::from(id)).w(px(w)).flex_none().h(px(32.)).px_2()
            .flex().items_center().rounded_md().border_1()
            .border_color(rgb(0xd4dce6)).bg(rgb(0xf7fafc)).text_sm().cursor_pointer()
            .child(div().whitespace_nowrap().overflow_hidden().text_ellipsis()
                .child(format!("{label} ▾")))
    }
}

impl Erp {
    /// 审核/制表签名调用：人员 signature 图片（SVG/PNG data URI）优先，无图显示姓名。
    fn signature_el(&self, name: &str) -> gpui::AnyElement {
        let sig = rows_of(&self.data.raw, "people").iter()
            .find(|p| s(p, "name") == name)
            .map(|p| s(p, "signature")).unwrap_or_default();
        match decode_signature(&sig) {
            Some((format, bytes)) => div().flex().items_center()
                .child(gpui::img(std::sync::Arc::new(
                    gpui::Image::from_bytes(format, bytes)))
                    .h(px(34. * self.paper_zoom))
                    .max_w(px(150. * self.paper_zoom)))
                .into_any_element(),
            None => div().child(name.to_string()).into_any_element(),
        }
    }
    /// 生产通知单纸面 SZQD-F-069（Go noticePaperHTML）：除抬头标题 22 号（29px）外
    /// 其他文字全 10 号（13.33px，仅限通知单）；部门确认固定格式两行不填写打印签名；
    /// 审核/制表签名调用；页脚公司 + 表单编号。列/信息栏/显隐照模板。
    fn render_notice_paper(&self, n: &Value) -> gpui::AnyElement {
        self.render_notice_paper_tpl(n, None)
    }
    fn render_notice_paper_tpl(&self, n: &Value,
                               tpl_override: Option<&Value>) -> gpui::AnyElement {
        let tpl = tpl_override.cloned()
            .unwrap_or_else(|| template_of(&self.data.raw, "notice"));
        let tget = |k: &str, dflt: &str| Some(s(&tpl, k))
            .filter(|v| !v.is_empty()).unwrap_or_else(|| dflt.into());
        let tshow = |k: &str| tpl.get(k)
            .and_then(|x| x.as_bool()).unwrap_or(true);
        // mm 精确缩放：页面/边距照模板，列宽% 按内容区 mm 比例，字号随缩放档
        let geom = paper_geom(&tpl, self.paper_zoom);
        let z = geom.zoom;
        let title = tget("title", "生产通知单");
        let form_no = tget("form_no", "SZQD-F-069");
        let company = tget("company",
            "东莞市荃鼎医疗用品有限公司 Dongguan Quanding Medical Supplies Co.,Ltd");
        let row_h = tpl_row_min_px(&tpl, 65.0) as f32 * z;
        let mut col_defs: Vec<(String, String, f64)> = tpl
            .get("cols").and_then(|c| c.as_array()).cloned()
            .map(|arr| arr.iter().map(|c| (
                s(c, "header"), s(c, "field"), fnum(c, "width"))).collect())
            .unwrap_or_default();
        if col_defs.is_empty() {
            col_defs = vec![
                ("序号".into(), "no".into(), 4.26),
                ("产品编号".into(), "item_code".into(), 13.71),
                ("产品名称".into(), "item_name".into(), 12.9),
                ("带扣/带线/其他规格描述".into(), "spec_desc".into(), 23.42),
                ("凝胶规格".into(), "gel_spec".into(), 7.65),
                ("基材规格&颜色".into(), "substrate".into(), 8.06),
                ("订单数量".into(), "qty_uom".into(), 7.03),
                ("订单交期".into(), "due_date".into(), 9.03),
                ("备注".into(), "remark".into(), 13.94),
            ];
        }
        let widths = geom.col_widths(
            &col_defs.iter().map(|c| c.2).collect::<Vec<_>>());
        let cols: Vec<(String, String, f32)> = col_defs.into_iter()
            .zip(widths).map(|((h, f, _), w)| (h, f, w)).collect();
        let infos: Vec<(String, String)> = tpl
            .get("infos").and_then(|c| c.as_array()).cloned()
            .map(|arr| arr.iter().map(|c| (s(c, "label"), s(c, "field"))).collect())
            .filter(|v: &Vec<(String, String)>| !v.is_empty())
            .unwrap_or_else(|| vec![
                ("客户名称".into(), "customer".into()),
                ("订单/合同号".into(), "order_no".into()),
                ("业务员".into(), "salesman".into()),
                ("日期".into(), "date".into()),
            ]);
        let dot = |d: &str| d.replace('-', ".");
        let info_val = |field: &str| -> String {
            match field {
                "date" => dot(&s(n, "date")),
                "customer_contact" | "customer_phone" | "customer_address" => {
                    let key = &field["customer_".len()..];
                    rows_of(&self.data.raw, "customers").iter()
                        .find(|c| s(c, "name") == s(n, "customer"))
                        .map(|c| s(c, key)).unwrap_or_default()
                }
                _ => s(n, field),
            }
        };
        let fs = px(13.33 * z); // 10 号字（随缩放档）
        let pad_x = tpl_pad_x(&tpl) as f32 * z;
        let pad_y = tpl_pad_y(&tpl) as f32 * z;
        let lh = tpl_param(&tpl, "line_height", 1.5, 1.0, 3.0) as f32;
        // 行高作最小高，长文本自动增高不截断（同 Excel/PDF 口径）
        let cell = |text: String, w: f32, center: bool, h: f32| {
            let mut d = div().w(px(w)).flex_none().min_h(px(h))
                .px(px(pad_x)).py(px(pad_y))
                .line_height(px(13.33 * z * lh))
                .flex().items_center().border_r_1().border_color(rgb(0x333333))
                .whitespace_normal();
            if center {
                d = d.justify_center().text_center();
            }
            d.child(text)
        };
        let row_h_of = |texts: &[String], ws: &[f32], min_h: f32| -> f32 {
            let cells: Vec<(String, f64)> = texts.iter().cloned()
                .zip(ws.iter().map(|w| *w as f64)).collect();
            est_row_h(&cells, 13.33 * z as f64, lh as f64,
                      pad_x as f64, pad_y as f64, min_h as f64) as f32
        };
        let total_w: f32 = cols.iter().map(|c| c.2).sum();
        let mut paper = div().flex_1().w(px(geom.content_w()))
            .flex().flex_col().text_color(rgb(0x111111))
            .text_size(fs)
            .child(div().flex().justify_center()
                .child(div().text_size(px(29. * z)).font_weight(gpui::FontWeight::BOLD)
                    .text_center().child(title)))
            .child(div().flex().flex_wrap()
                .gap_x(px(24. * z)).gap_y(px(4. * z)).py(px(8. * z))
                .children(infos.iter().map(|(label, field)| {
                    div().max_w(px(total_w))
                        .child(format!("{label}：{}", info_val(field)))
                })));
        // 表头
        let head_texts: Vec<String> = cols.iter().map(|c| c.0.clone()).collect();
        let col_ws: Vec<f32> = cols.iter().map(|c| c.2).collect();
        let head_h = row_h_of(&head_texts, &col_ws, 40. * z);
        let mut head = div().flex().border_1().border_color(rgb(0x333333));
        for (label, _, w) in &cols {
            head = head.child(cell(label.clone(), *w, true, head_h));
        }
        paper = paper.child(head);
        for (i, ln) in notice_lines_of(n).iter().enumerate() {
            let it = self.item_of(&s(ln, "item_code"));
            let mut texts: Vec<(String, bool)> = Vec::new();
            for (_, field, _) in &cols {
                let (text, center) = match field.as_str() {
                    "no" => (format!("{}", i + 1), true),
                    "item_code" => (s(ln, "item_code"), true),
                    "item_name" => (it.as_ref().map(|v| s(v, "name")).unwrap_or_default(), false),
                    "spec_desc" => (s(ln, "spec_desc"), false),
                    "gel_spec" => (s(ln, "gel_spec"), true),
                    "substrate" => (s(ln, "substrate"), true),
                    "qty" => (fmt_qty(fnum(ln, "qty")), true),
                    "uom" => (s(ln, "uom"), true),
                    "qty_uom" => (format!("{}{}", fmt_qty(fnum(ln, "qty")), s(ln, "uom")), true),
                    "due_date" => (dot(&s(ln, "due_date")), true),
                    "remark" => (s(ln, "remark"), false),
                    "item_spec" => (it.as_ref().map(|v| s(v, "spec")).unwrap_or_default(), false),
                    "item_group" => (it.as_ref().map(|v| s(v, "group")).unwrap_or_default(), true),
                    "item_category" => (it.as_ref().map(|v| s(v, "category")).unwrap_or_default(), true),
                    "item_uom" => (it.as_ref().map(|v| s(v, "uom")).unwrap_or_default(), true),
                    _ => (String::new(), true),
                };
                texts.push((text, center));
            }
            let rh = row_h_of(
                &texts.iter().map(|x| x.0.clone()).collect::<Vec<_>>(),
                &col_ws, row_h);
            let mut row = div().flex().border_l_1().border_r_1().border_b_1()
                .border_color(rgb(0x333333));
            for ((text, center), (_, _, w)) in texts.into_iter().zip(cols.iter()) {
                row = row.child(cell(text, *w, center, rh));
            }
            paper = paper.child(row);
        }
        if tshow("show_spare") {
            let w3: f32 = cols.iter().take(3).map(|c| c.2).sum();
            let rest: f32 = cols.iter().skip(3).map(|c| c.2).sum();
            let spare = if s(n, "spare_note").is_empty() {
                "/".to_string()
            } else {
                s(n, "spare_note")
            };
            let sh = row_h_of(&["备品说明：".into(), spare.clone()],
                              &[w3, rest], 26.7 * z);
            paper = paper.child(div().flex().border_l_1().border_r_1().border_b_1()
                .border_color(rgb(0x333333))
                .child(cell("备品说明：".into(), w3, false, sh))
                .child(cell(spare, rest, false, sh)));
        }
        // 文件确认部门：固定格式两行，跨列宽度以 Excel 原表为准
        // （标签 A:B、技术 C、生产 D、采购 E:F、品质 G:H、财务 I），
        // 同 Excel/PDF；标签格跨两行合并。
        let depts = ["技术部", "生产部", "采购部", "品质部", "财务部"];
        let seg_ws: Vec<f32> = dept_confirm_widths(
            &col_ws.iter().map(|w| *w as f64).collect::<Vec<_>>())
            .iter().map(|w| *w as f32).collect();
        let dept_texts: Vec<String> = std::iter::once("文件确认部门：".to_string())
            .chain(depts.iter().map(|d| format!("{d}："))).collect();
        let date_texts: Vec<String> = std::iter::once(String::new())
            .chain(depts.iter().map(|_| "日期：".to_string())).collect();
        let dh1 = row_h_of(&dept_texts, &seg_ws, 34. * z);
        let dh2 = row_h_of(&date_texts, &seg_ws, 34. * z);
        let mut dept_row1 = div().flex().border_b_1()
            .border_color(rgb(0x333333));
        let mut dept_row2 = div().flex();
        for (i, d) in depts.iter().enumerate() {
            dept_row1 = dept_row1.child(
                cell(format!("{d}："), seg_ws[i + 1], false, dh1));
            dept_row2 = dept_row2.child(
                cell("日期：".into(), seg_ws[i + 1], false, dh2));
        }
        paper = paper.child(div().flex().border_l_1().border_r_1().border_b_1()
            .border_color(rgb(0x333333))
            .child(cell("文件确认部门：".into(), seg_ws[0], true, dh1 + dh2))
            .child(div().flex().flex_col().child(dept_row1).child(dept_row2)));
        let check_line = |label: &str, opts: &[&str], sel: &[String]| {
            let text = opts.iter()
                .map(|o| format!("{} {o}", if sel.iter().any(|x| x == o) { "☑" } else { "□" }))
                .collect::<Vec<_>>().join("    ");
            div().py(px(4. * z)).child(format!("{label}：  {text}"))
        };
        if tshow("show_payment") {
            let payment: Vec<String> = n.get("payment").and_then(|x| x.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(|v| v.to_string())).collect())
                .unwrap_or_default();
            paper = paper.child(check_line("付款方式", &PAY_OPTS, &payment));
        }
        if tshow("show_shipping") {
            paper = paper.child(check_line("发货方式",
                &["国际货代", "快递", "物流"], &[s(n, "shipping")]));
        }
        if tshow("show_freight") {
            paper = paper.child(check_line("运费支付",
                &["客户已预付", "到付", "我司承担"], &[s(n, "freight")]));
        }
        if tshow("show_sign") {
            paper = paper.child(div().flex().gap(px(96. * z))
                .px(px(64. * z)).pt(px(12. * z)).items_center()
                .child(div().flex().items_center().gap_1().child("审核：")
                    .child(self.signature_el(&s(n, "auditor"))))
                .child(div().flex().items_center().gap_1().child("制表：")
                    .child(self.signature_el(&s(n, "maker")))));
        }
        paper = paper.child(div().flex_1())
            .child(div().flex().justify_between().gap(px(12. * z)).pt(px(24. * z))
            .child(div().flex_1().child(company))
            .child(div().flex_none().child(format!("表单编号：{form_no}"))));
        paper_shell(&geom, tpl_override.is_some(), paper)
    }

    /// 生产通知单页上下两栏：上清单、下纸面 + 生产执行（工单）；
    /// 全部工单走左侧「工单」独立入口（v0.10.0，不限 50 张）。
    fn render_notices(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        self.ensure_notice_selection();
        let q = self.search.trim().to_lowercase();
        let mut notices: Vec<Value> = rows_of(&self.data.raw, "notices").to_vec();
        notices.reverse();
        let total_count = notices.len();
        let rows: Vec<Value> = notices.iter().filter(|n| {
            if q.is_empty() {
                return true;
            }
            let mut hay = format!("{} {} {} {}",
                s(n, "id"), s(n, "customer"), s(n, "order_no"), s(n, "salesman"));
            for ln in notice_lines_of(n) {
                hay.push_str(&format!(" {} {}",
                    s(&ln, "item_code"),
                    self.item_of(&s(&ln, "item_code")).map(|v| s(&v, "name"))
                        .unwrap_or_default()));
            }
            hay.to_lowercase().contains(&q)
        }).cloned().collect();
        let sel = self.notice_sel.clone();
        let current = notices.iter().find(|n| s(n, "id") == sel).cloned();
        let allowed = self.has_perm("workorders");
        let btn_bg = if allowed { 0x2563eb } else { 0xb9c6d8 };
        let mut root = div().flex().flex_col().gap_3().size_full()
            .child(div().flex().items_center().gap_3()
                .child(div().text_xl().font_weight(gpui::FontWeight::BOLD)
                    .child("生产通知单"))
                .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(format!(
                    "{total_count} 张 · 上栏清单点行看下栏纸面（SZQD-F-069）；生成工单后领料/完工走库存台账")))
                .child(self.bom_btn("notice-new".into(), "＋ 新建生产通知单".into(),
                    btn_bg, 0xffffff)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_notice_new();
                        window.focus(&this.focus, cx);
                        cx.notify();
                    })))
                .child(self.bom_btn("wo-new-standalone".into(),
                    "＋ 独立新建工单".into(), 0x0f766e, 0xffffff)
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
            &self.search.clone(), "搜索单号 / 客户 / 订单号 / 产品", cx));
        // 上栏清单
        let cols: Vec<(&str, f32)> = vec![
            ("#", 44.), ("通知单号", 180.), ("客户名称", 180.), ("订单/合同号", 180.),
            ("业务员", 90.), ("日期", 100.), ("产品行", 70.), ("总数量", 90.),
            ("状态", 80.),
        ];
        let cell = |text: String, w: f32| div().w(px(w)).flex_none().pr_2()
            .whitespace_nowrap().overflow_hidden().text_ellipsis().child(text);
        let rows_data: Vec<Vec<String>> = rows.iter().enumerate().map(|(i, n)| {
            let lines = notice_lines_of(n);
            vec![
                format!("{}", i + 1), s(n, "id"), s(n, "customer"),
                if s(n, "order_no").is_empty() { "—".into() } else { s(n, "order_no") },
                if s(n, "salesman").is_empty() { "—".into() } else { s(n, "salesman") },
                s(n, "date"), format!("{}", lines.len()),
                fmt_qty(lines.iter().map(|l| fnum(l, "qty")).sum()),
                notice_status(&self.data.raw, n).to_string(),
            ]
        }).collect();
        let ids: Vec<String> = rows.iter().map(|n| s(n, "id")).collect();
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
                .child(uniform_list("notice-list", total, move |range, _window, _cx| {
                    range.map(|r| {
                        let row = &rows_rc[r];
                        let id = ids_rc[r].clone();
                        let entity = entity.clone();
                        div().id(SharedString::from(format!("notice-row-{r}")))
                            .flex().items_center().px_3().h(px(32.)).overflow_hidden()
                            .border_b_1().border_color(rgb(0xeef2f7)).cursor_pointer()
                            .bg(if id == sel { rgb(0xeaf2fc) }
                                else if r % 2 == 0 { rgb(0xffffff) } else { rgb(0xf7fafc) })
                            .text_sm()
                            .on_click(move |_, window, cx| {
                                let id = id.clone();
                                entity.update(cx, |this, cx| {
                                    this.notice_sel = id;
                                    this.notice_confirm_delete = false;
                                    cx.notify();
                                });
                                window.refresh();
                            })
                            .children(row.iter().zip(cols.iter())
                                .map(|(text, (_, w))| cell(text.clone(), *w)))
                    }).collect()
                }).h(px(150.))));
        // 下栏：工具条 + 纸面 + 执行
        match current {
            None => {
                root = root.child(div().rounded_lg().bg(rgb(0xffffff)).border_1()
                    .border_color(rgb(0xe2e8f2)).p_6().flex().justify_center()
                    .child(div().text_color(rgb(0x5b6b7f))
                        .child("暂无生产通知单，点「新建生产通知单」；也可点「独立新建工单」不经通知单直接开工单")));
            }
            Some(n) => {
                let id = s(&n, "id");
                let lines = notice_lines_of(&n);
                let has_wo = lines.iter().any(|ln| {
                    let wo_id = s(ln, "work_order_id");
                    !wo_id.is_empty()
                        && find_in(&self.data.raw, "work_orders", "id", &wo_id)
                            .map(|w| s(w, "status") != "Cancelled").unwrap_or(false)
                });
                let can_gen = lines.iter().any(|ln| !notice_line_locked(&self.data.raw, ln));
                let mut bar = div().flex().items_center().gap_2().flex_wrap()
                    .child(div().font_weight(gpui::FontWeight::BOLD).child(s(&n, "customer")))
                    .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(format!(
                        "{id} · {} 行产品 · {}", lines.len(),
                        notice_status(&self.data.raw, &n))));
                let id_edit = id.clone();
                bar = bar.child(self.bom_btn("notice-edit".into(), "修改".into(), btn_bg, 0xffffff)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_notice_edit(&id_edit);
                        window.focus(&this.focus, cx);
                        cx.notify();
                    })));
                let id_xlsx = id.clone();
                bar = bar.child(self.bom_btn("notice-export-xlsx".into(),
                    "导出选中 Excel".into(), 0xe8eef7, 0x17233a)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.export_notice(&id_xlsx, false);
                        cx.notify();
                    })));
                let id_pdf = id.clone();
                bar = bar.child(self.bom_btn("notice-export-pdf".into(),
                    "导出选中 PDF 打印".into(), 0xe8eef7, 0x17233a)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.export_notice(&id_pdf, true);
                        cx.notify();
                    })));
                if can_gen {
                    let id_gen = id.clone();
                    bar = bar.child(self.bom_btn("notice-generate".into(),
                        "生成工单".into(), 0x0f766e, 0xffffff)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_generate(&id_gen, None);
                            cx.notify();
                        })));
                }
                if !has_wo {
                    if self.notice_confirm_delete {
                        let id_del = id.clone();
                        bar = bar
                            .child(div().text_sm().text_color(rgb(0xb91c1c))
                                .child(format!("确认删除通知单 {id}？")))
                            .child(self.bom_btn("notice-delete-yes".into(),
                                "确认删除".into(), 0xdc2626, 0xffffff)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.delete_notice_action(&id_del);
                                    cx.notify();
                                })))
                            .child(self.bom_btn("notice-delete-no".into(),
                                "取消".into(), 0xe8eef7, 0x17233a)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.notice_confirm_delete = false;
                                    cx.notify();
                                })));
                    } else {
                        bar = bar.child(self.bom_btn("notice-delete".into(),
                            "删除".into(), 0xfee2e2, 0xb91c1c)
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.wo_perm_ok() {
                                    this.notice_confirm_delete = true;
                                }
                                cx.notify();
                            })));
                    }
                }
                let mut lower = div().id("notice-lower").flex_1().overflow_y_scroll()
                    .flex().flex_col().gap_3()
                    .child(self.paper_zoom_bar(cx))
                    .child(div().id("notice-paper-wrap").bg(rgb(0xe8edf2))
                        .rounded_lg().p_4().overflow_x_scroll()
                        .child(self.render_notice_paper(&n)));
                // 生产执行（工单）
                let mut exec = div().rounded_lg().bg(rgb(0xffffff)).border_1()
                    .border_color(rgb(0xe2e8f2)).p_4().flex().flex_col().gap_2()
                    .child(div().font_weight(gpui::FontWeight::BOLD)
                        .child("生产执行（工单）"));
                let ecols: Vec<(&str, f32)> = vec![
                    ("产品编码", 160.), ("产品名称", 220.), ("订单数量", 110.),
                    ("工单号", 180.), ("已完工", 90.), ("进度", 70.), ("状态", 90.),
                ];
                exec = exec.child(div().flex().px_3().py_2().rounded_md()
                    .bg(rgb(0xe8eef7)).text_sm().font_weight(gpui::FontWeight::BOLD)
                    .children(ecols.iter().map(|(name, w)| cell(name.to_string(), *w))));
                for (i, ln) in lines.iter().enumerate() {
                    let code = s(ln, "item_code");
                    let name = self.item_of(&code).map(|v| s(&v, "name")).unwrap_or_default();
                    let wo_id = s(ln, "work_order_id");
                    let wo = find_in(&self.data.raw, "work_orders", "id", &wo_id)
                        .filter(|_| !wo_id.is_empty()).cloned();
                    let mut row = div().flex().items_center().px_3().py_2()
                        .border_b_1().border_color(rgb(0xeef2f7)).text_sm()
                        .child(cell(code.clone(), 160.))
                        .child(cell(name, 220.))
                        .child(cell(format!("{} {}", fmt_qty(fnum(ln, "qty")),
                            s(ln, "uom")), 110.));
                    match wo {
                        Some(w) => {
                            let pct = if fnum(&w, "qty") > EPS {
                                (fnum(&w, "produced_qty") / fnum(&w, "qty") * 100.0)
                                    .min(100.0)
                            } else { 0.0 };
                            let wid = s(&w, "id");
                            row = row
                                .child(cell(wid.clone(), 180.))
                                .child(cell(fmt_qty(fnum(&w, "produced_qty")), 90.))
                                .child(cell(format!("{pct:.0}%"), 70.))
                                .child(cell(status_cn(&s(&w, "status")), 90.))
                                .child(self.bom_btn(format!("wo-open-{i}"),
                                    "详情/领料/完工".into(), 0xe8eef7, 0x17233a)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.open_wo_detail(&wid);
                                        window.focus(&this.focus, cx);
                                        cx.notify();
                                    })));
                        }
                        None => {
                            let has_bom = default_bom(&self.data.raw, &code).is_some();
                            let id_gen = id.clone();
                            row = row
                                .child(cell(if has_bom {
                                    "未生成工单".into()
                                } else {
                                    "未生成工单（未建 BOM，可不引用 BOM 生成）".into()
                                }, 430.))
                                .child(self.bom_btn(format!("wo-gen-{i}"),
                                    "生成工单".into(), 0x0f766e, 0xffffff)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.open_generate(&id_gen, Some(i));
                                        cx.notify();
                                    })));
                        }
                    }
                    exec = exec.child(row);
                }
                lower = lower.child(exec);
                // 全部工单在左侧「工单」独立入口（搜索不限量，含非通知单工单）
                let all_count = rows_of(&self.data.raw, "work_orders").len();
                lower = lower.child(div().rounded_lg().bg(rgb(0xffffff)).border_1()
                    .border_color(rgb(0xe2e8f2)).p_4().flex().items_center().gap_3()
                    .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(format!(
                        "全部工单共 {all_count} 张（含独立工单），在左侧「工单」入口搜索、看纸面、领料完工")))
                    .child(self.bom_btn("wo-goto".into(), "去工单入口".into(),
                        0xe8eef7, 0x17233a)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.nav = NAV_WO;
                            this.search.clear();
                            this.focus_field = Field::Search;
                            this.refilter();
                            window.focus(&this.focus, cx);
                            cx.notify();
                        }))));
                root = root.child(div().flex().flex_col().gap_2().flex_1()
                    .overflow_hidden().child(bar).child(lower));
            }
        }
        root.into_any_element()
    }
}

impl Erp {
    fn render_notice_form(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(form) = self.notice_form.clone() else { return div().into_any_element() };
        let customers: Vec<String> = rows_of(&self.data.raw, "customers").iter()
            .filter(|v| !fbool(v, "disabled")).map(|v| s(v, "name")).collect();
        let people = self.people_names();
        let cust_info = rows_of(&self.data.raw, "customers").iter()
            .find(|v| s(v, "name") == form.customer.trim()).cloned();
        let mut panel = div()
            .w_full().max_w(px(1140.)).mx_4().max_h(gpui::DefiniteLength::Fraction(0.96)).p_5().rounded_lg().bg(rgb(0xffffff)).shadow_lg()
            .flex().flex_col().gap_3().overflow_hidden()
            .child(div().text_lg().font_weight(gpui::FontWeight::BOLD).child(
                if form.edit_id.is_some() { "修改生产通知单" } else { "新建生产通知单" }))
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(
                "能选就不打字：客户/业务员/制表/审核输入片段点选或点 ▾ 下拉选择，选客户带出联系人/默认业务员/付款/发货/运费；产品编码/名称分两栏搜索；单号留空自动生成 QDW+日期+序号，订单号留空等于通知单号；已生成工单的行产品/数量锁定。"));
        // 表头两行
        let head_label = |t: &str| div().w(px(64.)).flex_none().text_sm()
            .text_color(rgb(0x5b6b7f)).child(t.to_string());
        let mut head1 = div().flex().gap_2().items_center()
            .child(head_label("单号"))
            .child(if form.edit_id.is_some() {
                div().w(px(190.)).flex_none().h(px(32.)).px_2().flex().items_center()
                    .rounded_md().bg(rgb(0xf1f5f9)).text_sm().child(form.id.clone())
                    .into_any_element()
            } else {
                self.se_input(Field::NoticeHead(0), &form.id, "留空自动生成", 190., cx)
            })
            .child(head_label("客户 *"))
            .child(self.se_input(Field::NoticeHead(1), &form.customer, "输入客户片段点选", 200., cx));
        let cust_opts = customers.clone();
        head1 = head1.child(self.cycle_btn("notice-customer-cycle".into(), "客户".into(), 76.)
            .on_click(cx.listener(move |this, _, _, cx| {
                let options = cust_opts.iter().map(|o| (o.clone(), o.clone())).collect();
                this.open_dropdown("选择客户", options, |this, v| {
                    if let Some(f) = &mut this.notice_form { f.customer = v.clone(); }
                    this.apply_customer_defaults(&v);
                });
                cx.notify();
            })));
        head1 = head1
            .child(head_label("订单号"))
            .child(self.se_input(Field::NoticeHead(2), &form.order_no, "留空=通知单号", 190., cx))
            .child(head_label("业务员"))
            .child(self.se_input(Field::NoticeHead(3), &form.salesman, "业务员", 110., cx));
        let people1 = people.clone();
        head1 = head1.child(self.cycle_btn("notice-salesman-cycle".into(), "选".into(), 52.)
            .on_click(cx.listener(move |this, _, _, cx| {
                let options = people1.iter().map(|o| (o.clone(), o.clone())).collect();
                this.open_dropdown("选择业务员", options, |this, v| {
                    if let Some(f) = &mut this.notice_form { f.salesman = v; }
                });
                cx.notify();
            })));
        panel = panel.child(head1);
        if let Some(c) = &cust_info {
            let info = [("联系人", s(c, "contact")), ("电话", s(c, "phone")),
                ("地址", s(c, "address"))]
                .iter().filter(|(_, v)| !v.is_empty())
                .map(|(k, v)| format!("{k}：{v}")).collect::<Vec<_>>().join(" · ");
            if !info.is_empty() {
                panel = panel.child(div().text_sm().text_color(rgb(0x5b6b7f))
                    .child(format!("客户带出：{info}")));
            }
        }
        // 客户/人员输入片段下拉
        let head_dropdown = |this: &Self, field: Field, value: &str,
                             options: &[String], id_prefix: &str,
                             cx: &mut Context<Self>,
                             on_pick: fn(&mut Self, String)| -> Option<gpui::AnyElement> {
            if this.focus_field != field || value.trim().is_empty()
                || options.iter().any(|o| o == value.trim()) {
                return None;
            }
            let q = value.trim().to_lowercase();
            let matches: Vec<String> = options.iter()
                .filter(|o| o.to_lowercase().contains(&q)).take(9).cloned().collect();
            if matches.is_empty() {
                return None;
            }
            let mut dd = div().ml(px(72.)).w(px(420.)).rounded_md().border_1()
                .border_color(rgb(0xd4dce6)).bg(rgb(0xffffff)).flex().flex_col().shadow_md();
            for (j, m) in matches.iter().take(8).enumerate() {
                let m2 = m.clone();
                dd = dd.child(div()
                    .id(SharedString::from(format!("{id_prefix}-{j}")))
                    .px_3().py_2().cursor_pointer().text_sm()
                    .hover(|d| d.bg(rgb(0xeef4ff))).child(m.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        on_pick(this, m2.clone());
                        cx.notify();
                    })));
            }
            if matches.len() > 8 {
                dd = dd.child(div().px_3().py_2().text_sm().text_color(rgb(0x92400e))
                    .child("还有更多匹配，请继续输入缩小范围"));
            }
            Some(dd.into_any_element())
        };
        if let Some(dd) = head_dropdown(self, Field::NoticeHead(1), &form.customer,
            &customers, "notice-customer-pick", cx, |this, name| {
                if let Some(f) = &mut this.notice_form {
                    f.customer = name.clone();
                }
                this.apply_customer_defaults(&name);
            }) {
            panel = panel.child(dd);
        }
        if let Some(dd) = head_dropdown(self, Field::NoticeHead(3), &form.salesman,
            &people, "notice-salesman-pick", cx, |this, name| {
                if let Some(f) = &mut this.notice_form { f.salesman = name; }
            }) {
            panel = panel.child(dd);
        }
        let mut head2 = div().flex().gap_2().items_center()
            .child(head_label("日期"))
            .child(self.se_input(Field::NoticeHead(4), &form.date, "YYYY-MM-DD", 130., cx))
            .child(head_label("制表"))
            .child(self.se_input(Field::NoticeHead(5), &form.maker, "制表人", 110., cx));
        let people2 = people.clone();
        head2 = head2.child(self.cycle_btn("notice-maker-cycle".into(), "选".into(), 52.)
            .on_click(cx.listener(move |this, _, _, cx| {
                let options = people2.iter().map(|o| (o.clone(), o.clone())).collect();
                this.open_dropdown("选择制表人", options, |this, v| {
                    if let Some(f) = &mut this.notice_form { f.maker = v; }
                });
                cx.notify();
            })));
        head2 = head2
            .child(head_label("审核"))
            .child(self.se_input(Field::NoticeHead(6), &form.auditor, "审核人", 110., cx));
        let people3 = people.clone();
        head2 = head2.child(self.cycle_btn("notice-auditor-cycle".into(), "选".into(), 52.)
            .on_click(cx.listener(move |this, _, _, cx| {
                let options = people3.iter().map(|o| (o.clone(), o.clone())).collect();
                this.open_dropdown("选择审核人", options, |this, v| {
                    if let Some(f) = &mut this.notice_form { f.auditor = v; }
                });
                cx.notify();
            })));
        head2 = head2
            .child(head_label("备品说明"))
            .child(self.se_input(Field::NoticeHead(7), &form.spare_note, "无则填 /", 180., cx));
        panel = panel.child(head2);
        if let Some(dd) = head_dropdown(self, Field::NoticeHead(5), &form.maker,
            &people, "notice-maker-pick", cx, |this, name| {
                if let Some(f) = &mut this.notice_form { f.maker = name; }
            }) {
            panel = panel.child(dd);
        }
        if let Some(dd) = head_dropdown(self, Field::NoticeHead(6), &form.auditor,
            &people, "notice-auditor-pick", cx, |this, name| {
                if let Some(f) = &mut this.notice_form { f.auditor = name; }
            }) {
            panel = panel.child(dd);
        }
        // 产品行表头
        panel = panel.child(div().flex().gap_2().text_sm()
            .font_weight(gpui::FontWeight::BOLD).text_color(rgb(0x5b6b7f))
            .child(div().w(px(150.)).flex_none().child("产品编码 *"))
            .child(div().w(px(150.)).flex_none().child("产品名称 *"))
            .child(div().w(px(130.)).flex_none().child("规格描述"))
            .child(div().w(px(92.)).flex_none().child("凝胶规格"))
            .child(div().w(px(92.)).flex_none().child("基材规格&颜色"))
            .child(div().w(px(70.)).flex_none().child("订单数量"))
            .child(div().w(px(58.)).flex_none().child("单位"))
            .child(div().w(px(108.)).flex_none().child("订单交期"))
            .child(div().w(px(110.)).flex_none().child("备注")));
        // 历史凝胶/基材（下拉选择）
        let mut gels = vec!["低电阻凝胶".to_string(), "导电凝胶".into(), "水凝胶".into()];
        let mut subs = vec!["白色泡棉".to_string(), "无纺布".into(), "PE膜".into(), "铝箔".into()];
        for n in rows_of(&self.data.raw, "notices") {
            for ln in notice_lines_of(n) {
                for (list, v) in [(&mut gels, s(&ln, "gel_spec")), (&mut subs, s(&ln, "substrate"))] {
                    if !v.is_empty() && !list.contains(&v) {
                        list.push(v);
                    }
                }
            }
        }
        let mut lines_div = div().id("notice-lines").flex().flex_col().gap_2().overflow_x_scroll()
            .flex_1().min_h(px(0.)).max_h(px(300.)).overflow_y_scroll();
        for (i, l) in form.lines.iter().enumerate() {
            let locked = !l.locked_wo.is_empty();
            let grey = |text: String, w: f32| div().w(px(w)).flex_none().h(px(32.))
                .px_2().flex().items_center().rounded_md().bg(rgb(0xf1f5f9)).text_sm()
                .child(div().whitespace_nowrap().overflow_hidden().text_ellipsis().child(text))
                .into_any_element();
            let mut row = div().flex().gap_2().items_center();
            if locked {
                row = row.child(grey(l.item_code.clone(), 150.))
                    .child(grey(l.item_name.clone(), 150.));
            } else {
                row = row
                    .child(self.se_input(Field::NoticeLine(i, 0), &l.code_q, "输入编码片段", 150., cx))
                    .child(self.se_input(Field::NoticeLine(i, 1), &l.name_q, "输入名称片段", 150., cx));
            }
            row = row.child(self.se_input(Field::NoticeLine(i, 2), &l.spec_desc, "规格描述", 130., cx))
                .child(self.se_input(Field::NoticeLine(i, 3), &l.gel_spec, "凝胶", 70., cx));
            let gels_i = gels.clone();
            row = row.child(self.cycle_btn(format!("notice-gel-{i}"), "▾".into(), 22.)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let options = gels_i.iter().map(|o| (o.clone(), o.clone())).collect();
                    this.open_dropdown("选择凝胶规格", options, move |this, v| {
                        if let Some(f) = &mut this.notice_form {
                            if let Some(line) = f.lines.get_mut(i) { line.gel_spec = v; }
                        }
                    });
                    cx.notify();
                })));
            row = row.child(self.se_input(Field::NoticeLine(i, 4), &l.substrate, "基材", 70., cx));
            let subs_i = subs.clone();
            row = row.child(self.cycle_btn(format!("notice-sub-{i}"), "▾".into(), 22.)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let options = subs_i.iter().map(|o| (o.clone(), o.clone())).collect();
                    this.open_dropdown("选择基材规格", options, move |this, v| {
                        if let Some(f) = &mut this.notice_form {
                            if let Some(line) = f.lines.get_mut(i) { line.substrate = v; }
                        }
                    });
                    cx.notify();
                })));
            if locked {
                row = row.child(grey(l.qty.clone(), 70.));
            } else {
                row = row.child(self.se_input(Field::NoticeLine(i, 5), &l.qty, "数量", 70., cx));
            }
            let uom_label = if l.uom.is_empty() { "单位".to_string() } else { l.uom.clone() };
            row = row.child(self.cycle_btn(format!("notice-uom-{i}"), uom_label, 58.)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let options = ["片", "PCS", "个", "盒", "箱", "套", "卷", "米", "kg"]
                        .iter().map(|o| (o.to_string(), o.to_string())).collect();
                    this.open_dropdown("选择单位", options, move |this, v| {
                        if let Some(f) = &mut this.notice_form {
                            if let Some(line) = f.lines.get_mut(i) { line.uom = v; }
                        }
                    });
                    cx.notify();
                })));
            row = row
                .child(self.se_input(Field::NoticeLine(i, 6), &l.due_date, "YYYY-MM-DD", 108., cx))
                .child(self.se_input(Field::NoticeLine(i, 7), &l.remark, "备注", 110., cx));
            if locked {
                row = row.child(div().px_2().py_1().rounded_md().bg(rgb(0xdbeafe))
                    .text_sm().flex_none().child(format!("已开工单 {}", l.locked_wo)));
            } else {
                row = row.child(div().id(SharedString::from(format!("notice-del-{i}")))
                    .px_2().py_1().rounded_md().bg(rgb(0xfee2e2))
                    .text_color(rgb(0xb91c1c)).cursor_pointer().flex_none().child("删行")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let remaining = match &mut this.notice_form {
                            Some(f) if f.lines.len() > 1 => {
                                f.lines.remove(i);
                                Some(f.lines.len())
                            }
                            _ => None,
                        };
                        if let Some(n) = remaining {
                            this.fix_focus_after_delete("notice", i, n);
                        }
                        cx.notify();
                    })));
            }
            lines_div = lines_div.child(row);
            if !locked {
                if let Some(matches) = self.picker_matches(
                    Field::NoticeLine(i, 0), Field::NoticeLine(i, 1),
                    &l.code_q, &l.name_q, &l.item_code, &l.item_name) {
                    lines_div = lines_div.child(self.picker_dropdown(
                        &format!("notice-pick-{i}"), &matches, cx,
                        move |this, code, name, uom, window, cx| {
                            let spec = this.item_of(&code)
                                .map(|v| s(&v, "spec")).unwrap_or_default();
                            // 凝胶/基材由产品带出：同客户+同产品最近通知单优先，其次同产品最近一张；带出后可改
                            let cust = this.notice_form.as_ref().map(|f| f.customer.clone()).unwrap_or_default();
                            let mut gel = String::new();
                            let mut sub = String::new();
                            for pass in 0..2 {
                                for n in rows_of(&this.data.raw, "notices").iter().rev() {
                                    if pass == 0 && s(n, "customer") != cust { continue; }
                                    for ln in notice_lines_of(n) {
                                        if s(&ln, "item_code") == code
                                            && (!s(&ln, "gel_spec").is_empty() || !s(&ln, "substrate").is_empty()) {
                                            gel = s(&ln, "gel_spec");
                                            sub = s(&ln, "substrate");
                                            break;
                                        }
                                    }
                                    if !gel.is_empty() || !sub.is_empty() { break; }
                                }
                                if !gel.is_empty() || !sub.is_empty() { break; }
                            }
                            if let Some(f) = &mut this.notice_form {
                                if let Some(line) = f.lines.get_mut(i) {
                                    line.item_code = code.clone();
                                    line.item_name = name.clone();
                                    line.code_q = code;
                                    line.name_q = name;
                                    if !uom.is_empty() {
                                        line.uom = uom;
                                    }
                                    if line.spec_desc.trim().is_empty() && !spec.is_empty() {
                                        line.spec_desc = spec;
                                    }
                                    if line.gel_spec.trim().is_empty() && !gel.is_empty() {
                                        line.gel_spec = gel;
                                    }
                                    if line.substrate.trim().is_empty() && !sub.is_empty() {
                                        line.substrate = sub;
                                    }
                                }
                            }
                            this.focus_field = Field::NoticeLine(i, 5);
                            window.focus(&this.focus, cx);
                        }));
                }
            }
        }
        panel = panel.child(lines_div);
        panel = panel.child(div().id("notice-add-line").px_4().py_2().rounded_md()
            .bg(rgb(0xe8eef7)).cursor_pointer().child("＋ 添加产品行")
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(f) = &mut this.notice_form {
                    f.lines.push(NoticeLineUi { due_date: today_str(),
                        ..Default::default() });
                }
                cx.notify();
            })));
        // 付款多选 / 发货 / 运费单选勾选
        let mut pay_row = div().flex().gap_2().items_center().flex_wrap()
            .child(head_label("付款方式"));
        for (j, opt) in PAY_OPTS.iter().enumerate() {
            let on = form.payment.iter().any(|p| p == opt);
            let opt_s = opt.to_string();
            pay_row = pay_row.child(div()
                .id(SharedString::from(format!("notice-pay-{j}")))
                .px_2().py_1().rounded_md().text_sm().cursor_pointer()
                .bg(if on { rgb(0xdbeafe) } else { rgb(0xf1f5f9) })
                .child(format!("{} {opt}", if on { "☑" } else { "□" }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(f) = &mut this.notice_form {
                        if let Some(pos) = f.payment.iter().position(|p| p == &opt_s) {
                            f.payment.remove(pos);
                        } else {
                            f.payment.push(opt_s.clone());
                        }
                    }
                    cx.notify();
                })));
        }
        panel = panel.child(pay_row);
        let mut ship_row = div().flex().gap_2().items_center().flex_wrap()
            .child(head_label("发货方式"));
        for (j, opt) in SHIP_OPTS.iter().enumerate() {
            let on = form.shipping == *opt;
            let opt_s = opt.to_string();
            ship_row = ship_row.child(div()
                .id(SharedString::from(format!("notice-ship-{j}")))
                .px_2().py_1().rounded_md().text_sm().cursor_pointer()
                .bg(if on { rgb(0xdbeafe) } else { rgb(0xf1f5f9) })
                .child(format!("{} {opt}", if on { "☑" } else { "□" }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(f) = &mut this.notice_form {
                        f.shipping = opt_s.clone();
                    }
                    cx.notify();
                })));
        }
        ship_row = ship_row.child(head_label("运费支付"));
        for (j, opt) in FREIGHT_OPTS.iter().enumerate() {
            let on = form.freight == *opt;
            let opt_s = opt.to_string();
            ship_row = ship_row.child(div()
                .id(SharedString::from(format!("notice-freight-{j}")))
                .px_2().py_1().rounded_md().text_sm().cursor_pointer()
                .bg(if on { rgb(0xdbeafe) } else { rgb(0xf1f5f9) })
                .child(format!("{} {opt}", if on { "☑" } else { "□" }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(f) = &mut this.notice_form {
                        f.freight = opt_s.clone();
                    }
                    cx.notify();
                })));
        }
        panel = panel.child(ship_row);
        if !form.error.is_empty() {
            panel = panel.child(div().text_sm().text_color(rgb(0xdc2626))
                .child(form.error.clone()));
        }
        panel = panel.child(div().flex_none().flex().gap_2().justify_end()
            .child(div().id("notice-form-cancel").px_4().py_2().rounded_md()
                .bg(rgb(0xe8eef7)).cursor_pointer().child("取消")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.notice_form = None;
                    this.focus_field = Field::Search;
                    cx.notify();
                })))
            .child(div().id("notice-form-save").px_5().py_2().rounded_md()
                .bg(rgb(0x2563eb)).text_color(rgb(0xffffff)).cursor_pointer()
                .child("保存生产通知单")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.submit_notice_form();
                    cx.notify();
                }))));
        div().absolute().inset_0().bg(gpui::rgba(0x0f1c2e88))
            .flex().items_center().justify_center().child(panel).into_any_element()
    }

    /// 独立新建工单表单（不经生产通知单）：产品双栏搜索/数量/三仓库/BOM 选择
    /// （默认/指定版本/不引用）/展开与领料方式/手工需求行/直接完工。
    fn render_wo_new_form(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(form) = self.wo_new_form.clone() else { return div().into_any_element() };
        let whs = self.usable_warehouses();
        let default_bom_id = if form.item_code.is_empty() {
            String::new()
        } else {
            default_bom(&self.data.raw, &form.item_code)
                .map(|b| s(&b, "id")).unwrap_or_default()
        };
        let mut bom_opts = vec![String::new(), "NONE".to_string()];
        for b in rows_of(&self.data.raw, "boms") {
            if s(b, "item_code") == form.item_code && fbool(b, "is_active") {
                bom_opts.push(s(b, "id"));
            }
        }
        let bom_label = if form.bom_choice == "NONE" {
            "不引用 BOM（需求手工添加，可直接完工）".to_string()
        } else if form.bom_choice.is_empty() {
            if form.item_code.is_empty() {
                "默认 BOM（先选产品）".to_string()
            } else if default_bom_id.is_empty() {
                "默认（该产品无可用 BOM，请选不引用）".to_string()
            } else {
                format!("默认 BOM {default_bom_id}")
            }
        } else {
            format!("BOM {}", form.bom_choice)
        };
        let mut panel = div()
            .w_full().max_w(px(1040.)).mx_4().max_h(gpui::DefiniteLength::Fraction(0.96)).p_5().rounded_lg().bg(rgb(0xffffff)).shadow_lg()
            .flex().flex_col().gap_3().overflow_hidden()
            .child(div().text_lg().font_weight(gpui::FontWeight::BOLD)
                .child("独立新建工单（不经生产通知单）"))
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(
                "产品编码/名称双栏搜索点选；有 BOM 按所选/默认版本带需求（含损耗），无 BOM 选「不引用」后需求手工添加，也可不加物料直接完工。创建后在工单详情领料/完工，超领/超额完工/未领足完工都会拦截。"));
        // 产品 + 数量 + BOM
        panel = panel.child(div().flex().gap_2().items_center().flex_wrap()
            .child(div().w(px(70.)).flex_none().text_sm().text_color(rgb(0x5b6b7f))
                .child("生产产品 *"))
            .child(self.se_input(Field::WoNewHead(0), &form.code_q, "输入编码片段", 180., cx))
            .child(self.se_input(Field::WoNewHead(1), &form.name_q, "输入名称片段", 240., cx))
            .child(div().w(px(56.)).flex_none().text_sm()
                .child(if form.uom.is_empty() { "—".into() } else { form.uom.clone() }))
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child("数量 *"))
            .child(self.se_input(Field::WoNewHead(2), &form.qty, "1000", 100., cx))
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child("BOM"))
            .child(self.cycle_btn("wo-new-bom".into(), bom_label, 300.)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let options = bom_opts.iter().map(|o| (o.clone(), match o.as_str() {
                        "" => "默认 BOM".into(),
                        "NONE" => "不引用 BOM（需求手工添加）".into(),
                        _ => format!("BOM {o}"),
                    })).collect();
                    this.open_dropdown("选择 BOM", options, |this, v| {
                        if let Some(f) = &mut this.wo_new_form { f.bom_choice = v; }
                    });
                    cx.notify();
                }))));
        if let Some(matches) = self.picker_matches(Field::WoNewHead(0),
            Field::WoNewHead(1), &form.code_q, &form.name_q,
            &form.item_code, &form.item_name) {
            panel = panel.child(self.picker_dropdown("wo-new-prod-pick", &matches, cx,
                |this, code, name, uom, window, cx| {
                    let has_bom = default_bom(&this.data.raw, &code).is_some();
                    if let Some(f) = &mut this.wo_new_form {
                        f.item_code = code.clone();
                        f.item_name = name.clone();
                        f.code_q = code;
                        f.name_q = name;
                        f.uom = uom;
                        // 无可用 BOM 自动切不引用（界面明示，可再点 BOM 切换）
                        f.bom_choice = if has_bom {
                            String::new()
                        } else {
                            "NONE".into()
                        };
                    }
                    this.focus_field = Field::WoNewHead(2);
                    window.focus(&this.focus, cx);
                }));
        }
        // 三仓库
        let wh_row = |this: &Self, label: &str, value: &str, which: usize,
                      cx: &mut Context<Self>| {
            let whs = whs.clone();
            div().flex().items_center().gap_2()
                .child(div().w(px(110.)).flex_none().text_sm()
                    .text_color(rgb(0x5b6b7f)).child(label.to_string()))
                .child(this.cycle_btn(format!("wo-new-wh-{which}"),
                    value.to_string(), 150.)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let options = whs.iter().map(|w| (w.clone(), w.clone())).collect();
                        this.open_dropdown("选择仓库", options, move |this, v| {
                            if let Some(f) = &mut this.wo_new_form {
                                match which {
                                    0 => f.source_warehouse = v,
                                    1 => f.wip_warehouse = v,
                                    _ => f.fg_warehouse = v,
                                }
                            }
                        });
                        cx.notify();
                    })))
        };
        panel = panel.child(div().flex().gap_4().flex_wrap()
            .child(wh_row(self, "源仓库（领料）", &form.source_warehouse, 0, cx))
            .child(wh_row(self, "在制仓", &form.wip_warehouse, 1, cx))
            .child(wh_row(self, "成品仓", &form.fg_warehouse, 2, cx)));
        // 展开 / 领料方式 / 计划日期 / 备注
        panel = panel.child(div().flex().gap_2().items_center().flex_wrap()
            .child(div().id("wo-new-explode").px_3().py_1().rounded_md().text_sm()
                .cursor_pointer()
                .bg(if form.explode { rgb(0xdbeafe) } else { rgb(0xf1f5f9) })
                .child(if form.explode {
                    "☑ 多级展开到原材料"
                } else {
                    "□ 直接子件（半成品单独开工单）"
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(f) = &mut this.wo_new_form { f.explode = !f.explode; }
                    cx.notify();
                })))
            .child(div().id("wo-new-skip").px_3().py_1().rounded_md().text_sm()
                .cursor_pointer()
                .bg(if form.skip_transfer { rgb(0xdbeafe) } else { rgb(0xf1f5f9) })
                .child(if form.skip_transfer {
                    "☑ 直接消耗源仓库（跳过领料）"
                } else {
                    "□ 先领料到在制仓（标准）"
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(f) = &mut this.wo_new_form {
                        f.skip_transfer = !f.skip_transfer;
                    }
                    cx.notify();
                })))
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child("计划开始"))
            .child(self.se_input(Field::WoNewHead(3), &form.planned_start,
                "YYYY-MM-DD", 120., cx))
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child("计划结束"))
            .child(self.se_input(Field::WoNewHead(4), &form.planned_end,
                "YYYY-MM-DD", 120., cx))
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child("备注"))
            .child(self.se_input(Field::WoNewHead(5), &form.description,
                "备注（可选）", 180., cx)));
        // 手工需求行
        panel = panel.child(div().flex().gap_2().items_center()
            .child(div().font_weight(gpui::FontWeight::BOLD)
                .child("手工需求物料（可选）"))
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(
                "无 BOM 时在此添加；有 BOM 时为追加需求。空行跳过，不加物料可直接完工。")));
        let mut lines_div = div().id("wo-new-lines").flex().flex_col().gap_2().overflow_x_scroll()
            .flex_1().min_h(px(0.)).max_h(px(240.)).overflow_y_scroll();
        for (i, l) in form.lines.iter().enumerate() {
            let whs2 = whs.clone();
            let row = div().flex().gap_2().items_center().text_sm()
                .child(self.se_input(Field::WoNewLine(i, 0), &l.code_q,
                    "物料编码片段", 180., cx))
                .child(self.se_input(Field::WoNewLine(i, 1), &l.name_q,
                    "物料名称片段", 240., cx))
                .child(div().w(px(56.)).flex_none()
                    .child(if l.uom.is_empty() { "—".into() } else { l.uom.clone() }))
                .child(self.se_input(Field::WoNewLine(i, 2), &l.qty, "需求数量", 110., cx))
                .child(self.cycle_btn(format!("wo-new-line-wh-{i}"),
                    l.source_warehouse.clone(), 140.)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let options = whs2.iter().map(|w| (w.clone(), w.clone())).collect();
                        this.open_dropdown("选择源仓库", options, move |this, v| {
                            if let Some(f) = &mut this.wo_new_form {
                                if let Some(line) = f.lines.get_mut(i) { line.source_warehouse = v; }
                            }
                        });
                        cx.notify();
                    })))
                .child(self.bom_btn(format!("wo-new-line-del-{i}"), "删行".into(),
                    0xfee2e2, 0xb91c1c)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let remaining = match &mut this.wo_new_form {
                            Some(f) if f.lines.len() > 1 => {
                                f.lines.remove(i);
                                Some(f.lines.len())
                            }
                            _ => None,
                        };
                        if let Some(n) = remaining {
                            this.fix_focus_after_delete("wo_new", i, n);
                        }
                        cx.notify();
                    })));
            lines_div = lines_div.child(row);
            if let Some(matches) = self.picker_matches(Field::WoNewLine(i, 0),
                Field::WoNewLine(i, 1), &l.code_q, &l.name_q,
                &l.item_code, &l.item_name) {
                lines_div = lines_div.child(self.picker_dropdown(
                    &format!("wo-new-pick-{i}"), &matches, cx,
                    move |this, code, name, uom, window, cx| {
                        if let Some(f) = &mut this.wo_new_form {
                            if let Some(line) = f.lines.get_mut(i) {
                                line.item_code = code.clone();
                                line.item_name = name.clone();
                                line.code_q = code;
                                line.name_q = name;
                                line.uom = uom;
                            }
                        }
                        this.focus_field = Field::WoNewLine(i, 2);
                        window.focus(&this.focus, cx);
                    }));
            }
        }
        panel = panel.child(lines_div);
        panel = panel.child(div().flex().gap_3().items_center()
            .child(self.bom_btn("wo-new-add-line".into(), "＋ 添加需求行".into(),
                0xe8eef7, 0x17233a)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(f) = &mut this.wo_new_form {
                        let src = f.source_warehouse.clone();
                        f.lines.push(WoNewLineUi { qty: "1".into(),
                            source_warehouse: src, ..Default::default() });
                    }
                    cx.notify();
                }))));
        if !form.error.is_empty() {
            panel = panel.child(div().text_sm().text_color(rgb(0xdc2626))
                .child(form.error.clone()));
        }
        panel = panel.child(div().flex_none().flex().gap_2().justify_end().flex_wrap()
            .child(div().id("wo-new-cancel").px_4().py_2().rounded_md()
                .bg(rgb(0xe8eef7)).cursor_pointer().child("取消")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.wo_new_form = None;
                    this.focus_field = Field::Search;
                    cx.notify();
                })))
            .child(div().id("wo-new-finish").px_4().py_2().rounded_md()
                .bg(rgb(0xe8eef7)).cursor_pointer()
                .child("创建并直接完工（无需求/直接消耗）")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.submit_wo_new(true);
                    cx.notify();
                })))
            .child(div().id("wo-new-submit").px_5().py_2().rounded_md()
                .bg(rgb(0x0f766e)).text_color(rgb(0xffffff)).cursor_pointer()
                .child("创建工单")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.submit_wo_new(false);
                    cx.notify();
                }))));
        div().absolute().inset_0().bg(gpui::rgba(0x0f1c2e88))
            .flex().items_center().justify_center().child(panel).into_any_element()
    }
    fn render_generate_form(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(form) = self.gen_form.clone() else { return div().into_any_element() };
        let whs = self.usable_warehouses();
        let mut panel = div()
            .w_full().max_w(px(940.)).mx_4().max_h(gpui::DefiniteLength::Fraction(0.96)).p_5().rounded_lg().bg(rgb(0xffffff)).shadow_lg()
            .flex().flex_col().gap_3().overflow_hidden()
            .child(div().text_lg().font_weight(gpui::FontWeight::BOLD)
                .child(format!("生成工单 · {}", form.notice_id)))
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(
                "每行产品生成一张工单：有 BOM 按所选/默认 BOM 带需求（直接子件或多级展开到原材料），没 BOM 可不引用 BOM、需求在工单里手工添加，也可不加物料直接完工。"));
        let wh_row = |this: &Self, label: &str, value: &str, which: usize,
                      cx: &mut Context<Self>| {
            let whs = whs.clone();
            div().flex().items_center().gap_2()
                .child(div().w(px(110.)).flex_none().text_sm()
                    .text_color(rgb(0x5b6b7f)).child(label.to_string()))
                .child(this.cycle_btn(format!("gen-wh-{which}"), value.to_string(), 150.)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let options = whs.iter().map(|w| (w.clone(), w.clone())).collect();
                        this.open_dropdown("选择仓库", options, move |this, v| {
                            if let Some(f) = &mut this.gen_form {
                                match which {
                                    0 => f.source_warehouse = v,
                                    1 => f.wip_warehouse = v,
                                    _ => f.fg_warehouse = v,
                                }
                            }
                        });
                        cx.notify();
                    })))
        };
        panel = panel.child(div().flex().gap_4().flex_wrap()
            .child(wh_row(self, "源仓库（领料）", &form.source_warehouse, 0, cx))
            .child(wh_row(self, "在制仓", &form.wip_warehouse, 1, cx))
            .child(wh_row(self, "成品仓", &form.fg_warehouse, 2, cx)));
        panel = panel.child(div().flex().gap_2().items_center().flex_wrap()
            .child(div().w(px(110.)).flex_none().text_sm().text_color(rgb(0x5b6b7f))
                .child("需求展开"))
            .child(div().id("gen-explode").px_3().py_1().rounded_md().text_sm()
                .cursor_pointer()
                .bg(if form.explode { rgb(0xdbeafe) } else { rgb(0xf1f5f9) })
                .child(if form.explode {
                    "☑ 多级展开到原材料"
                } else {
                    "□ 直接子件（半成品单独开工单）"
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(f) = &mut this.gen_form { f.explode = !f.explode; }
                    cx.notify();
                })))
            .child(div().w(px(90.)).flex_none().text_sm().text_color(rgb(0x5b6b7f))
                .child("领料方式"))
            .child(div().id("gen-skip").px_3().py_1().rounded_md().text_sm()
                .cursor_pointer()
                .bg(if form.skip_transfer { rgb(0xdbeafe) } else { rgb(0xf1f5f9) })
                .child(if form.skip_transfer {
                    "☑ 直接消耗源仓库（跳过领料）"
                } else {
                    "□ 先领料到在制仓（标准）"
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(f) = &mut this.gen_form {
                        f.skip_transfer = !f.skip_transfer;
                    }
                    cx.notify();
                }))));
        let mut lines_div = div().id("gen-lines").flex().flex_col().gap_2().overflow_x_scroll()
            .flex_1().min_h(px(0.)).max_h(px(360.)).overflow_y_scroll();
        for (i, l) in form.lines.iter().enumerate() {
            let default_bom_id = default_bom(&self.data.raw, &l.item_code)
                .map(|b| s(&b, "id")).unwrap_or_default();
            let choice_label = if l.bom_choice == "NONE" {
                "不引用 BOM（需求手工添加）".to_string()
            } else if l.bom_choice.is_empty() {
                if default_bom_id.is_empty() {
                    "默认（无 BOM，不引用）".to_string()
                } else {
                    format!("默认 BOM {default_bom_id}")
                }
            } else {
                format!("BOM {}", l.bom_choice)
            };
            let opts = l.bom_options.clone();
            lines_div = lines_div.child(div().flex().gap_2().items_center().text_sm()
                .child(div().w(px(44.)).flex_none().child(format!("第{}行", l.idx + 1)))
                .child(div().w(px(180.)).flex_none().whitespace_nowrap()
                    .overflow_hidden().text_ellipsis().child(l.item_code.clone()))
                .child(div().w(px(240.)).flex_none().whitespace_nowrap()
                    .overflow_hidden().text_ellipsis().child(l.item_name.clone()))
                .child(div().w(px(110.)).flex_none()
                    .child(format!("{} {}", fmt_qty(l.qty), l.uom)))
                .child(self.cycle_btn(format!("gen-bom-{i}"), choice_label, 260.)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let options = opts.iter().map(|o| (o.clone(), match o.as_str() {
                            "" => "默认 BOM".into(),
                            "NONE" => "不引用 BOM（需求手工添加）".into(),
                            _ => format!("BOM {o}"),
                        })).collect();
                        this.open_dropdown("选择 BOM", options, move |this, v| {
                            if let Some(f) = &mut this.gen_form {
                                if let Some(line) = f.lines.get_mut(i) { line.bom_choice = v; }
                            }
                        });
                        cx.notify();
                    }))));
        }
        panel = panel.child(lines_div);
        if !form.error.is_empty() {
            panel = panel.child(div().text_sm().text_color(rgb(0xdc2626))
                .child(form.error.clone()));
        }
        panel = panel.child(div().flex_none().flex().gap_2().justify_end()
            .child(div().id("gen-cancel").px_4().py_2().rounded_md().bg(rgb(0xe8eef7))
                .cursor_pointer().child("取消")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.gen_form = None;
                    cx.notify();
                })))
            .child(div().id("gen-submit").px_5().py_2().rounded_md().bg(rgb(0x0f766e))
                .text_color(rgb(0xffffff)).cursor_pointer().child("生成工单")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.submit_generate();
                    cx.notify();
                }))));
        div().absolute().inset_0().bg(gpui::rgba(0x0f1c2e88))
            .flex().items_center().justify_center().child(panel).into_any_element()
    }
}

impl Erp {
    fn render_wo_detail(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(wo_id) = self.wo_detail.clone() else { return div().into_any_element() };
        let Some(w) = find_in(&self.data.raw, "work_orders", "id", &wo_id).cloned()
        else { return div().into_any_element() };
        let prod = self.item_of(&s(&w, "production_item"));
        let prod_name = prod.as_ref().map(|v| s(v, "name")).unwrap_or_default();
        let prod_uom = prod.as_ref().map(|v| s(v, "uom")).unwrap_or_default();
        let open = ["Not Started", "In Process"].contains(&s(&w, "status").as_str());
        let allowed = self.has_perm("workorders");
        let mut panel = div()
            .w_full().max_w(px(1020.)).mx_4().max_h(gpui::DefiniteLength::Fraction(0.96)).p_5().rounded_lg().bg(rgb(0xffffff)).shadow_lg()
            .flex().flex_col().gap_3().overflow_hidden()
            .child(div().text_lg().font_weight(gpui::FontWeight::BOLD).child(format!(
                "{} · {} · {}", wo_id, prod_name, status_cn(&s(&w, "status")))))
            .child(div().text_sm().text_color(rgb(0x5b6b7f)).child(format!(
                "{} · {} · {}{} · 计划/已完工 {} / {} {} · {} → {} → {} · 计划 {} ~ {} · 实际 {} / {}",
                s(&w, "production_item"),
                if s(&w, "bom_id").is_empty() {
                    "不引用 BOM（需求手工添加）".to_string()
                } else {
                    format!("BOM {}", s(&w, "bom_id"))
                },
                if fbool(&w, "explode") { "多级展开 · " } else { "" },
                if fbool(&w, "skip_transfer") { "直接消耗源仓" } else { "先领料到在制仓" },
                fmt_qty(fnum(&w, "qty")), fmt_qty(fnum(&w, "produced_qty")), prod_uom,
                s(&w, "source_warehouse"), s(&w, "wip_warehouse"), s(&w, "fg_warehouse"),
                if s(&w, "planned_start").is_empty() { "—".into() } else { s(&w, "planned_start") },
                if s(&w, "planned_end").is_empty() { "—".into() } else { s(&w, "planned_end") },
                if s(&w, "actual_start").is_empty() { "—".into() } else { s(&w, "actual_start") },
                if s(&w, "actual_end").is_empty() { "—".into() } else { s(&w, "actual_end") },
            )));
        if !self.wo_error.is_empty() {
            panel = panel.child(div().text_sm().text_color(rgb(0xdc2626))
                .child(self.wo_error.clone()));
        }
        // 领料模式
        if let Some(qtys) = self.wo_transfer.clone() {
            panel = panel.child(div().font_weight(gpui::FontWeight::BOLD).child(format!(
                "工单领料 · 源仓库 → {}，批次 FEFO 先到期先出、过期拦截，生成库存单据与台账",
                s(&w, "wip_warehouse"))));
            let mut body = div().id("wo-transfer-body").flex().flex_col().gap_2()
                .flex_1().min_h(px(0.)).max_h(px(420.)).overflow_y_scroll().text_sm();
            body = body.child(div().flex().gap_2().font_weight(gpui::FontWeight::BOLD)
                .text_color(rgb(0x5b6b7f))
                .child(div().w(px(180.)).flex_none().child("物料编码"))
                .child(div().w(px(280.)).flex_none().child("物料名称"))
                .child(div().w(px(110.)).flex_none().child("源仓库"))
                .child(div().w(px(100.)).flex_none().child("未领需求"))
                .child(div().w(px(100.)).flex_none().child("源仓库存"))
                .child(div().w(px(130.)).flex_none().child("本次领料")));
            for (i, it) in wo_items_of(&w).iter().enumerate() {
                let remain = (fnum(it, "required_qty") - fnum(it, "transferred_qty")).max(0.0);
                let have = self.bin_qty_wh(&s(it, "item_code"), &s(it, "source_warehouse"));
                body = body.child(div().flex().gap_2().items_center()
                    .child(div().w(px(180.)).flex_none().whitespace_nowrap()
                        .overflow_hidden().text_ellipsis().child(s(it, "item_code")))
                    .child(div().w(px(280.)).flex_none().whitespace_nowrap()
                        .overflow_hidden().text_ellipsis()
                        .child(self.item_of(&s(it, "item_code"))
                            .map(|v| s(&v, "name")).unwrap_or_default()))
                    .child(div().w(px(110.)).flex_none().child(s(it, "source_warehouse")))
                    .child(div().w(px(100.)).flex_none()
                        .child(format!("{} {}", fmt_qty(remain), s(it, "uom"))))
                    .child(div().w(px(100.)).flex_none().child(fmt_qty(have)))
                    .child(self.se_input(Field::WoTransfer(i),
                        qtys.get(i).map(|x| x.as_str()).unwrap_or(""), "数量", 130., cx)));
            }
            panel = panel.child(body);
            panel = panel.child(div().flex_none().flex().gap_2().justify_end()
                .child(div().id("wo-transfer-back").px_4().py_2().rounded_md()
                    .bg(rgb(0xe8eef7)).cursor_pointer().child("返回")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.wo_transfer = None;
                        this.wo_error.clear();
                        cx.notify();
                    })))
                .child(div().id("wo-transfer-submit").px_5().py_2().rounded_md()
                    .bg(rgb(0x0f766e)).text_color(rgb(0xffffff)).cursor_pointer()
                    .child("确认领料")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.submit_wo_transfer();
                        cx.notify();
                    }))));
            return div().absolute().inset_0().bg(gpui::rgba(0x0f1c2e88))
                .flex().items_center().justify_center().child(panel).into_any_element();
        }
        // 完工模式
        if let Some((qty_s, batch, expiry)) = self.wo_finish.clone() {
            let remain = fnum(&w, "qty") - fnum(&w, "produced_qty");
            let has_batch = prod.as_ref().map(|v| fbool(v, "has_batch")).unwrap_or(false);
            panel = panel.child(div().font_weight(gpui::FontWeight::BOLD).child(format!(
                "完工入库 · 按完工比例消耗{}物料，成品入「{}」；未领足不能超额完工",
                if fbool(&w, "skip_transfer") { "源仓库" } else { "在制仓" },
                s(&w, "fg_warehouse"))));
            panel = panel.child(div().flex().gap_3().items_center().text_sm()
                .child(div().w(px(150.)).flex_none().child(format!(
                    "本次完工数量 *（剩余 {}）", fmt_qty(remain))))
                .child(self.se_input(Field::WoFinish(0), &qty_s, "数量", 130., cx))
                .child(div().w(px(170.)).flex_none().child(if has_batch {
                    "成品批号（留空自动生成）"
                } else {
                    "成品批号（不启用批次）"
                }))
                .child(self.se_input(Field::WoFinish(1), &batch, "批号", 170., cx))
                .child(div().w(px(90.)).flex_none().child("到期日"))
                .child(self.se_input(Field::WoFinish(2), &expiry, "留空按保质期", 150., cx)));
            panel = panel.child(div().flex_none().flex().gap_2().justify_end()
                .child(div().id("wo-finish-back").px_4().py_2().rounded_md()
                    .bg(rgb(0xe8eef7)).cursor_pointer().child("返回")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.wo_finish = None;
                        this.wo_error.clear();
                        cx.notify();
                    })))
                .child(div().id("wo-finish-submit").px_5().py_2().rounded_md()
                    .bg(rgb(0x2563eb)).text_color(rgb(0xffffff)).cursor_pointer()
                    .child("确认完工")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.submit_wo_finish();
                        cx.notify();
                    }))));
            return div().absolute().inset_0().bg(gpui::rgba(0x0f1c2e88))
                .flex().items_center().justify_center().child(panel).into_any_element();
        }
        // 详情：需求表
        let mut body = div().id("wo-items-body").flex().flex_col().gap_1()
            .flex_1().min_h(px(0.)).max_h(px(380.)).overflow_y_scroll().text_sm();
        body = body.child(div().flex().gap_2().font_weight(gpui::FontWeight::BOLD)
            .text_color(rgb(0x5b6b7f))
            .child(div().w(px(180.)).flex_none().child("物料编码"))
            .child(div().w(px(280.)).flex_none().child("物料名称"))
            .child(div().w(px(110.)).flex_none().child("源仓库"))
            .child(div().w(px(90.)).flex_none().child("需求"))
            .child(div().w(px(90.)).flex_none().child("已领"))
            .child(div().w(px(90.)).flex_none().child("已耗"))
            .child(div().w(px(100.)).flex_none().child("源仓库存"))
            .child(div().flex_1().child("状态")));
        let items = wo_items_of(&w);
        if items.is_empty() {
            body = body.child(div().text_color(rgb(0x5b6b7f)).child(
                "无需求物料：可手工添加，或不加物料直接完工。"));
        }
        for it in &items {
            let have = self.bin_qty_wh(&s(it, "item_code"), &s(it, "source_warehouse"));
            let remain = fnum(it, "required_qty") - fnum(it, "transferred_qty");
            let state = if fbool(&w, "skip_transfer") {
                if fnum(it, "consumed_qty") >= fnum(it, "required_qty") - EPS {
                    "已耗完".to_string()
                } else {
                    "待消耗".into()
                }
            } else if remain <= EPS {
                "已领齐".into()
            } else if have >= remain {
                format!("待领 {}", fmt_qty(remain))
            } else {
                format!("缺料 {}", fmt_qty(remain - have))
            };
            body = body.child(div().flex().gap_2().items_center()
                .child(div().w(px(180.)).flex_none().whitespace_nowrap()
                    .overflow_hidden().text_ellipsis().child(s(it, "item_code")))
                .child(div().w(px(280.)).flex_none().whitespace_nowrap()
                    .overflow_hidden().text_ellipsis()
                    .child(self.item_of(&s(it, "item_code"))
                        .map(|v| s(&v, "name")).unwrap_or_default()))
                .child(div().w(px(110.)).flex_none().child(s(it, "source_warehouse")))
                .child(div().w(px(90.)).flex_none()
                    .child(format!("{} {}", fmt_qty(fnum(it, "required_qty")), s(it, "uom"))))
                .child(div().w(px(90.)).flex_none()
                    .child(fmt_qty(fnum(it, "transferred_qty"))))
                .child(div().w(px(90.)).flex_none()
                    .child(fmt_qty(fnum(it, "consumed_qty"))))
                .child(div().w(px(100.)).flex_none().child(fmt_qty(have)))
                .child(div().flex_1().child(state)));
        }
        panel = panel.child(body);
        // 手工添加需求
        if open && allowed {
            if let Some(add) = self.wo_add.clone() {
                let whs = self.usable_warehouses();
                let mut add_row = div().flex().gap_2().items_center().text_sm()
                    .child(div().w(px(150.)).flex_none().text_color(rgb(0x5b6b7f))
                        .child("手工添加需求物料"))
                    .child(self.se_input(Field::WoAdd(0), &add.code_q, "编码片段", 170., cx))
                    .child(self.se_input(Field::WoAdd(1), &add.name_q, "名称片段", 220., cx))
                    .child(div().w(px(56.)).flex_none()
                        .child(if add.uom.is_empty() { "—".into() } else { add.uom.clone() }))
                    .child(self.se_input(Field::WoAdd(2), &add.qty, "需求数量", 100., cx));
                let whs2 = whs.clone();
                add_row = add_row.child(self.cycle_btn("wo-add-wh".into(),
                    add.source_warehouse.clone(), 130.)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let options = whs2.iter().map(|w| (w.clone(), w.clone())).collect();
                        this.open_dropdown("选择源仓库", options, |this, v| {
                            if let Some(a) = &mut this.wo_add { a.source_warehouse = v; }
                        });
                        cx.notify();
                    })));
                add_row = add_row.child(div().id("wo-add-submit").px_4().py_2()
                    .rounded_md().bg(rgb(0xe8eef7)).cursor_pointer().child("＋ 添加")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.submit_wo_add();
                        cx.notify();
                    })));
                panel = panel.child(add_row);
                if let Some(matches) = self.picker_matches(
                    Field::WoAdd(0), Field::WoAdd(1),
                    &add.code_q, &add.name_q, &add.item_code, &add.item_name) {
                    panel = panel.child(self.picker_dropdown("wo-add-pick", &matches, cx,
                        |this, code, name, uom, window, cx| {
                            if let Some(a) = &mut this.wo_add {
                                a.item_code = code.clone();
                                a.item_name = name.clone();
                                a.code_q = code;
                                a.name_q = name;
                                a.uom = uom;
                            }
                            this.focus_field = Field::WoAdd(2);
                            window.focus(&this.focus, cx);
                        }));
                }
            }
        }
        // 操作按钮 + 确认
        let mut foot = div().flex_none().flex().gap_2().justify_end().items_center().flex_wrap();
        if !allowed {
            foot = foot.child(div().text_sm().text_color(rgb(0x9aa8ba))
                .child("无生产通知单/工单权限，只能查看"));
        }
        if open && allowed && !self.wo_confirm.is_empty() {
            let (msg, action) = match self.wo_confirm.as_str() {
                "cancel" => (format!("取消工单 {wo_id}？已领未耗物料将自动退回源仓库。"),
                    "cancel"),
                "close" => (format!("关闭工单 {wo_id}？剩余不再生产，在制仓余料退回源仓库。"),
                    "close"),
                _ => (format!("删除工单 {wo_id}？只有未开工可删。"), "delete"),
            };
            foot = foot.child(div().text_sm().text_color(rgb(0xb91c1c)).child(msg))
                .child(div().id("wo-confirm-yes").px_4().py_2().rounded_md()
                    .bg(rgb(0xdc2626)).text_color(rgb(0xffffff)).cursor_pointer()
                    .child("确认")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.wo_cancel_close_delete(action);
                        cx.notify();
                    })))
                .child(div().id("wo-confirm-no").px_4().py_2().rounded_md()
                    .bg(rgb(0xe8eef7)).cursor_pointer().child("返回")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.wo_confirm.clear();
                        cx.notify();
                    })));
        } else if open && allowed {
            if !fbool(&w, "skip_transfer") {
                let items2 = items.clone();
                let w2 = w.clone();
                foot = foot.child(div().id("wo-transfer-open").px_4().py_2()
                    .rounded_md().bg(rgb(0x0f766e)).text_color(rgb(0xffffff))
                    .cursor_pointer().child("领料")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.wo_transfer = Some(items2.iter().map(|it| {
                            let remain = (fnum(it, "required_qty")
                                - fnum(it, "transferred_qty")).max(0.0);
                            let have = this.bin_qty_wh(&s(it, "item_code"),
                                &s(it, "source_warehouse"));
                            let dflt = if s(it, "source_warehouse")
                                == s(&w2, "wip_warehouse") {
                                remain
                            } else {
                                remain.min(have)
                            };
                            fmt_full(dflt)
                        }).collect());
                        this.wo_error.clear();
                        this.focus_field = Field::WoTransfer(0);
                        window.focus(&this.focus, cx);
                        cx.notify();
                    })));
            }
            let remain = fnum(&w, "qty") - fnum(&w, "produced_qty");
            foot = foot.child(div().id("wo-finish-open").px_4().py_2().rounded_md()
                .bg(rgb(0x2563eb)).text_color(rgb(0xffffff)).cursor_pointer()
                .child("完工入库")
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.wo_finish = Some((fmt_full(remain), String::new(), String::new()));
                    this.wo_error.clear();
                    this.focus_field = Field::WoFinish(0);
                    window.focus(&this.focus, cx);
                    cx.notify();
                })))
                .child(div().id("wo-close-open").px_4().py_2().rounded_md()
                    .bg(rgb(0xe8eef7)).cursor_pointer().child("关闭工单")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.wo_confirm = "close".into();
                        cx.notify();
                    })))
                .child(div().id("wo-cancel-open").px_4().py_2().rounded_md()
                    .bg(rgb(0xfee2e2)).text_color(rgb(0xb91c1c)).cursor_pointer()
                    .child("取消工单")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.wo_confirm = "cancel".into();
                        cx.notify();
                    })));
            if s(&w, "status") == "Not Started" {
                foot = foot.child(div().id("wo-delete-open").px_4().py_2().rounded_md()
                    .bg(rgb(0xfee2e2)).text_color(rgb(0xb91c1c)).cursor_pointer()
                    .child("删除")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.wo_confirm = "delete".into();
                        cx.notify();
                    })));
            }
        }
        foot = foot.child(div().id("wo-detail-close").px_4().py_2().rounded_md()
            .bg(rgb(0xe8eef7)).cursor_pointer().child("关闭")
            .on_click(cx.listener(|this, _, _, cx| {
                this.wo_detail = None;
                this.wo_transfer = None;
                this.wo_finish = None;
                this.wo_confirm.clear();
                this.wo_error.clear();
                this.focus_field = Field::Search;
                cx.notify();
            })));
        panel = panel.child(foot);
        div().absolute().inset_0().bg(gpui::rgba(0x0f1c2e88))
            .flex().items_center().justify_center().child(panel).into_any_element()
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
        let item = if edit_id.is_none() {
            active_item(&r, item_code, "批次物料")?
        } else {
            find_in(&r, "items", "code", item_code)
                .ok_or_else(|| format!("物料 {item_code} 不存在"))?.clone()
        };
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
    if let Some(bt) = find_in(raw, "batches", "id", &bid).cloned() {
        if s(&bt, "item_code") != code {
            return Err(format!("批次 {bid} 已属于物料 {}，不能用于 {code}", s(&bt, "item_code")));
        }
        if fbool(&bt, "disabled") {
            return Err(format!("批次 {bid} 已停用，不能再入库/完工使用，请换批号或在批次管理启用"));
        }
        let exp_in = expiry.trim();
        let exp_old = s(&bt, "expiry_date");
        if !exp_in.is_empty() && !exp_old.is_empty() && exp_in != exp_old {
            return Err(format!("批次 {bid} 已有到期日 {exp_old}，与填写的 {exp_in} 不一致，未过账；请改填 {exp_old}、留空沿用已有到期日，或换新批号"));
        }
        let mfg_in = mfg.trim();
        let mfg_old = s(&bt, "manufacturing_date");
        if !mfg_in.is_empty() && !mfg_old.is_empty() && mfg_in != mfg_old {
            return Err(format!("批次 {bid} 已有生产日期 {mfg_old}，与填写的 {mfg_in} 不一致，未过账；请改填 {mfg_old}、留空沿用，或换新批号"));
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
    if !qty.is_finite() || qty < 0.0 {
        return Err(format!("物料 {item} 数量必须是不小于 0 的数字"));
    }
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
    if !actual.is_finite() || !rate.is_finite() {
        return Err(format!("物料 {item} 台账数量异常，已拒绝过账"));
    }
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

/// 新建提交库存单据（Go createStockEntry，入库/出库/调拨 + 工单领料/退料；
/// 入库 rate=0 同 Go 界面，不显示金额）。wo_id 非空时单据/台账带 work_order_id。
fn create_stock_entry(raw: &mut HashMap<String, Vec<Value>>, counters: &mut serde_json::Map<String, Value>,
                      purpose: &str, remarks: &str, lines: &[SeInputLine]) -> Result<String, String> {
    create_stock_entry_wo(raw, counters, purpose, "", remarks, lines)
}
fn create_stock_entry_wo(raw: &mut HashMap<String, Vec<Value>>, counters: &mut serde_json::Map<String, Value>,
                      purpose: &str, wo_id: &str, remarks: &str, lines: &[SeInputLine]) -> Result<String, String> {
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
            if !ln.qty.is_finite() || ln.qty <= EPS {
                return Err(format!("物料 {} 数量必须大于 0", ln.item_code));
            }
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
                    post_sle(&mut r, &mut c, &se_id, purpose, wo_id, &ln.item_code,
                             &ln.target_warehouse, &b, ln.qty, 0.0)?;
                    let mut d = detail(ln.qty, &b, 0.0);
                    if let Some(o) = d.as_object_mut() { o.remove("source_warehouse"); }
                    expanded.push(d);
                }
                "Material Issue" => {
                    check_warehouse_usable(&r, &ln.source_warehouse)?;
                    let allocs = allocate(&r, &ln.item_code, &ln.source_warehouse, ln.qty, &ln.batch_no, true)?;
                    for (batch, q) in allocs {
                        let rate = post_sle(&mut r, &mut c, &se_id, purpose, wo_id, &ln.item_code,
                                            &ln.source_warehouse, &batch, -q, 0.0)?;
                        let mut d = detail(q, &batch, round_p(rate, 6));
                        if let Some(o) = d.as_object_mut() { o.remove("target_warehouse"); }
                        expanded.push(d);
                    }
                }
                "Material Transfer" | "Material Transfer for Manufacture" | "Material Return" => {
                    check_warehouse_usable(&r, &ln.source_warehouse)?;
                    check_warehouse_usable(&r, &ln.target_warehouse)?;
                    if ln.source_warehouse == ln.target_warehouse {
                        return Err(format!("物料 {} 源仓库与目标仓库不能相同", ln.item_code));
                    }
                    // 退料不拦过期（Go allocate blockExpired = purpose != Material Return）
                    let allocs = allocate(&r, &ln.item_code, &ln.source_warehouse, ln.qty,
                        &ln.batch_no, purpose != "Material Return")?;
                    for (batch, q) in allocs {
                        let rate = post_sle(&mut r, &mut c, &se_id, purpose, wo_id, &ln.item_code,
                                            &ln.source_warehouse, &batch, -q, 0.0)?;
                        post_sle(&mut r, &mut c, &se_id, purpose, wo_id, &ln.item_code,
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
        set_opt(&mut se, "work_order_id", wo_id);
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
            if !actual.is_finite() {
                return Err("原台账数量数据异常，不能冲销".into());
            }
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

/// 全量状态强校验（恢复备份/恢复演示种子用，v0.9.0）：
/// 结构（集合齐全、行是对象、数组/布尔/数值字段类型对）、主键非空唯一、
/// 必填字段非空、数量有限且为正。任一不过整份拒绝，调用方不落库不清空。
fn validate_state(raw: &HashMap<String, Vec<Value>>,
                  counters: &serde_json::Map<String, Value>) -> Result<(), String> {
    for (k, v) in counters {
        let ok = v.as_i64().map(|n| n >= 0).unwrap_or(false)
            || v.as_u64().is_some();
        if !ok {
            return Err(format!("counters.{k} 必须是不小于 0 的整数"));
        }
    }
    let req_str = |t: &str, row: &Value, f: &str| -> Result<String, String> {
        match row.get(f) {
            Some(Value::String(x)) if !x.trim().is_empty() => Ok(x.clone()),
            _ => Err(format!("{t} 行 {} 缺少必填字段 {f}",
                             key_of(t, row))),
        }
    };
    let num = |t: &str, row: &Value, f: &str| -> Result<Option<f64>, String> {
        match row.get(f) {
            None => Ok(None),
            Some(v) => match v.as_f64() {
                Some(n) if n.is_finite() => Ok(Some(n)),
                _ => Err(format!("{t} 行 {} 字段 {f} 必须是数字",
                                 key_of(t, row))),
            },
        }
    };
    let req_pos = |t: &str, row: &Value, f: &str| -> Result<f64, String> {
        match num(t, row, f)? {
            Some(n) if n > EPS => Ok(n),
            _ => Err(format!("{t} 行 {} 字段 {f} 必须大于 0",
                             key_of(t, row))),
        }
    };
    for t in TABLES {
        let rows = raw.get(t)
            .ok_or_else(|| format!("缺少集合 {t}"))?;
        let mut seen: Vec<String> = Vec::new();
        for row in rows {
            if !row.is_object() {
                return Err(format!("{t} 中有行不是对象"));
            }
            let k = key_of(t, row);
            if k.trim().is_empty() {
                return Err(format!("{t} 中有行主键为空"));
            }
            if seen.contains(&k) {
                return Err(format!("{t} 主键 {k} 重复"));
            }
            seen.push(k);
            for f in ["disabled", "is_group", "is_active", "is_default",
                      "has_batch", "skip_transfer", "explode", "no_bom"] {
                if let Some(v) = row.get(f) {
                    if !v.is_boolean() {
                        return Err(format!("{t} 行 {} 字段 {f} 必须是布尔值",
                                         key_of(t, row)));
                    }
                }
            }
            // version 只对 BOM 是数字；模板 version 是 "A/0" 字符串，不查
            for f in ["min_stock", "shelf_life_days", "standard_rate", "qty",
                      "produced_qty", "actual_qty",
                      "qty_after_transaction", "valuation_rate", "stock_value",
                      "stock_value_difference", "incoming_rate", "outgoing_rate",
                      "calibration_cycle", "maint_cycle", "font_size",
                      "row_height", "line_height", "title_size", "info_size",
                      "header_size", "footer_size", "pad_x", "pad_y",
                      "margin_left", "margin_right", "margin_top",
                      "margin_bottom"] {
                if let Some(n) = num(t, row, f)? {
                    if ["min_stock", "shelf_life_days", "calibration_cycle",
                        "maint_cycle"].contains(&f) && n < 0.0 {
                        return Err(format!("{t} 行 {} 字段 {f} 不能小于 0",
                                         key_of(t, row)));
                    }
                }
            }
            for f in ["items", "lines", "details", "payment", "permissions",
                      "cols", "infos"] {
                if let Some(v) = row.get(f) {
                    if !v.is_array() {
                        return Err(format!("{t} 行 {} 字段 {f} 必须是数组",
                                         key_of(t, row)));
                    }
                }
            }
            match t {
                "items" => {
                    req_str(t, row, "code")?;
                    req_str(t, row, "name")?;
                    req_str(t, row, "uom")?;
                }
                "warehouses" => { req_str(t, row, "name")?; }
                "batches" => {
                    req_str(t, row, "id")?;
                    req_str(t, row, "item_code")?;
                }
                "boms" => {
                    req_str(t, row, "id")?;
                    req_str(t, row, "item_code")?;
                    req_pos(t, row, "qty")?;
                    num(t, row, "version")?;
                    let lines = row.get("items").and_then(|x| x.as_array())
                        .filter(|a| !a.is_empty())
                        .ok_or_else(|| format!("boms 行 {} 至少要有一行子件",
                                               key_of(t, row)))?;
                    for ln in lines {
                        if !ln.is_object() {
                            return Err(format!("boms 行 {} 子件行不是对象",
                                               key_of(t, row)));
                        }
                        req_str(t, ln, "item_code")?;
                        req_pos(t, ln, "qty")?;
                        if let Some(scrap) = num(t, ln, "scrap_pct")? {
                            if scrap < 0.0 {
                                return Err(format!(
                                    "boms 行 {} 损耗率不能小于 0", key_of(t, row)));
                            }
                        }
                    }
                }
                "notices" => {
                    req_str(t, row, "id")?;
                    req_str(t, row, "customer")?;
                    let lines = row.get("lines").and_then(|x| x.as_array())
                        .filter(|a| !a.is_empty())
                        .ok_or_else(|| format!("notices 行 {} 至少要有一行产品",
                                               key_of(t, row)))?;
                    let mut line_ids: Vec<String> = Vec::new();
                    for ln in lines {
                        if !ln.is_object() {
                            return Err(format!("notices 行 {} 产品行不是对象",
                                               key_of(t, row)));
                        }
                        req_str(t, ln, "item_code")?;
                        req_pos(t, ln, "qty")?;
                        let lid = s(ln, "line_id");
                        if !lid.is_empty() {
                            if line_ids.contains(&lid) {
                                return Err(format!(
                                    "notices 行 {} 的 line_id {lid} 重复",
                                    key_of(t, row)));
                            }
                            line_ids.push(lid);
                        }
                    }
                }
                "work_orders" => {
                    req_str(t, row, "id")?;
                    req_str(t, row, "production_item")?;
                    req_pos(t, row, "qty")?;
                    for f in ["source_warehouse", "wip_warehouse",
                              "fg_warehouse"] {
                        req_str(t, row, f)?;
                    }
                    let status = s(row, "status");
                    if !["Not Started", "In Process", "Completed", "Closed",
                          "Cancelled"].contains(&status.as_str()) {
                        return Err(format!("work_orders 行 {} 状态「{status}」不认识",
                                           key_of(t, row)));
                    }
                    let items = row.get("items").and_then(|x| x.as_array())
                        .ok_or_else(|| format!("work_orders 行 {} 缺少需求行数组 items",
                                               key_of(t, row)))?;
                    for ln in items {
                        if !ln.is_object() {
                            return Err(format!("work_orders 行 {} 需求行不是对象",
                                               key_of(t, row)));
                        }
                        req_str(t, ln, "item_code")?;
                        req_pos(t, ln, "required_qty")?;
                        for f in ["transferred_qty", "consumed_qty"] {
                            if let Some(n) = num(t, ln, f)? {
                                if n < 0.0 {
                                    return Err(format!(
                                        "work_orders 行 {} 字段 {f} 不能小于 0",
                                        key_of(t, row)));
                                }
                            }
                        }
                    }
                }
                "stock_entries" => {
                    req_str(t, row, "id")?;
                    let purpose = req_str(t, row, "purpose")?;
                    if !["Material Receipt", "Material Issue",
                          "Material Transfer",
                          "Material Transfer for Manufacture", "Manufacture",
                          "Material Return"].contains(&purpose.as_str()) {
                        return Err(format!(
                            "stock_entries 行 {} 类型「{purpose}」不认识",
                            key_of(t, row)));
                    }
                    let details = row.get("details").and_then(|x| x.as_array())
                        .ok_or_else(|| format!(
                            "stock_entries 行 {} 缺少明细数组 details",
                            key_of(t, row)))?;
                    for ln in details {
                        if !ln.is_object() {
                            return Err(format!(
                                "stock_entries 行 {} 明细行不是对象",
                                key_of(t, row)));
                        }
                        req_str(t, ln, "item_code")?;
                        req_pos(t, ln, "qty")?;
                    }
                }
                "ledger" => {
                    match row.get("id").and_then(|x| x.as_i64()) {
                        Some(n) if n > 0 => {}
                        _ => return Err("ledger 行 id 必须是正整数".into()),
                    }
                    req_str(t, row, "item_code")?;
                    req_str(t, row, "warehouse")?;
                    if num(t, row, "actual_qty")?.is_none() {
                        return Err(format!("ledger 行 {} 缺少 actual_qty",
                                           key_of(t, row)));
                    }
                }
                "equipment" => {
                    req_str(t, row, "id")?;
                    req_str(t, row, "code")?;
                    req_str(t, row, "name")?;
                }
                "people" | "customers" => {
                    req_str(t, row, "id")?;
                    req_str(t, row, "name")?;
                }
                "templates" => {
                    req_str(t, row, "id")?;
                    let kind = req_str(t, row, "kind")?;
                    if !["notice", "workorder", "stockentry", "bom"]
                        .contains(&kind.as_str()) {
                        return Err(format!("templates 行 {} 类型「{kind}」不认识",
                                           key_of(t, row)));
                    }
                }
                _ => {}
            }
        }
    }
    Ok(())
}

/// 严格读库（v0.9.0）：空文件/非 SQLite/完整性不过/缺表/缺列/坏 JSON/
/// 主键不一致/全空库一律明确报错，绝不静默当空系统。strict_state=true 时
/// 再过 validate_state 全量强校验（种子释放/恢复演示用）。
fn read_db_file(path: &std::path::Path, strict_state: bool)
    -> Result<(HashMap<String, Vec<Value>>, serde_json::Map<String, Value>,
               String, HashMap<String, HashMap<String, String>>), String> {
    let meta = std::fs::metadata(path)
        .map_err(|e| format!("读取数据库文件 {} 失败：{e}", path.display()))?;
    if meta.len() == 0 {
        return Err(format!("数据库文件 {} 是空文件（0 字节）", path.display()));
    }
    {
        use std::io::Read;
        let mut head = [0u8; 16];
        let mut f = std::fs::File::open(path)
            .map_err(|e| format!("打开数据库文件 {} 失败：{e}", path.display()))?;
        let n = f.read(&mut head).unwrap_or(0);
        if n < 16 || &head != b"SQLite format 3\0" {
            return Err(format!("文件 {} 不是 SQLite 数据库（文件头不对）",
                               path.display()));
        }
    }
    let conn = rusqlite::Connection::open_with_flags(
        path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("打开数据库 {} 失败：{e}", path.display()))?;
    conn.busy_timeout(std::time::Duration::from_millis(5000)).ok();
    let quick: String = conn.query_row("PRAGMA quick_check", [], |r| r.get(0))
        .map_err(|e| format!("数据库 {} 完整性检查失败：{e}", path.display()))?;
    if quick != "ok" {
        return Err(format!("数据库 {} 完整性检查未通过：{quick}",
                           path.display()));
    }
    let mut tables: Vec<String> = Vec::new();
    {
        let mut stmt = conn.prepare(
            "SELECT name FROM sqlite_master WHERE type='table'")
            .map_err(|e| format!("读取数据库表清单失败：{e}"))?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| format!("读取数据库表清单失败：{e}"))?;
        for r in rows {
            tables.push(r.map_err(|e| format!("读取数据库表清单失败：{e}"))?);
        }
    }
    let missing: Vec<&str> = TABLES.iter().copied().chain(["meta"])
        .filter(|t| !tables.iter().any(|x| x == t)).collect();
    if !missing.is_empty() {
        return Err(format!("数据库 {} 缺少表：{}（不是完整的荃鼎 ERP 数据库）",
                           path.display(), missing.join("、")));
    }
    for t in TABLES.iter().copied().chain(["meta"]) {
        let mut cols: Vec<String> = Vec::new();
        let mut stmt = conn.prepare(&format!("PRAGMA table_info({t})"))
            .map_err(|e| format!("读取表 {t} 结构失败：{e}"))?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(1))
            .map_err(|e| format!("读取表 {t} 结构失败：{e}"))?;
        for r in rows {
            cols.push(r.map_err(|e| format!("读取表 {t} 结构失败：{e}"))?);
        }
        if !cols.iter().any(|c| c == "k") || !cols.iter().any(|c| c == "v") {
            return Err(format!("数据库表 {t} 缺少 k/v 列"));
        }
    }
    let mut raw: HashMap<String, Vec<Value>> = HashMap::new();
    let mut hashes: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut total_rows = 0usize;
    for t in TABLES {
        let mut stmt = conn.prepare(&format!("SELECT k, v FROM {t} ORDER BY rowid"))
            .map_err(|e| format!("读取表 {t} 失败：{e}"))?;
        let rows = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        }).map_err(|e| format!("读取表 {t} 失败：{e}"))?;
        let (mut out, mut hm) = (Vec::new(), HashMap::new());
        for r in rows {
            let (k, v) = r.map_err(|e| format!("读取表 {t} 行失败：{e}"))?;
            if k.trim().is_empty() {
                return Err(format!("表 {t} 有空主键行"));
            }
            if hm.contains_key(&k) {
                return Err(format!("表 {t} 主键 {k} 重复"));
            }
            let obj: Value = serde_json::from_str(&v).map_err(|e| format!(
                "表 {t} 行 {k} 的 JSON 已损坏：{e}"))?;
            if !obj.is_object() {
                return Err(format!("表 {t} 行 {k} 不是 JSON 对象"));
            }
            let inner = key_of(t, &obj);
            if inner != k {
                return Err(format!(
                    "表 {t} 主键不一致：数据库键「{k}」与行内主键「{inner}」不同"));
            }
            hm.insert(k, hash_str(&v));
            out.push(obj);
        }
        total_rows += out.len();
        hashes.insert(t.to_string(), hm);
        raw.insert(t.to_string(), out);
    }
    let (mut counters, mut company) = (serde_json::Map::new(), String::new());
    {
        let mut stmt = conn.prepare("SELECT k, v FROM meta")
            .map_err(|e| format!("读取 meta 失败：{e}"))?;
        let rows = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        }).map_err(|e| format!("读取 meta 失败：{e}"))?;
        let mut seen: Vec<String> = Vec::new();
        for r in rows {
            let (k, v) = r.map_err(|e| format!("读取 meta 行失败：{e}"))?;
            if seen.contains(&k) {
                return Err(format!("meta 键 {k} 重复"));
            }
            seen.push(k.clone());
            match k.as_str() {
                "company" => company = v,
                "counters" => {
                    counters = serde_json::from_str::<Value>(&v)
                        .ok()
                        .and_then(|x| x.as_object().cloned())
                        .ok_or_else(|| "meta.counters 已损坏（不是 JSON 对象）"
                            .to_string())?;
                }
                _ => {}
            }
        }
    }
    if total_rows == 0 {
        return Err(format!(
            "数据库 {} 所有集合都是空的（未初始化或数据已丢失），拒绝当空系统进入",
            path.display()));
    }
    if strict_state {
        validate_state(&raw, &counters)
            .map_err(|e| format!("数据库 {} 数据校验未通过：{e}", path.display()))?;
    }
    Ok((raw, counters, company, hashes))
}

fn unique_tmp_path(dir: &std::path::Path, stem: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos()).unwrap_or(0);
    dir.join(format!(".{stem}.tmp-{}-{nanos}", std::process::id()))
}

/// 种子原子释放（v0.9.0）：先复制到同目录临时文件并严格校验，再用硬链接
/// 原子落位——目标已存在时硬链接必失败，绝不覆盖已有库；竞态下另一进程
/// 先释放好则本进程直接用现成的。replace_empty=true 时目标是 0 字节空文件：
/// 先把空文件留作 .empty.bak 再落位。
fn release_seed_atomic(seed: &std::path::Path, path: &std::path::Path,
                       replace_empty: bool) -> Result<(), String> {
    let dir = path.parent().unwrap_or(std::path::Path::new("."));
    let tmp = unique_tmp_path(dir, "qd_erp.db");
    let cleanup = |tmp: &std::path::Path| { let _ = std::fs::remove_file(tmp); };
    {
        let mut src = std::fs::File::open(seed).map_err(|e| format!(
            "打开种子库 {} 失败：{e}", seed.display()))?;
        let mut dst = std::fs::OpenOptions::new().write(true).create_new(true)
            .open(&tmp).map_err(|e| format!("创建临时文件失败：{e}"))?;
        std::io::copy(&mut src, &mut dst)
            .map_err(|e| { cleanup(&tmp); format!("复制种子库失败：{e}") })?;
        dst.sync_all()
            .map_err(|e| { cleanup(&tmp); format!("写种子库临时文件失败：{e}") })?;
    }
    if let Err(e) = read_db_file(&tmp, true) {
        cleanup(&tmp);
        return Err(format!(
            "种子库 {} 已损坏，未释放（现有数据未改动）：{e}", seed.display()));
    }
    if replace_empty {
        // 目标仍是 0 字节才替换；已被别的进程写成真库就用现成的
        match std::fs::metadata(path) {
            Ok(m) if m.len() == 0 => {
                let aside = unique_tmp_path(dir, "qd_erp.db.empty")
                    .with_extension("bak");
                let _ = std::fs::hard_link(path, &aside);
                let _ = std::fs::remove_file(path);
            }
            _ => {
                cleanup(&tmp);
                return Ok(());
            }
        }
    }
    match std::fs::hard_link(&tmp, path) {
        Ok(()) => {
            cleanup(&tmp);
            Ok(())
        }
        Err(_) if path.exists() => {
            // 竞态：已有库（另一进程刚释放/建好），绝不覆盖
            cleanup(&tmp);
            Ok(())
        }
        Err(e) => {
            // 硬链接不可用（如文件系统不支持）且目标不存在时退回 rename
            match std::fs::rename(&tmp, path) {
                Ok(()) => Ok(()),
                Err(_) if path.exists() => {
                    cleanup(&tmp);
                    Ok(())
                }
                Err(e2) => {
                    cleanup(&tmp);
                    Err(format!("释放种子库到 {} 失败：{e} / {e2}",
                                path.display()))
                }
            }
        }
    }
}

/// 启动前确保数据库文件就绪：不存在/空文件时从种子原子释放；
/// 无种子或种子损坏明确报错，不建空库不进空系统。
fn ensure_db_file(path: &std::path::Path) -> Result<(), String> {
    let seed = path.with_file_name("qd_erp_seed.db");
    match std::fs::metadata(path) {
        Ok(m) if m.len() > 0 => Ok(()),
        Ok(_) => {
            // 0 字节空文件
            if seed.exists() {
                release_seed_atomic(&seed, path, true)
            } else {
                Err(format!(
                    "数据库 {} 是空文件（0 字节），且同目录没有种子库 qd_erp_seed.db。\
                     请把完整交付 zip 里的 qd_erp_seed.db 放到 exe 同目录后重启（程序会自动释放，空文件会留作 .bak）；\
                     或把空的 qd_erp.db 改名后从 backup/ 恢复一份数据库。{}",
                    path.display(),
                    seed_missing_guidance(&seed, true)))
            }
        }
        Err(_) => {
            if seed.exists() {
                release_seed_atomic(&seed, path, false)
            } else {
                Err(format!(
                    "未找到数据库 {}。{} 或把本程序放到 Go 版 exe 同目录（已有 qd_erp.db 处）再打开；已有库绝不覆盖。",
                    path.display(),
                    seed_missing_guidance(&seed, false)))
            }
        }
    }
}
fn local_utc_offset_secs() -> i64 {
    static OFFSET: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    *OFFSET.get_or_init(|| {
        // SQLite localtime 使用操作系统本地时区（同 Go time.Now），不写死 UTC+8。
        rusqlite::Connection::open_in_memory().ok()
            .and_then(|conn| conn.query_row(
                "SELECT CAST(strftime('%s','now','localtime') AS INTEGER) - CAST(strftime('%s','now') AS INTEGER)",
                [], |r| r.get::<_, i64>(0)).ok())
            .unwrap_or(0)
    })
}
fn local_epoch_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64).unwrap_or(0) + local_utc_offset_secs()
}
fn today_str() -> String {
    let days = local_epoch_secs().div_euclid(86400);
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
    let secs = local_epoch_secs().rem_euclid(86400);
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
    // 系统随机 8 字节盐，格式同 Go：salt_hex:sha256(salt_bytes||password)_hex
    let mut salt_bytes = [0u8; 8];
    getrandom::fill(&mut salt_bytes).expect("系统随机数不可用，拒绝用弱盐保存密码");
    let salt = hex::encode(salt_bytes);
    let mut h = Sha256::new();
    h.update(&salt_bytes);
    h.update(pw.as_bytes());
    format!("{salt}:{}", hex::encode(h.finalize()))
}
fn prune_backups(dir: &std::path::Path, prefix: &str, keep: usize) {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir).map(|rd| rd.flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str())
            .map(|n| n.starts_with(prefix) && n.ends_with(".db")).unwrap_or(false))
        .collect()).unwrap_or_default();
    files.sort();
    if files.len() > keep {
        let excess = files.len() - keep;
        for f in files.into_iter().take(excess) {
            let _ = std::fs::remove_file(f);
        }
    }
}
/// 破坏性操作前强制快照：失败返回 Err，调用方必须中止操作。保留最近 10 份。
fn snapshot_before_destructive(label: &str) -> Result<PathBuf, String> {
    let path = db_path();
    let dir = path.parent().ok_or("数据库路径无父目录，不能快照")?.join("backup");
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建 backup 目录失败，已中止操作：{e}"))?;
    let stamp = now_str().replace(['-', ' ', ':'], "");
    let mut rnd = [0u8; 4];
    getrandom::fill(&mut rnd).map_err(|e| format!("系统随机数不可用，已中止操作：{e}"))?;
    let safe_label: String = label.chars().filter(|c| c.is_alphanumeric() || *c == '_').collect();
    let dest = dir.join(format!("pre_{safe_label}_{stamp}_{}.db", hex::encode(rnd)));
    let conn = rusqlite::Connection::open(&path)
        .map_err(|e| format!("打开数据库做操作前快照失败，已中止操作：{e}"))?;
    conn.busy_timeout(std::time::Duration::from_millis(5000)).ok();
    conn.execute("VACUUM INTO ?1", [dest.display().to_string()])
        .map_err(|e| format!("操作前快照失败，已中止操作（当前数据未改动）：{e}"))?;
    prune_backups(&dir, "pre_", 10);
    Ok(dest)
}

/// 保存（v0.9.0 并发竞态修复）：
/// 1) 先校验待写数据（集合齐全、行是对象、主键非空唯一），坏数据拒绝落库；
/// 2) 每日备份在写事务外先行（临时文件+硬链接落位，半成品不冒充备份），
///    不拉长写锁窗口；
/// 3) BEGIN IMMEDIATE 拿写锁后，在事务内复检全部集合哈希与 meta 的
///    counters/company 是否仍与载入时一致——Go 版/其他程序改过就整单
///    拒绝（EXTERNAL_CHANGED），绝不覆盖对方数据。复检与写入在同一
///    事务内，中间没有竞态窗口。
fn save_data(data: &Data, new_raw: &HashMap<String, Vec<Value>>,
             counters: &serde_json::Map<String, Value>) -> Result<HashMap<String, HashMap<String, String>>, String> {
    save_data_company(data, new_raw, counters, &data.company.clone())
}
fn save_data_company(data: &Data, new_raw: &HashMap<String, Vec<Value>>,
             counters: &serde_json::Map<String, Value>, company: &str)
             -> Result<HashMap<String, HashMap<String, String>>, String> {
    // 待写数据校验：缺集合会误删整表、主键空/重复会串行，一律先拦
    for t in TABLES {
        let rows = new_raw.get(t)
            .ok_or_else(|| format!("内部数据缺少集合 {t}，已拒绝保存（未改动数据库）"))?;
        let mut seen: Vec<String> = Vec::new();
        for v in rows {
            if !v.is_object() {
                return Err(format!("集合 {t} 有行不是对象，已拒绝保存"));
            }
            let k = key_of(t, v);
            if k.trim().is_empty() {
                return Err(format!("集合 {t} 有行主键为空，已拒绝保存"));
            }
            if seen.contains(&k) {
                return Err(format!("集合 {t} 主键 {k} 重复，已拒绝保存"));
            }
            seen.push(k);
        }
    }
    let path = db_path();
    match std::fs::metadata(&path) {
        Ok(m) if m.len() > 0 => {}
        _ => return Err(format!(
            "数据库文件 {} 不存在或为空，已拒绝保存（不会自动建空库覆盖）",
            path.display())),
    }
    let mut conn = rusqlite::Connection::open(&path)
        .map_err(|e| format!("打开数据库失败：{e}"))?;
    conn.busy_timeout(std::time::Duration::from_millis(5000)).ok();
    conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;")
        .map_err(|e| format!("数据库设置失败：{e}"))?;
    // 写前每日备份（当天已有不重复）：事务外先行，临时文件写完再硬链接落位
    if let Some(dir) = path.parent() {
        let bak_dir = dir.join("backup");
        let _ = std::fs::create_dir_all(&bak_dir);
        let bak = bak_dir.join(format!("qd_erp_{}.db", today_str()));
        if !bak.exists() {
            let tmp = unique_tmp_path(&bak_dir, "qd_erp_backup");
            if conn.execute("VACUUM INTO ?1", [tmp.display().to_string()]).is_ok() {
                let _ = std::fs::hard_link(&tmp, &bak);
            }
            let _ = std::fs::remove_file(&tmp);
        }
    }
    if let Some(dir) = path.parent() {
        prune_backups(&dir.join("backup"), "qd_erp_", 30);
    }
    let locked = |e: &rusqlite::Error| {
        let m = e.to_string();
        m.contains("locked") || m.contains("busy")
    };
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| {
            if locked(&e) {
                "数据库被占用（Go 版正在写入），稍等几秒再保存".to_string()
            } else {
                format!("开启事务失败：{e}")
            }
        })?;
    // 事务内复检：集合哈希 + meta counters/company 与载入时一致才写
    for t in TABLES {
        let mut hm: HashMap<String, String> = HashMap::new();
        let mut stmt = tx.prepare(&format!("SELECT k, v FROM {t}"))
            .map_err(|e| format!("数据库缺少表 {t} 或读取失败，已拒绝保存：{e}"))?;
        let rows = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        }).map_err(|e| format!("读取表 {t} 失败，已拒绝保存：{e}"))?;
        for r in rows {
            let (k, v) = r.map_err(|e| format!("读取表 {t} 行失败，已拒绝保存：{e}"))?;
            hm.insert(k, hash_str(&v));
        }
        drop(stmt);
        if &hm != data.hashes.get(t).unwrap_or(&HashMap::new()) {
            return Err("EXTERNAL_CHANGED".into());
        }
    }
    {
        let mut stmt = tx.prepare("SELECT k, v FROM meta")
            .map_err(|e| format!("数据库缺少 meta 表或读取失败，已拒绝保存：{e}"))?;
        let rows = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        }).map_err(|e| format!("读取 meta 失败，已拒绝保存：{e}"))?;
        let (mut db_company, mut db_counters) =
            (String::new(), serde_json::Map::new());
        for r in rows {
            let (k, v) = r.map_err(|e| format!("读取 meta 行失败，已拒绝保存：{e}"))?;
            match k.as_str() {
                "company" => db_company = v,
                "counters" => {
                    db_counters = serde_json::from_str::<Value>(&v)
                        .ok()
                        .and_then(|x| x.as_object().cloned())
                        .ok_or_else(|| "meta.counters 已损坏，已拒绝保存".to_string())?;
                }
                _ => {}
            }
        }
        drop(stmt);
        if db_company != data.company
            || Value::Object(db_counters) != Value::Object(data.counters.clone()) {
            return Err("EXTERNAL_CHANGED".into());
        }
    }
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
    for (k, v) in [("company", company.to_string()), ("counters", counters_text)] {
        tx.execute(
            "INSERT INTO meta(k,v) VALUES(?1,?2) ON CONFLICT(k) DO UPDATE SET v=excluded.v",
            rusqlite::params![k, v],
        )
        .map_err(|e| format!("写入 meta 失败：{e}"))?;
    }
    tx.commit().map_err(|e| {
        if locked(&e) {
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
    options: Vec<String>, // 非空=下拉列表点选
    allow_new: bool, // 可下拉也可直接录新值（物料组/类别/单位/部门）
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
    FormField { key, label, value, options: Vec::new(), allow_new: false, is_bool: false, is_password: false }
}
fn ffo(key: &'static str, label: &'static str, value: String, options: Vec<String>) -> FormField {
    FormField { key, label, value, options, allow_new: false, is_bool: false, is_password: false }
}
fn ffo_new(key: &'static str, label: &'static str, value: String, options: Vec<String>) -> FormField {
    FormField { key, label, value, options, allow_new: true, is_bool: false, is_password: false }
}
fn ffb(key: &'static str, label: &'static str, on: bool) -> FormField {
    FormField { key, label, value: if on { "是".into() } else { "否".into() },
        options: vec!["是".into(), "否".into()], allow_new: false, is_bool: true, is_password: false }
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
        let pos = self.cursor_byte();
        let u = utf16_len(&self.field_text()[..pos].to_string());
        Some(UTF16Selection { range: u..u, reversed: false })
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
        // 与键盘直输去重：同一字符 80ms 内 IME 又提交一次则跳过
        if range.is_none() && self.marked_range.is_none() {
            if let Some((ch, t)) = &self.last_direct {
                if ch == text && t.elapsed() < std::time::Duration::from_millis(80) {
                    self.last_direct = None;
                    return;
                }
            }
        }
        let cur = self.field_text().clone();
        let (start, end) = match range {
            Some(r) => (byte_from_utf16(&cur, r.start), byte_from_utf16(&cur, r.end)),
            None => match &self.marked_range {
                Some(m) => (m.start.min(cur.len()), m.end.min(cur.len())),
                None => { let p = self.cursor_byte().min(cur.len()); (p, p) }
            },
        };
        let end = end.max(start).min(cur.len());
        let start = start.min(end);
        let new = format!("{}{}{}", &cur[..start], text, &cur[end..]);
        *self.field_text() = new;
        self.cursor_pos = Some(start + text.len());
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
                None => { let p = self.cursor_byte().min(cur.len()); (p, p) }
            },
        };
        let end = end.max(start).min(cur.len());
        let start = start.min(end);
        let new = format!("{}{}{}", &cur[..start], new_text, &cur[end..]);
        *self.field_text() = new;
        self.cursor_pos = Some(start + new_text.len());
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
            .font(gpui::Font {
                family: "HarmonyOS Sans SC".into(),
                fallbacks: Some(gpui::FontFallbacks::from_fonts(vec![
                    "HarmonyOS Sans".into(), "Microsoft YaHei".into(), "微软雅黑".into()])),
                ..Default::default()
            })
            .bg(rgb(0xf4f7fb))
            .text_color(rgb(0x17233a))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key));
        if !self.logged_in {
            return root.child(self.render_login(cx)).into_any_element();
        }
        let nav = self.nav;
        if !self.nav_allowed(nav) { self.nav = 0; }
        if self.nav == NAV_BASIC {
            if self.basic_tab == 2 && !self.has_perm("templates") { self.basic_tab = 0; }
            if self.basic_tab < 2 && !self.has_perm("basic") && self.has_perm("templates") {
                self.basic_tab = 2;
            }
        }
        let nav = self.nav;
        let visible_nav: Vec<(usize, &'static str)> = NAV.iter().enumerate()
            .filter(|(i, _)| self.nav_allowed(*i)).map(|(i, n)| (i, *n)).collect();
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
            .children(visible_nav.into_iter().map(|(i, name)| {
                div()
                    .id(SharedString::from(format!("nav-{}", i)))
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
            .child(div().px_2().text_xs().text_color(rgb(0x8fa6c4)).child("GPUI v0.11.0 一致性与关联"));
        let content = match nav {
            0 => self.render_dashboard(cx).into_any_element(),
            4 => self.render_boms(cx),
            5 => self.render_notices(cx),
            NAV_WO => self.render_work_orders(cx),
            NAV_SE => self.render_stock_entries(cx),
            NAV_BASIC if self.basic_tab == 2 => self.render_templates_wrapped(cx),
            NAV_SETTINGS => self.render_settings_wrapped(cx),
            _ => self.render_module(cx),
        };
        let form_overlay = if self.wo_new_form.is_some() {
            Some(self.render_wo_new_form(cx))
        } else if self.notice_form.is_some() {
            Some(self.render_notice_form(cx))
        } else if self.gen_form.is_some() {
            Some(self.render_generate_form(cx))
        } else if self.wo_detail.is_some() {
            Some(self.render_wo_detail(cx))
        } else if self.bom_form.is_some() {
            Some(self.render_bom_form(cx))
        } else if self.bom_copy.is_some() {
            Some(self.render_bom_copy(cx))
        } else if self.bom_explode.is_some() {
            Some(self.render_bom_explode(cx))
        } else if self.form.is_some() {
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
            .when(self.any_modal(), |d| d.child(
                div().id("modal-close-x").absolute().top_3().right_4()
                    .w(px(36.)).h(px(36.)).rounded_md().bg(rgb(0xfee2e2))
                    .text_color(rgb(0xb91c1c)).flex().items_center().justify_center()
                    .cursor_pointer().text_lg().child("×")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.close_top_modal();
                        window.focus(&this.focus, cx);
                        cx.notify();
                    }))))
            .children(self.render_dropdown(cx))
            .into_any_element()
    }
}

fn main() {
    application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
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

    fn bom_synth() -> HashMap<String, Vec<Value>> {
        let mut raw: HashMap<String, Vec<Value>> = HashMap::new();
        raw.insert("items".into(), vec![
            serde_json::json!({"code":"FG","name":"成品电极","group":"成品","uom":"PCS","disabled":false}),
            serde_json::json!({"code":"FG2","name":"成品二","group":"成品","uom":"PCS","disabled":false}),
            serde_json::json!({"code":"FG3","name":"成品三","group":"成品","uom":"PCS","disabled":false}),
            serde_json::json!({"code":"SEMI","name":"半成品胶","group":"半成品","uom":"PCS","disabled":false}),
            serde_json::json!({"code":"LBL","name":"标签","group":"包材","uom":"张","disabled":false}),
            serde_json::json!({"code":"BOX","name":"纸盒","group":"包材","uom":"PCS","disabled":false}),
            serde_json::json!({"code":"RM-M","name":"离型膜","group":"原材料","uom":"米","disabled":false}),
            serde_json::json!({"code":"RM-P","name":"纽扣","group":"原材料","uom":"PCS","disabled":false}),
            serde_json::json!({"code":"X","name":"物料X","group":"半成品","uom":"个","disabled":false}),
            serde_json::json!({"code":"Y","name":"物料Y","group":"半成品","uom":"个","disabled":false}),
        ]);
        raw.insert("warehouses".into(), vec![
            serde_json::json!({"name":"原材料仓","is_group":false,"disabled":false}),
            serde_json::json!({"name":"在制仓","is_group":false,"disabled":false}),
        ]);
        for t in ["boms", "work_orders"] {
            raw.insert(t.into(), Vec::new());
        }
        raw.insert("customers".into(), vec![
            serde_json::json!({"id":"CUS-1","name":"客户甲","disabled":false}),
        ]);
        raw.insert("people".into(), vec![
            serde_json::json!({"id":"P-1","name":"王虎","disabled":false}),
            serde_json::json!({"id":"P-2","name":"彭雪","disabled":false}),
        ]);
        raw
    }
    fn bl(code: &str, qty: f64, scrap: f64, wh: &str, remark: &str) -> BomLineInput {
        BomLineInput { item_code: code.into(), qty, scrap_pct: scrap,
            source_warehouse: wh.into(), remark: remark.into() }
    }
    fn bi(code: &str, customer: &str, is_default: bool, lines: Vec<BomLineInput>) -> BomInput {
        BomInput { item_code: code.into(), qty: 1.0, customer: customer.into(),
            description: String::new(), is_active: true, is_default, lines }
    }
    fn bom_of(raw: &HashMap<String, Vec<Value>>, id: &str) -> Value {
        find_in(raw, "boms", "id", id).unwrap().clone()
    }
    fn req_qty(rows: &[ReqLine], code: &str) -> f64 {
        rows.iter().filter(|r| r.item_code == code).map(|r| r.qty).sum()
    }

    #[test]
    fn bom_flow() {
        let mut raw = bom_synth();
        // 分数用量录入与显示：计数单位 1/25，米保持小数
        assert_eq!(parse_qty("1/25"), Some(0.04));
        assert_eq!(parse_qty("0.02"), Some(0.02));
        assert_eq!(parse_qty("1/0"), None);
        assert_eq!(format_unit_qty(0.04, "PCS"), "1/25");
        assert_eq!(format_unit_qty(0.02, "米"), "0.02");
        assert_eq!(format_unit_qty(0.5, "个"), "1/2");
        assert_eq!(format_unit_qty(2.0, "PCS"), "2");

        // 校验：产品/子件不存在、用量 0、空行、基数 0、含自身
        assert!(save_bom(&mut raw, None, None,
            &bi("NOPE", "", true, vec![bl("LBL", 1.0, 0.0, "", "")])).is_err());
        assert!(save_bom(&mut raw, None, None,
            &bi("FG", "", true, vec![bl("NOPE", 1.0, 0.0, "", "")]))
            .unwrap_err().contains("不在物料主数据"));
        assert!(save_bom(&mut raw, None, None,
            &bi("FG", "", true, vec![bl("LBL", 0.0, 0.0, "", "")]))
            .unwrap_err().contains("用量必须大于 0"));
        assert!(save_bom(&mut raw, None, None, &bi("FG", "", true, vec![])).is_err());
        let mut bad_base = bi("FG", "", true, vec![bl("LBL", 1.0, 0.0, "", "")]);
        bad_base.qty = 0.0;
        assert!(save_bom(&mut raw, None, None, &bad_base).is_err());
        assert!(save_bom(&mut raw, None, None,
            &bi("FG", "", true, vec![bl("FG", 1.0, 0.0, "", "")]))
            .unwrap_err().contains("不能包含成品自身"));
        assert!(rows_of(&raw, "boms").is_empty(), "校验失败不落半单");

        // 新建 FG BOM（SEMI 尚无子件 BOM）：同物料 BOX 两行
        let fg_lines = vec![
            bl("LBL", 1.0, 0.0, "原材料仓", ""),
            bl("SEMI", 2.0, 5.0, "在制仓", ""),
            bl("BOX", 0.04, 0.0, "原材料仓", "一盒装25PCS"),
            bl("BOX", 1.0, 0.0, "原材料仓", "外箱"),
        ];
        let fg_id = save_bom(&mut raw, None, None,
            &bi("FG", "客户甲", true, fg_lines.clone())).unwrap();
        let fg = bom_of(&raw, &fg_id);
        assert_eq!(s(&fg, "status"), "草稿");
        assert_eq!(fnum(&fg, "version"), 1.0);
        assert_eq!(s(&fg, "customer"), "客户甲");
        assert_eq!(bom_lines_of(&fg).len(), 4, "同物料多行保留");
        assert_eq!(s(&bom_lines_of(&fg)[2], "uom"), "PCS", "单位以物料主数据回填");
        let paper = bom_paper_rows(&raw, &fg);
        assert_eq!(paper.len(), 4, "子件 BOM 未建时纸面无展开行");
        assert_eq!(paper[2].qty_text, "1/25");
        assert_eq!(paper[3].code, "BOX");

        // 子件 BOM 单独新建（SEMI）：保存后 FG 纸面自动展开 2.1/2.2 备注子件
        let semi_id = save_bom(&mut raw, None, None, &bi("SEMI", "", true, vec![
            bl("RM-M", 0.02, 10.0, "原材料仓", ""),
            bl("RM-P", 0.02, 0.0, "原材料仓", ""),
        ])).unwrap();
        finalize_bom(&mut raw, &semi_id).unwrap();
        let paper = bom_paper_rows(&raw, &bom_of(&raw, &fg_id));
        assert_eq!(paper.len(), 6);
        assert_eq!(paper[2].no, "2.1");
        assert_eq!(paper[2].code, "RM-M");
        assert_eq!(paper[2].qty_text, "0.04", "米小数：2×0.02");
        assert_eq!(paper[2].remark, "子件");
        assert!(paper[2].sub);
        assert_eq!(paper[3].no, "2.2");
        assert_eq!(paper[3].qty_text, "1/25", "PCS 分数：2×0.02=0.04");
        assert_eq!(paper[3].remark, "子件");

        // 后续任何 BOM 直接调用子件 BOM：FG2 用 SEMI 1 个，纸面 1.1/1.2 按比例换算
        let fg2_id = save_bom(&mut raw, None, None,
            &bi("FG2", "", true, vec![bl("SEMI", 1.0, 0.0, "在制仓", "")])).unwrap();
        let paper2 = bom_paper_rows(&raw, &bom_of(&raw, &fg2_id));
        assert_eq!(paper2.len(), 3);
        assert_eq!(paper2[1].no, "1.1");
        assert_eq!(paper2[1].qty_text, "0.02");
        assert_eq!(paper2[2].qty_text, "1/50");

        // 多级展开：直接需求（含损耗、同物料汇总）与展开到原材料汇总
        let fg = bom_of(&raw, &fg_id);
        let direct = explode_bom(&raw, &fg, 100.0, false);
        assert_eq!(req_qty(&direct, "LBL"), 100.0);
        assert_eq!(req_qty(&direct, "SEMI"), 210.0, "2×100×1.05 损耗");
        assert_eq!(req_qty(&direct, "BOX"), 104.0, "同物料多行展开汇总 4+100");
        let exploded = explode_bom(&raw, &fg, 100.0, true);
        assert_eq!(req_qty(&exploded, "SEMI"), 0.0, "展开后半成品不再出现");
        assert!((req_qty(&exploded, "RM-M") - 4.62).abs() < 1e-9, "210×0.02×1.1");
        assert!((req_qty(&exploded, "RM-P") - 4.2).abs() < 1e-9);
        assert_eq!(req_qty(&exploded, "LBL"), 100.0);
        assert_eq!(req_qty(&exploded, "BOX"), 104.0);
        assert!(exploded.iter().find(|r| r.item_code == "RM-M").unwrap().level >= 2);

        // 定版 → 定版可直接修改，版本与定版状态不变
        finalize_bom(&mut raw, &fg_id).unwrap();
        let fg = bom_of(&raw, &fg_id);
        assert_eq!(s(&fg, "status"), "定版");
        assert!(fbool(&fg, "is_default") && fbool(&fg, "is_active"));
        let created = s(&fg, "created_at");
        let mut edited = bi("FG", "客户甲", true, fg_lines.clone());
        edited.lines[0].qty = 2.0;
        save_bom(&mut raw, Some(&fg_id), None, &edited).unwrap();
        let fg = bom_of(&raw, &fg_id);
        assert_eq!(fnum(&fg, "version"), 1.0, "定版直接改版本不变");
        assert_eq!(s(&fg, "status"), "定版", "定版直接改状态不变");
        assert_eq!(s(&fg, "created_at"), created);
        assert_eq!(fnum(&bom_lines_of(&fg)[0], "qty"), 2.0);

        // 升版留历史：新 v2 草稿，旧 v1 定版仍为现行版；v2 定版后现行版切换
        let mut rev = bi("FG", "客户甲", false, fg_lines.clone());
        rev.lines[0].qty = 3.0;
        let fg_v2 = save_bom(&mut raw, None, Some(&fg_id), &rev).unwrap();
        assert_ne!(fg_v2, fg_id);
        let v2 = bom_of(&raw, &fg_v2);
        assert_eq!(fnum(&v2, "version"), 2.0);
        assert_eq!(s(&v2, "status"), "草稿");
        assert_eq!(s(&default_bom(&raw, "FG").unwrap(), "id"), fg_id, "草稿不抢现行版");
        finalize_bom(&mut raw, &fg_v2).unwrap();
        assert_eq!(s(&default_bom(&raw, "FG").unwrap(), "id"), fg_v2);
        let v1 = bom_of(&raw, &fg_id);
        assert_eq!(s(&v1, "status"), "定版", "旧版保留历史");
        assert!(!fbool(&v1, "is_default"));

        // 循环引用：间接 SEMI→FG（FG→SEMI）拦截且不落库；新建 X→Y 而 Y→X 拦截
        let semi_before = bom_of(&raw, &semi_id);
        let err = save_bom(&mut raw, Some(&semi_id), None,
            &bi("SEMI", "", true, vec![bl("FG", 1.0, 0.0, "", "")])).unwrap_err();
        assert!(err.contains("循环引用"), "{err}");
        assert_eq!(bom_lines_of(&bom_of(&raw, &semi_id)).len(),
            bom_lines_of(&semi_before).len(), "循环拦截不落半单");
        save_bom(&mut raw, None, None,
            &bi("Y", "", true, vec![bl("X", 1.0, 0.0, "", "")])).unwrap();
        let err = save_bom(&mut raw, None, None,
            &bi("X", "", true, vec![bl("Y", 1.0, 0.0, "", "")])).unwrap_err();
        assert!(err.contains("循环引用"), "{err}");

        // 复制 BOM：到 FG3 草稿 v1 行原样；复制到 SEMI（行含 SEMI 自身）拦截；目标不存在拦截
        let copied = copy_bom(&mut raw, &fg_v2, "FG3").unwrap();
        let cb = bom_of(&raw, &copied);
        assert_eq!(s(&cb, "status"), "草稿");
        assert_eq!(fnum(&cb, "version"), 1.0);
        assert_eq!(bom_lines_of(&cb).len(), 4);
        assert_eq!(s(&cb, "customer"), "客户甲");
        assert!(copy_bom(&mut raw, &fg_v2, "SEMI").is_err());
        assert!(copy_bom(&mut raw, &fg_v2, "NOPE").is_err());

        // 停用/启用子件 BOM：停用后纸面不展开、展开按原材料计；启用恢复
        let mut semi_input = bom_to_input(&bom_of(&raw, &semi_id));
        semi_input.is_active = false;
        save_bom(&mut raw, Some(&semi_id), None, &semi_input).unwrap();
        assert!(default_bom(&raw, "SEMI").is_none());
        assert_eq!(bom_paper_rows(&raw, &bom_of(&raw, &fg_v2)).len(), 4);
        let exploded = explode_bom(&raw, &bom_of(&raw, &fg_v2), 100.0, true);
        assert_eq!(req_qty(&exploded, "SEMI"), 210.0);
        semi_input.is_active = true;
        save_bom(&mut raw, Some(&semi_id), None, &semi_input).unwrap();
        assert_eq!(bom_paper_rows(&raw, &bom_of(&raw, &fg_v2)).len(), 6);

        // 删除：被未取消工单使用的 BOM 不能删
        raw.entry("work_orders".into()).or_default().push(serde_json::json!({
            "id": "WO-TEST-1", "bom_id": fg_v2, "status": "Not Started"}));
        assert!(delete_bom(&mut raw, &fg_v2).unwrap_err().contains("已被工单"));
        delete_bom(&mut raw, &copied).unwrap();
        assert!(find_in(&raw, "boms", "id", &copied).is_none());
    }

    #[test]
    fn bom_flow_db() {
        // QD_ERP_DB 指向种子库副本：子件+成品 BOM 新建/定版/定版直接改/升版落库后重读核对，
        // 之后 Go 版打开同一测试库应能读到 BOM 并展开（见交付说明）。
        let data = load_data();
        assert!(data.error.is_empty(), "{}", data.error);
        let mut raw = data.raw.clone();
        for (code, name, group, uom) in [
            ("TEST-GPUI-BOM-FG", "GPUI BOM测试成品", "成品", "PCS"),
            ("TEST-GPUI-BOM-SEMI", "GPUI BOM测试半成品", "半成品", "PCS"),
            ("TEST-GPUI-BOM-RM", "GPUI BOM测试原料", "原材料", "米"),
            ("TEST-GPUI-BOM-BOX", "GPUI BOM测试纸盒", "包材", "PCS"),
        ] {
            raw.entry("items".into()).or_default().push(serde_json::json!({
                "code": code, "name": name, "group": group, "uom": uom,
                "has_batch": false, "disabled": false,
                "valuation_method": "Moving Average", "standard_rate": 0,
                "created_at": now_str(), "modified_at": now_str()
            }));
        }
        if find_in(&raw, "customers", "name", "测试客户").is_none() {
            raw.entry("customers".into()).or_default().push(serde_json::json!({
                "id":"TEST-GPUI-CUS","name":"测试客户","disabled":false}));
        }
        for name in ["王虎", "彭雪"] {
            if !rows_of(&raw, "people").iter().any(|v| s(v, "name") == name) {
                raw.entry("people".into()).or_default().push(serde_json::json!({
                    "id":format!("TEST-GPUI-{name}"),"name":name,"disabled":false}));
            }
        }
        let semi_id = save_bom(&mut raw, None, None,
            &bi("TEST-GPUI-BOM-SEMI", "", true, vec![
                bl("TEST-GPUI-BOM-RM", 0.02, 10.0, "原材料仓", ""),
            ])).unwrap();
        finalize_bom(&mut raw, &semi_id).unwrap();
        let fg_id = save_bom(&mut raw, None, None,
            &bi("TEST-GPUI-BOM-FG", "测试客户", true, vec![
                bl("TEST-GPUI-BOM-BOX", 0.04, 0.0, "原材料仓", "一盒装25PCS"),
                bl("TEST-GPUI-BOM-SEMI", 2.0, 5.0, "在制仓", ""),
                bl("TEST-GPUI-BOM-BOX", 1.0, 0.0, "原材料仓", "外箱"),
            ])).unwrap();
        finalize_bom(&mut raw, &fg_id).unwrap();
        // 定版直接改备注，版本/状态不变
        let mut edited = bom_to_input(&bom_of(&raw, &fg_id));
        edited.lines[0].remark = "一盒装25PCS（改）".into();
        save_bom(&mut raw, Some(&fg_id), None, &edited).unwrap();
        // 升版 v2 草稿后定版成为现行版
        let v2_id = save_bom(&mut raw, None, Some(&fg_id),
            &bi("TEST-GPUI-BOM-FG", "测试客户", false, edited.lines.clone())).unwrap();
        finalize_bom(&mut raw, &v2_id).unwrap();
        save_data(&data, &raw, &data.counters).expect("save");
        let data2 = load_data();
        let v2 = bom_of(&data2.raw, &v2_id);
        assert_eq!(fnum(&v2, "version"), 2.0);
        assert_eq!(s(&v2, "status"), "定版");
        assert_eq!(s(&default_bom(&data2.raw, "TEST-GPUI-BOM-FG").unwrap(), "id"), v2_id);
        assert_eq!(s(&bom_of(&data2.raw, &fg_id), "status"), "定版");
        let paper = bom_paper_rows(&data2.raw, &v2);
        assert_eq!(paper.len(), 4, "3 行 + 子件展开 2.1");
        assert_eq!(paper[0].qty_text, "1/25");
        assert_eq!(paper[2].no, "2.1");
        assert_eq!(paper[2].remark, "子件");
        let exploded = explode_bom(&data2.raw, &v2, 100.0, true);
        assert!((req_qty(&exploded, "TEST-GPUI-BOM-RM") - 4.62).abs() < 1e-9);
        assert_eq!(req_qty(&exploded, "TEST-GPUI-BOM-BOX"), 104.0);
        let bak = db_path().parent().unwrap().join("backup")
            .join(format!("qd_erp_{}.db", today_str()));
        assert!(bak.exists(), "backup missing");
    }


    fn wo_synth() -> (HashMap<String, Vec<Value>>, serde_json::Map<String, Value>) {
        let mut raw: HashMap<String, Vec<Value>> = HashMap::new();
        raw.insert("items".into(), vec![
            serde_json::json!({"code":"FG","name":"成品电极","group":"成品","uom":"片","has_batch":true,"shelf_life_days":730,"disabled":false}),
            serde_json::json!({"code":"FG2","name":"无BOM成品","group":"成品","uom":"片","has_batch":true,"shelf_life_days":730,"disabled":false}),
            serde_json::json!({"code":"SEMI","name":"半成品胶","group":"半成品","uom":"片","disabled":false}),
            serde_json::json!({"code":"RM-A","name":"凝胶","group":"原材料","uom":"kg","has_batch":true,"shelf_life_days":365,"disabled":false}),
            serde_json::json!({"code":"RM-B","name":"离型膜","group":"原材料","uom":"米","disabled":false}),
            serde_json::json!({"code":"BOX","name":"纸盒","group":"包材","uom":"PCS","disabled":false}),
        ]);
        raw.insert("warehouses".into(), vec![
            serde_json::json!({"name":"所有仓库","is_group":true,"disabled":false}),
            serde_json::json!({"name":"原材料仓","is_group":false,"disabled":false}),
            serde_json::json!({"name":"包材仓","is_group":false,"disabled":false}),
            serde_json::json!({"name":"在制仓","is_group":false,"disabled":false}),
            serde_json::json!({"name":"成品仓","is_group":false,"disabled":false}),
        ]);
        for t in ["batches", "boms", "notices", "work_orders", "stock_entries", "ledger",
                  "templates", "equipment"] {
            raw.insert(t.into(), Vec::new());
        }
        raw.insert("customers".into(), vec![
            serde_json::json!({"id":"CUS-1","name":"客户甲","disabled":false}),
            serde_json::json!({"id":"CUS-2","name":"测试客户","disabled":false}),
            serde_json::json!({"id":"CUS-3","name":"客户乙","disabled":false}),
            serde_json::json!({"id":"CUS-4","name":"客户丙","disabled":false}),
            serde_json::json!({"id":"CUS-5","name":"客户丁","disabled":false}),
            serde_json::json!({"id":"CUS-9","name":"客户辛","disabled":false}),
            serde_json::json!({"id":"CUS-8","name":"客户庚","disabled":false}),
            serde_json::json!({"id":"CUS-7","name":"客户己","disabled":false}),
            serde_json::json!({"id":"CUS-6","name":"客户戊","disabled":false}),
        ]);
        raw.insert("people".into(), vec![
            serde_json::json!({"id":"P-1","name":"王虎","disabled":false}),
            serde_json::json!({"id":"P-2","name":"彭雪","disabled":false}),
            serde_json::json!({"id":"P-3","name":"审甲","disabled":false}),
            serde_json::json!({"id":"P-4","name":"制乙","disabled":false}),
        ]);
        (raw, serde_json::Map::new())
    }
    fn nl(code: &str, qty: f64) -> NoticeLineInput {
        NoticeLineInput { item_code: code.into(), qty, due_date: "2027-01-10".into(),
            ..Default::default() }
    }
    fn ni(customer: &str, lines: Vec<NoticeLineInput>) -> NoticeInput {
        NoticeInput { customer: customer.into(), salesman: "王虎".into(),
            maker: "彭雪".into(), shipping: "快递".into(), freight: "我司承担".into(),
            payment: vec!["货到付款".into()], lines, ..Default::default() }
    }
    fn wo_of(raw: &HashMap<String, Vec<Value>>, id: &str) -> Value {
        find_in(raw, "work_orders", "id", id).unwrap().clone()
    }
    fn wo_item(raw: &HashMap<String, Vec<Value>>, wo_id: &str, code: &str) -> Value {
        wo_items_of(&wo_of(raw, wo_id)).into_iter()
            .find(|v| s(v, "item_code") == code).unwrap()
    }

    #[test]
    fn wo_flow() {
        // 签名 data URI 解码（SVG/PNG，纸面审核/制表调用）
        let (fmt, bytes) = decode_signature(
            "data:image/svg+xml;base64,PHN2Zz48L3N2Zz4=").unwrap();
        assert_eq!(fmt, gpui::ImageFormat::Svg);
        assert_eq!(bytes, b"<svg></svg>");
        assert!(decode_signature("").is_none());
        assert!(decode_signature("data:image/png;base64,@@@").is_none());

        let (mut raw, mut counters) = wo_synth();
        // BOM：FG = SEMI 1（在制仓）+ RM-A 2 + BOX 1/25；SEMI = RM-B 3
        let semi_bom = save_bom(&mut raw, None, None,
            &bi("SEMI", "", true, vec![bl("RM-B", 3.0, 0.0, "原材料仓", "")])).unwrap();
        finalize_bom(&mut raw, &semi_bom).unwrap();
        let fg_bom = save_bom(&mut raw, None, None, &bi("FG", "客户甲", true, vec![
            bl("SEMI", 1.0, 0.0, "在制仓", ""),
            bl("RM-A", 2.0, 0.0, "原材料仓", ""),
            bl("BOX", 0.04, 0.0, "包材仓", "一盒装25PCS"),
        ])).unwrap();
        finalize_bom(&mut raw, &fg_bom).unwrap();
        // 期初库存：RM-A 三批（近效期/远效期/过期）、BOX、SEMI（在制仓）、RM-B
        let mut near = line("RM-A", 100.0, "", "原材料仓", "NEAR");
        near.expiry_date = "2027-06-01".into();
        let mut far = line("RM-A", 150.0, "", "原材料仓", "FAR");
        far.expiry_date = "2028-06-01".into();
        let mut exp = line("RM-A", 50.0, "", "原材料仓", "EXPIRED");
        exp.expiry_date = "2020-01-01".into();
        create_stock_entry(&mut raw, &mut counters, "Material Receipt", "期初", &[
            near, far, exp,
            line("BOX", 20.0, "", "包材仓", ""),
            line("SEMI", 150.0, "", "在制仓", ""),
            line("RM-B", 500.0, "", "原材料仓", ""),
        ]).unwrap();

        // 通知单校验：客户空/产品不存在/数量 0
        assert!(save_notice(&mut raw, &mut counters, None,
            &ni("", vec![nl("FG", 1.0)])).is_err());
        assert!(save_notice(&mut raw, &mut counters, None,
            &ni("客户甲", vec![nl("NOPE", 1.0)])).unwrap_err().contains("不在物料主数据"));
        assert!(save_notice(&mut raw, &mut counters, None,
            &ni("客户甲", vec![nl("FG", 0.0)])).is_err());
        assert!(rows_of(&raw, "notices").is_empty(), "校验失败不落半单");

        // 新建通知单：单号空自动 QDW+日期+序号，订单号空等于通知单号
        let mut line1 = nl("FG", 100.0);
        line1.spec_desc = "261*170mm".into();
        line1.gel_spec = "低电阻凝胶".into();
        line1.substrate = "白色泡棉".into();
        line1.remark = "1片/铝箔袋".into();
        let nid = save_notice(&mut raw, &mut counters, None,
            &ni("客户甲", vec![line1, nl("FG2", 10.0)])).unwrap();
        assert!(nid.starts_with(&format!("QDW{}", today_str().replace('-', ""))), "{nid}");
        assert_eq!(nid.len(), 3 + 8 + 6);
        let n = find_in(&raw, "notices", "id", &nid).unwrap().clone();
        assert_eq!(s(&n, "order_no"), nid, "订单号空等于通知单号");
        assert_eq!(s(&notice_lines_of(&n)[0], "uom"), "片", "单位带出");
        assert_eq!(notice_status(&raw, &n), "待生产");
        // 单号重复拦截
        let mut dup = ni("客户甲", vec![nl("FG", 1.0)]);
        dup.id = nid.clone();
        assert!(save_notice(&mut raw, &mut counters, None, &dup)
            .unwrap_err().contains("已存在"));

        // 逐行生成工单：FG 按默认 BOM 直接子件；FG2 无 BOM 自动不引用
        let created = generate_notice_wos(&mut raw, &mut counters, &nid, &[],
            "原材料仓", "在制仓", "成品仓", false, false).unwrap();
        assert_eq!(created.len(), 2);
        let (wo1, wo2) = (created[0].clone(), created[1].clone());
        let w1 = wo_of(&raw, &wo1);
        assert_eq!(s(&w1, "bom_id"), fg_bom);
        assert_eq!(s(&w1, "notice_id"), nid);
        assert_eq!(s(&w1, "status"), "Not Started");
        assert_eq!(fnum(&wo_item(&raw, &wo1, "SEMI"), "required_qty"), 100.0);
        assert_eq!(s(&wo_item(&raw, &wo1, "SEMI"), "source_warehouse"), "在制仓");
        assert_eq!(fnum(&wo_item(&raw, &wo1, "RM-A"), "required_qty"), 200.0);
        assert_eq!(fnum(&wo_item(&raw, &wo1, "BOX"), "required_qty"), 4.0);
        let w2 = wo_of(&raw, &wo2);
        assert!(fbool(&w2, "no_bom") && wo_items_of(&w2).is_empty(), "无 BOM 工单需求为空");
        let n = find_in(&raw, "notices", "id", &nid).unwrap().clone();
        assert_eq!(s(&notice_lines_of(&n)[0], "work_order_id"), wo1);
        assert_eq!(notice_status(&raw, &n), "生产中");
        // 重复生成拦截
        assert!(generate_notice_wos(&mut raw, &mut counters, &nid, &[],
            "原材料仓", "在制仓", "成品仓", false, false).is_err());

        // 已生成工单通知单删拦截；编辑锁定行产品/数量，删锁定行拦截
        assert!(delete_notice(&mut raw, &nid).unwrap_err().contains("不能删除通知单"));
        let mut edited = ni("客户甲", vec![nl("FG2", 999.0), nl("FG2", 10.0)]);
        edited.order_no = "合同-001".into();
        save_notice(&mut raw, &mut counters, Some(&nid), &edited).unwrap();
        let n = find_in(&raw, "notices", "id", &nid).unwrap().clone();
        assert_eq!(s(&notice_lines_of(&n)[0], "item_code"), "FG", "锁定行产品不变");
        assert_eq!(fnum(&notice_lines_of(&n)[0], "qty"), 100.0, "锁定行数量不变");
        assert_eq!(s(&notice_lines_of(&n)[0], "work_order_id"), wo1, "工单关联保留");
        assert_eq!(s(&n, "order_no"), "合同-001");
        assert!(save_notice(&mut raw, &mut counters, Some(&nid),
            &ni("客户甲", vec![nl("FG", 100.0)])).is_err(), "删锁定行拦截");

        // 部分领料：RM-A 120（FEFO NEAR 100 + FAR 20，过期批不动）、BOX 4、SEMI 100（已在在制仓）
        let items = wo_items_of(&wo_of(&raw, &wo1));
        let idx_of = |code: &str| items.iter().position(|v| s(v, "item_code") == code).unwrap();
        let se_id = transfer_material(&mut raw, &mut counters, &wo1, &[
            (idx_of("RM-A"), 120.0), (idx_of("BOX"), 4.0), (idx_of("SEMI"), 100.0),
        ]).unwrap();
        let se = find_in(&raw, "stock_entries", "id", &se_id).unwrap().clone();
        assert_eq!(s(&se, "purpose"), "Material Transfer for Manufacture");
        assert_eq!(s(&se, "work_order_id"), wo1);
        assert_eq!(bin_qty(&raw, "RM-A", "原材料仓", "NEAR"), 0.0);
        assert_eq!(bin_qty(&raw, "RM-A", "原材料仓", "FAR"), 130.0);
        assert_eq!(bin_qty(&raw, "RM-A", "原材料仓", "EXPIRED"), 50.0, "过期批不领");
        assert_eq!(bin_qty(&raw, "RM-A", "在制仓", "NEAR"), 100.0);
        assert_eq!(bin_qty(&raw, "RM-A", "在制仓", "FAR"), 20.0);
        assert_eq!(bin_qty(&raw, "BOX", "在制仓", ""), 4.0);
        assert_eq!(bin_qty(&raw, "SEMI", "在制仓", ""), 150.0, "已在在制仓不走台账");
        assert_eq!(fnum(&wo_item(&raw, &wo1, "RM-A"), "transferred_qty"), 120.0);
        assert_eq!(s(&wo_of(&raw, &wo1), "status"), "In Process");
        // 超领拦截
        assert!(transfer_material(&mut raw, &mut counters, &wo1,
            &[(idx_of("RM-A"), 81.0)]).unwrap_err().contains("超过未领需求"));
        // 工单领料单不可直接冲销
        assert!(reverse_stock_entry(&mut raw, &mut counters, &se_id)
            .unwrap_err().contains("工单单据"));

        // 分批完工 40：消耗 SEMI 40 / RM-A 80 / BOX 1.6，成品入成品仓自动批次
        let fin1 = finish_work_order(&mut raw, &mut counters, &wo1, 40.0, "", "").unwrap();
        let se = find_in(&raw, "stock_entries", "id", &fin1).unwrap().clone();
        assert_eq!(s(&se, "purpose"), "Manufacture");
        assert_eq!(s(&se, "work_order_id"), wo1);
        assert_eq!(fnum(&wo_of(&raw, &wo1), "produced_qty"), 40.0);
        assert_eq!(s(&wo_of(&raw, &wo1), "status"), "In Process");
        assert_eq!(bin_qty(&raw, "SEMI", "在制仓", ""), 110.0);
        assert_eq!(bin_qty(&raw, "RM-A", "在制仓", "NEAR"), 20.0, "FEFO 先耗近效期");
        assert_eq!(bin_qty(&raw, "BOX", "在制仓", ""), 2.4);
        let fg_bins: f64 = compute_bins(&raw).iter()
            .filter(|((c, w, _), _)| c == "FG" && w == "成品仓")
            .map(|(_, (q, _, _))| *q).sum();
        assert_eq!(fg_bins, 40.0);
        // 超额完工拦截（剩余 60，完工 61）
        assert!(finish_work_order(&mut raw, &mut counters, &wo1, 61.0, "", "")
            .unwrap_err().contains("超过工单剩余"));
        // 未领足不能完工剩余 60（RM-A 累计需耗 200，已领 120）
        assert!(finish_work_order(&mut raw, &mut counters, &wo1, 60.0, "", "")
            .unwrap_err().contains("请先领料"));
        // 补领 RM-A 80（FAR），完工 60 结单
        transfer_material(&mut raw, &mut counters, &wo1,
            &[(idx_of("RM-A"), 80.0)]).unwrap();
        assert_eq!(bin_qty(&raw, "RM-A", "原材料仓", "FAR"), 50.0);
        finish_work_order(&mut raw, &mut counters, &wo1, 60.0, "FG-LOT-1", "").unwrap();
        assert_eq!(s(&wo_of(&raw, &wo1), "status"), "Completed");
        assert_eq!(fnum(&wo_item(&raw, &wo1, "RM-A"), "consumed_qty"), 200.0);
        assert_eq!(bin_qty(&raw, "RM-A", "在制仓", "NEAR"), 0.0);
        assert_eq!(bin_qty(&raw, "RM-A", "在制仓", "FAR"), 0.0);
        assert_eq!(bin_qty(&raw, "BOX", "在制仓", ""), 0.0);
        assert_eq!(bin_qty(&raw, "FG", "成品仓", "FG-LOT-1"), 60.0);
        // 已完成不能取消/删除/再领料/再完工
        assert!(cancel_work_order(&mut raw, &mut counters, &wo1).is_err());
        assert!(delete_work_order(&mut raw, &wo1).unwrap_err().contains("只有未开工"));
        assert!(transfer_material(&mut raw, &mut counters, &wo1,
            &[(idx_of("RM-A"), 1.0)]).is_err());
        assert!(finish_work_order(&mut raw, &mut counters, &wo1, 1.0, "", "").is_err());

        // 无 BOM 工单：手工加需求 → 领料 → 分批完工 → 已完工不能取消只能关闭 → 关闭退料
        add_wo_item(&mut raw, &wo2, "RM-B", 20.0, "原材料仓").unwrap();
        assert!(add_wo_item(&mut raw, &wo2, "RM-B", 0.0, "").is_err());
        transfer_material(&mut raw, &mut counters, &wo2, &[(0, 20.0)]).unwrap();
        assert_eq!(bin_qty(&raw, "RM-B", "在制仓", ""), 20.0);
        finish_work_order(&mut raw, &mut counters, &wo2, 5.0, "", "").unwrap();
        assert_eq!(bin_qty(&raw, "RM-B", "在制仓", ""), 10.0, "完工一半耗一半");
        assert!(cancel_work_order(&mut raw, &mut counters, &wo2)
            .unwrap_err().contains("不能取消"));
        close_work_order(&mut raw, &mut counters, &wo2).unwrap();
        assert_eq!(s(&wo_of(&raw, &wo2), "status"), "Closed");
        assert_eq!(bin_qty(&raw, "RM-B", "在制仓", ""), 0.0, "关闭退料回源仓");
        assert_eq!(bin_qty(&raw, "RM-B", "原材料仓", ""), 490.0);
        assert!(rows_of(&raw, "stock_entries").iter().any(|e|
            s(e, "purpose") == "Material Return" && s(e, "work_order_id") == wo2
            && s(e, "remarks").contains("关闭退料")));
        let n = find_in(&raw, "notices", "id", &nid).unwrap().clone();
        assert_eq!(notice_status(&raw, &n), "已完成");

        // 多级展开生成 + 取消退料：FG 10 展开 SEMI→RM-B 30，RM-A 20，BOX 0.4
        let nid2 = save_notice(&mut raw, &mut counters, None,
            &ni("客户乙", vec![nl("FG", 10.0)])).unwrap();
        let wo3 = generate_notice_wos(&mut raw, &mut counters, &nid2,
            &[(0, String::new())], "原材料仓", "在制仓", "成品仓", true, false)
            .unwrap()[0].clone();
        assert!(wo_items_of(&wo_of(&raw, &wo3)).iter()
            .all(|v| s(v, "item_code") != "SEMI"), "多级展开半成品不再出现");
        assert_eq!(fnum(&wo_item(&raw, &wo3, "RM-B"), "required_qty"), 30.0);
        assert_eq!(fnum(&wo_item(&raw, &wo3, "RM-A"), "required_qty"), 20.0);
        let items3 = wo_items_of(&wo_of(&raw, &wo3));
        let lines3: Vec<(usize, f64)> = items3.iter().enumerate()
            .map(|(i, v)| (i, fnum(v, "required_qty"))).collect();
        transfer_material(&mut raw, &mut counters, &wo3, &lines3).unwrap();
        assert_eq!(bin_qty(&raw, "RM-A", "在制仓", "FAR"), 20.0);
        cancel_work_order(&mut raw, &mut counters, &wo3).unwrap();
        assert_eq!(s(&wo_of(&raw, &wo3), "status"), "Cancelled");
        assert_eq!(bin_qty(&raw, "RM-A", "在制仓", "FAR"), 0.0, "取消退料回源仓");
        assert_eq!(bin_qty(&raw, "RM-A", "原材料仓", "FAR"), 50.0);
        assert_eq!(bin_qty(&raw, "RM-B", "原材料仓", ""), 490.0);
        assert!(rows_of(&raw, "stock_entries").iter().any(|e|
            s(e, "purpose") == "Material Return" && s(e, "work_order_id") == wo3
            && s(e, "remarks").contains("取消退料")));
        // 工单已取消后通知单可删（Go 口径）
        delete_notice(&mut raw, &nid2).unwrap();
        assert!(find_in(&raw, "notices", "id", &nid2).is_none());

        // 直接消耗源仓：不领料、完工扣源仓；领料拦截
        let nid3 = save_notice(&mut raw, &mut counters, None,
            &ni("客户丙", vec![nl("FG", 10.0)])).unwrap();
        let wo4 = generate_notice_wos(&mut raw, &mut counters, &nid3,
            &[(0, fg_bom.clone())], "原材料仓", "在制仓", "成品仓", false, true)
            .unwrap()[0].clone();
        assert_eq!(s(&wo_of(&raw, &wo4), "bom_id"), fg_bom, "所选 BOM");
        assert!(fbool(&wo_of(&raw, &wo4), "skip_transfer"));
        assert!(transfer_material(&mut raw, &mut counters, &wo4, &[(0, 1.0)])
            .unwrap_err().contains("直接消耗"));
        finish_work_order(&mut raw, &mut counters, &wo4, 10.0, "FG-LOT-2", "").unwrap();
        assert_eq!(s(&wo_of(&raw, &wo4), "status"), "Completed");
        assert_eq!(bin_qty(&raw, "RM-A", "原材料仓", "FAR"), 30.0, "直接扣源仓 20");
        assert_eq!(bin_qty(&raw, "SEMI", "在制仓", ""), 40.0, "SEMI 源仓即在制仓扣 10");
        assert_eq!(bin_qty(&raw, "FG", "成品仓", "FG-LOT-2"), 10.0);

        // 不引用 BOM 且不加物料直接完工；未开工可删、删后可重新生成
        let nid4 = save_notice(&mut raw, &mut counters, None,
            &ni("客户丁", vec![nl("FG", 3.0)])).unwrap();
        let wo5 = generate_notice_wos(&mut raw, &mut counters, &nid4,
            &[(0, "NONE".into())], "原材料仓", "在制仓", "成品仓", false, false)
            .unwrap()[0].clone();
        assert!(fbool(&wo_of(&raw, &wo5), "no_bom"));
        delete_work_order(&mut raw, &wo5).unwrap();
        let wo6 = generate_notice_wos(&mut raw, &mut counters, &nid4,
            &[(0, "NONE".into())], "原材料仓", "在制仓", "成品仓", false, false)
            .unwrap()[0].clone();
        finish_work_order(&mut raw, &mut counters, &wo6, 3.0, "FG-LOT-3", "").unwrap();
        assert_eq!(s(&wo_of(&raw, &wo6), "status"), "Completed");
        assert_eq!(bin_qty(&raw, "FG", "成品仓", "FG-LOT-3"), 3.0);

        // 过期拦截领料：RM-A 可用 FAR 30（过期 50 不算），需求 100 领料整单拒绝
        let nid5 = save_notice(&mut raw, &mut counters, None,
            &ni("客户戊", vec![nl("FG2", 1.0)])).unwrap();
        let wo7 = generate_notice_wos(&mut raw, &mut counters, &nid5,
            &[(0, String::new())], "原材料仓", "在制仓", "成品仓", false, false)
            .unwrap()[0].clone();
        add_wo_item(&mut raw, &wo7, "RM-A", 100.0, "原材料仓").unwrap();
        let ledger_len = raw["ledger"].len();
        let err = transfer_material(&mut raw, &mut counters, &wo7, &[(0, 100.0)])
            .unwrap_err();
        assert!(err.contains("库存不足") && err.contains("过期"), "{err}");
        assert_eq!(raw["ledger"].len(), ledger_len, "领料失败不落半单");
        assert_eq!(fnum(&wo_item(&raw, &wo7, "RM-A"), "transferred_qty"), 0.0);

        // 台账对账：台账和 = 结存、最后 qty_after = 结存、无负库存、工单单据类型齐全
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
        for purpose in ["Material Transfer for Manufacture", "Manufacture", "Material Return"] {
            assert!(rows_of(&raw, "ledger").iter().any(|e| s(e, "purpose") == purpose
                && !s(e, "work_order_id").is_empty()), "台账缺 {purpose}");
        }
    }

    #[test]
    fn standalone_wo_flow() {
        // 独立新建工单（不经生产通知单）+ 纸面 mm 几何 + 种子引导文案
        let (mut raw, mut counters) = wo_synth();
        let fg_bom = save_bom(&mut raw, None, None, &bi("FG", "", true, vec![
            bl("RM-A", 2.0, 0.0, "原材料仓", ""),
            bl("BOX", 0.04, 0.0, "包材仓", ""),
        ])).unwrap();
        finalize_bom(&mut raw, &fg_bom).unwrap();
        // 升版 v2（非默认）：可选指定版本
        let fg_bom2 = save_bom(&mut raw, None, Some(&fg_bom),
            &bi("FG", "", false, vec![bl("RM-A", 3.0, 0.0, "原材料仓", "")])).unwrap();
        create_stock_entry(&mut raw, &mut counters, "Material Receipt", "期初", &[
            line("RM-A", 500.0, "", "原材料仓", ""),
            line("BOX", 50.0, "", "包材仓", ""),
            line("RM-B", 100.0, "", "原材料仓", ""),
        ]).unwrap();
        let base = WoCreateInput {
            source_warehouse: "原材料仓".into(), wip_warehouse: "在制仓".into(),
            fg_warehouse: "成品仓".into(), planned_start: today_str(),
            ..Default::default()
        };
        // 1) 默认 BOM + 手工追加需求行：无通知单关联，领料→完工走现有流程
        let wo1 = create_standalone_work_order(&mut raw, &mut counters,
            &WoCreateInput { production_item: "FG".into(), qty: 10.0,
                description: "独立工单".into(), ..base.clone() },
            &[("RM-B".into(), 5.0, "原材料仓".into())]).unwrap();
        let w1 = wo_of(&raw, &wo1);
        assert_eq!(s(&w1, "bom_id"), fg_bom, "默认 BOM");
        assert!(s(&w1, "notice_id").is_empty(), "不经生产通知单");
        assert_eq!(fnum(&wo_item(&raw, &wo1, "RM-A"), "required_qty"), 20.0);
        assert_eq!(fnum(&wo_item(&raw, &wo1, "RM-B"), "required_qty"), 5.0,
            "手工追加需求行");
        // 超领拦截
        let items = wo_items_of(&w1);
        let idx_rmb = items.iter().position(|v| s(v, "item_code") == "RM-B").unwrap();
        assert!(transfer_material(&mut raw, &mut counters, &wo1,
            &[(idx_rmb, 6.0)]).unwrap_err().contains("超过未领需求"));
        let lines: Vec<(usize, f64)> = items.iter().enumerate()
            .map(|(i, v)| (i, fnum(v, "required_qty"))).collect();
        transfer_material(&mut raw, &mut counters, &wo1, &lines).unwrap();
        // 超额完工拦截（工单 10，完工 11）
        assert!(finish_work_order(&mut raw, &mut counters, &wo1, 11.0, "", "")
            .unwrap_err().contains("超过工单剩余"));
        finish_work_order(&mut raw, &mut counters, &wo1, 10.0, "FG-SA-1", "").unwrap();
        assert_eq!(s(&wo_of(&raw, &wo1), "status"), "Completed");
        assert_eq!(bin_qty(&raw, "FG", "成品仓", "FG-SA-1"), 10.0);
        assert_eq!(bin_qty(&raw, "RM-B", "在制仓", ""), 0.0, "手工需求已消耗");

        // 2) 指定 BOM 版本 v2
        let wo2 = create_standalone_work_order(&mut raw, &mut counters,
            &WoCreateInput { production_item: "FG".into(), qty: 2.0,
                bom_id: fg_bom2.clone(), ..base.clone() }, &[]).unwrap();
        assert_eq!(s(&wo_of(&raw, &wo2), "bom_id"), fg_bom2, "所选 BOM 版本");
        assert_eq!(fnum(&wo_item(&raw, &wo2, "RM-A"), "required_qty"), 6.0);
        delete_work_order(&mut raw, &wo2).unwrap();

        // 3) 无 BOM 产品：默认选择报错提示不引用；不引用+手工需求→领料完工
        assert!(create_standalone_work_order(&mut raw, &mut counters,
            &WoCreateInput { production_item: "FG2".into(), qty: 4.0,
                ..base.clone() }, &[])
            .unwrap_err().contains("不引用 BOM"));
        let wo3 = create_standalone_work_order(&mut raw, &mut counters,
            &WoCreateInput { production_item: "FG2".into(), qty: 4.0,
                no_bom: true, ..base.clone() },
            &[("RM-B".into(), 8.0, String::new())]).unwrap();
        assert!(fbool(&wo_of(&raw, &wo3), "no_bom"));
        assert_eq!(s(&wo_item(&raw, &wo3, "RM-B"), "source_warehouse"),
            "原材料仓", "手工行源仓库空=工单源仓库");
        transfer_material(&mut raw, &mut counters, &wo3, &[(0, 8.0)]).unwrap();
        finish_work_order(&mut raw, &mut counters, &wo3, 4.0, "FG2-SA-1", "").unwrap();
        assert_eq!(s(&wo_of(&raw, &wo3), "status"), "Completed");

        // 4) 不引用 BOM 且不加物料直接完工
        let wo4 = create_standalone_work_order(&mut raw, &mut counters,
            &WoCreateInput { production_item: "FG2".into(), qty: 3.0,
                no_bom: true, ..base.clone() }, &[]).unwrap();
        assert!(wo_items_of(&wo_of(&raw, &wo4)).is_empty());
        finish_work_order(&mut raw, &mut counters, &wo4, 3.0, "FG2-SA-2", "").unwrap();
        assert_eq!(bin_qty(&raw, "FG2", "成品仓", "FG2-SA-2"), 3.0);

        // 5) 手工行校验失败整单回滚（物料不存在/数量 0/仓库不可用/产品不存在/数量 0）
        let wo_count = rows_of(&raw, "work_orders").len();
        for manual in [
            vec![("NOPE".to_string(), 1.0, String::new())],
            vec![("RM-B".to_string(), 0.0, String::new())],
            vec![("RM-B".to_string(), 1.0, "不存在仓".to_string())],
        ] {
            assert!(create_standalone_work_order(&mut raw, &mut counters,
                &WoCreateInput { production_item: "FG2".into(), qty: 1.0,
                    no_bom: true, ..base.clone() }, &manual).is_err());
        }
        assert!(create_standalone_work_order(&mut raw, &mut counters,
            &WoCreateInput { production_item: "NOPE".into(), qty: 1.0,
                no_bom: true, ..base.clone() }, &[]).is_err());
        assert!(create_standalone_work_order(&mut raw, &mut counters,
            &WoCreateInput { production_item: "FG2".into(), qty: 0.0,
                no_bom: true, ..base.clone() }, &[]).is_err());
        assert_eq!(rows_of(&raw, "work_orders").len(), wo_count,
            "校验失败不落半单");

        // 6) 纸面 mm 几何：A4横向 297×210mm、默认边距 5/5/5/10、100% 真比例
        let tpl = template_of(&raw, "bom");
        let g = paper_geom(&tpl, 1.0);
        assert_eq!((g.page_w_mm, g.page_h_mm), (297.0, 210.0));
        assert!((g.page_w() - 297.0 * MM_PX).abs() < 0.01);
        assert!((g.content_w_mm() - 287.0).abs() < 1e-9);
        let widths = g.col_widths(&[5.1, 14.4, 47.6, 9.6, 11.3, 12.0]);
        let total: f32 = widths.iter().sum();
        assert!((total - g.content_w()).abs() < 0.5, "列宽合计=内容区 {total}");
        assert!((widths[2] - g.mm(287.0 * 47.6 / 100.0)).abs() < 0.01,
            "名称列按 mm 比例");
        // 缩放档等比；列宽总和 <100 只占相应比例（同 PDF 口径）
        let g70 = paper_geom(&tpl, 0.7);
        assert!((g70.page_w() - g.page_w() * 0.7).abs() < 0.01);
        let half: f32 = g.col_widths(&[25.0, 25.0]).iter().sum();
        assert!((half - g.content_w() * 0.5).abs() < 0.5);
        // 针式页面 + 自定义边距
        let pin = serde_json::json!({"page_size": "针式190×140",
            "margin_left": 10, "margin_right": 10,
            "margin_top": 5, "margin_bottom": 5});
        let gp = paper_geom(&pin, 1.3);
        assert_eq!((gp.page_w_mm, gp.page_h_mm), (190.0, 140.0));
        assert!((gp.content_w_mm() - 170.0).abs() < 1e-9);
        assert!((gp.page_w() - 190.0 * MM_PX * 1.3).abs() < 0.01);

        // 7) 无种子引导：放种子到 exe 同目录/完整 zip/已有库不覆盖
        let guide = seed_missing_guidance(
            std::path::Path::new("qd_erp_seed.db"), true);
        assert!(guide.contains("exe 同目录") && guide.contains("完整")
            && guide.contains("不会被覆盖"), "{guide}");
    }

    #[test]
    fn wo_flow_db() {
        // QD_ERP_DB 指向种子库副本：通知单→生成工单→领料→分批完工落库后重读核对，
        // 之后 Go 版打开同一测试库应能读到通知单/工单/台账（见交付说明）。
        let data = load_data();
        assert!(data.error.is_empty(), "{}", data.error);
        let mut raw = data.raw.clone();
        let mut counters = data.counters.clone();
        for (code, name, group, uom) in [
            ("TEST-GPUI-WO-FG", "GPUI工单测试成品", "成品", "片"),
            ("TEST-GPUI-WO-RM", "GPUI工单测试原料", "原材料", "kg"),
        ] {
            raw.entry("items".into()).or_default().push(serde_json::json!({
                "code": code, "name": name, "group": group, "uom": uom,
                "has_batch": true, "shelf_life_days": 365, "disabled": false,
                "valuation_method": "Moving Average", "standard_rate": 0,
                "created_at": now_str(), "modified_at": now_str()
            }));
        }
        if find_in(&raw, "customers", "name", "测试客户").is_none() {
            raw.entry("customers".into()).or_default().push(serde_json::json!({
                "id":"TEST-GPUI-CUS","name":"测试客户","disabled":false}));
        }
        for name in ["王虎", "彭雪"] {
            if !rows_of(&raw, "people").iter().any(|v| s(v, "name") == name) {
                raw.entry("people".into()).or_default().push(serde_json::json!({
                    "id":format!("TEST-GPUI-{name}"),"name":name,"disabled":false}));
            }
        }
        let bom_id = save_bom(&mut raw, None, None,
            &bi("TEST-GPUI-WO-FG", "测试客户", true, vec![
                bl("TEST-GPUI-WO-RM", 2.0, 0.0, "原材料仓", ""),
            ])).unwrap();
        finalize_bom(&mut raw, &bom_id).unwrap();
        let mut receipt = line("TEST-GPUI-WO-RM", 100.0, "", "原材料仓", "TEST-GPUI-WO-LOT");
        receipt.expiry_date = "2030-01-01".into();
        create_stock_entry(&mut raw, &mut counters, "Material Receipt",
            "GPUI v0.6.0 测试入库", &[receipt]).unwrap();
        let nid = save_notice(&mut raw, &mut counters, None,
            &ni("测试客户", vec![nl("TEST-GPUI-WO-FG", 10.0)])).unwrap();
        let wo_id = generate_notice_wos(&mut raw, &mut counters, &nid, &[],
            "原材料仓", "在制仓", "成品仓", false, false).unwrap()[0].clone();
        transfer_material(&mut raw, &mut counters, &wo_id, &[(0, 20.0)]).unwrap();
        finish_work_order(&mut raw, &mut counters, &wo_id, 4.0,
            "TEST-GPUI-WO-FG-LOT", "").unwrap();
        save_data(&data, &raw, &counters).expect("save");
        let data2 = load_data();
        let n = find_in(&data2.raw, "notices", "id", &nid).unwrap().clone();
        assert_eq!(s(&notice_lines_of(&n)[0], "work_order_id"), wo_id);
        let w = wo_of(&data2.raw, &wo_id);
        assert_eq!(s(&w, "bom_id"), bom_id);
        assert_eq!(fnum(&w, "produced_qty"), 4.0);
        assert_eq!(s(&w, "status"), "In Process");
        assert_eq!(fnum(&wo_item(&data2.raw, &wo_id, "TEST-GPUI-WO-RM"),
            "transferred_qty"), 20.0);
        assert_eq!(fnum(&wo_item(&data2.raw, &wo_id, "TEST-GPUI-WO-RM"),
            "consumed_qty"), 8.0);
        assert_eq!(bin_qty(&data2.raw, "TEST-GPUI-WO-RM", "在制仓", "TEST-GPUI-WO-LOT"), 12.0);
        assert_eq!(bin_qty(&data2.raw, "TEST-GPUI-WO-FG", "成品仓", "TEST-GPUI-WO-FG-LOT"), 4.0);
        assert!(delete_notice(&mut data2.raw.clone(), &nid).is_err(),
            "已生成工单通知单删拦截（落库后）");
        let bak = db_path().parent().unwrap().join("backup")
            .join(format!("qd_erp_{}.db", today_str()));
        assert!(bak.exists(), "backup missing");
    }

    fn zip_entry(data: &[u8], name: &str) -> String {
        let mut i = 0usize;
        while i + 30 <= data.len() && &data[i..i + 4] == b"PK\x03\x04" {
            let size = u32::from_le_bytes(data[i + 18..i + 22].try_into().unwrap()) as usize;
            let nlen = u16::from_le_bytes(data[i + 26..i + 28].try_into().unwrap()) as usize;
            let elen = u16::from_le_bytes(data[i + 28..i + 30].try_into().unwrap()) as usize;
            let fname = String::from_utf8_lossy(&data[i + 30..i + 30 + nlen]).to_string();
            let start = i + 30 + nlen + elen;
            if fname == name {
                return String::from_utf8_lossy(&data[start..start + size]).to_string();
            }
            i = start + size;
        }
        panic!("zip entry {name} not found");
    }

    #[test]
    fn final_flow() {
        let (mut raw, mut counters) = wo_synth();
        raw.insert("templates".into(), default_templates());
        // BOM：BOX 1/25 分数用量 + SEMI 子件展开
        let sub_id = save_bom(&mut raw, None, None,
            &bi("SEMI", "", true, vec![bl("RM-A", 0.02, 0.0, "原材料仓", "")])).unwrap();
        finalize_bom(&mut raw, &sub_id).unwrap();
        let bom_id = save_bom(&mut raw, None, None,
            &bi("FG", "测试客户", true, vec![
                bl("BOX", 0.04, 0.0, "包材仓", "一盒装25PCS"),
                bl("SEMI", 1.0, 0.0, "在制仓", ""),
            ])).unwrap();
        finalize_bom(&mut raw, &bom_id).unwrap();
        let nid = save_notice(&mut raw, &mut counters, None,
            &ni("测试客户", vec![nl("FG", 200.0)])).unwrap();
        let notice = find_in(&raw, "notices", "id", &nid).unwrap().clone();
        let bom = bom_of(&raw, &bom_id);

        // 1) 模板编辑：改页面/边距/栏目/列宽，参数与版本锁定
        let mut work = template_of(&raw, "notice");
        {
            let o = work.as_object_mut().unwrap();
            o.insert("page_size".into(), Value::String("针式241二等分(241×140)".into()));
            o.insert("margin_left".into(), serde_json::json!(8));
            o.insert("margin_right".into(), serde_json::json!(8));
            o.insert("margin_top".into(), serde_json::json!(6));
            o.insert("margin_bottom".into(), serde_json::json!(6));
            o.insert("version".into(), Value::String("改版作弊".into()));
            let cols = o.get_mut("cols").unwrap().as_array_mut().unwrap();
            cols[0].as_object_mut().unwrap()
                .insert("field".into(), Value::String("custom".into()));
            cols[0].as_object_mut().unwrap()
                .insert("custom".into(), Value::String("作弊文字".into()));
            cols[2].as_object_mut().unwrap()
                .insert("header".into(), Value::String("产品名（改）".into()));
            cols[3].as_object_mut().unwrap()
                .insert("width".into(), serde_json::json!(90));
            let infos = o.get_mut("infos").unwrap().as_array_mut().unwrap();
            infos[0].as_object_mut().unwrap()
                .insert("label".into(), Value::String("客户（改）".into()));
            infos[0].as_object_mut().unwrap()
                .insert("field".into(), Value::String("custom".into()));
        }
        let saved = save_template(&mut raw, &work).unwrap();
        assert_eq!(s(&saved, "version"), "A/0", "表单版本锁定不显示不改");
        let cols = saved.get("cols").unwrap().as_array().unwrap();
        assert_eq!(s(&cols[0], "field"), "no", "参数锁定原始引用");
        assert!(s(&cols[0], "custom").is_empty(), "无自己填写");
        let width_sum: f64 = cols.iter().map(|c| fnum(c, "width")).sum();
        assert!(width_sum <= 100.01, "列宽不超内容区 sum={width_sum}");
        // 通知单 xlsx：针式横向宽高不转置、一页宽高、栏目同步、22/10 号
        let xlsx = build_notice_xlsx(&raw, &notice);
        assert_eq!(&xlsx[0..2], b"PK");
        let sheet = zip_entry(&xlsx, "xl/worksheets/sheet1.xml");
        assert!(sheet.contains("paperWidth=\"140mm\" paperHeight=\"241mm\""), "{sheet}");
        assert!(sheet.contains("orientation=\"landscape\""));
        assert!(sheet.contains("fitToWidth=\"1\" fitToHeight=\"1\""));
        assert!(sheet.contains("产品名（改）") && sheet.contains("客户（改）"));
        assert!(sheet.contains("文件确认部门") && sheet.contains("SZQD-F-069"));
        let styles = zip_entry(&xlsx, "xl/styles.xml");
        assert!(styles.contains("<sz val=\"22\"/>"));
        assert!(!styles.contains("<sz val=\"18\"/>") && !styles.contains("<sz val=\"8\"/>"),
                "通知单除抬头22外全10号: {styles}");
        // BOM 模板改针式190×140 后导出
        let mut bwork = template_of(&raw, "bom");
        bwork.as_object_mut().unwrap()
            .insert("page_size".into(), Value::String("针式190×140".into()));
        save_template(&mut raw, &bwork).unwrap();
        let bxlsx = build_bom_xlsx(&raw, &bom);
        let bsheet = zip_entry(&bxlsx, "xl/worksheets/sheet1.xml");
        assert!(bsheet.contains("paperWidth=\"140mm\" paperHeight=\"190mm\""), "{bsheet}");
        assert!(bsheet.contains("orientation=\"landscape\""));
        assert!(bsheet.contains("fitToWidth=\"1\" fitToHeight=\"0\""), "只缩宽一页备注不溢页");
        assert!(bsheet.contains("1/25"), "分数用量");
        assert!(bsheet.contains("2.1"), "子件序号");
        assert!(bsheet.contains("QP-032 FM060"), "页脚表单编号");
        let bstyles = zip_entry(&bxlsx, "xl/styles.xml");
        for sz in ["18", "8", "10"] {
            assert!(bstyles.contains(&format!("<sz val=\"{sz}\"/>")), "BOM {sz}号");
        }
        // PDF：页面尺寸按模板、字体嵌入（包根目录 harmony.ttf）
        let npdf = build_notice_pdf(&raw, &notice);
        assert_eq!(&npdf[0..4], b"%PDF");
        let npdf_text = String::from_utf8_lossy(&npdf).to_string();
        assert!(npdf_text.contains("/MediaBox [0 0 683.15 396.85]"), "241x140mm");
        assert!(npdf_text.contains("/FontFile2"), "鸿蒙字体嵌入");
        std::fs::write("/tmp/qd_v070_notice.pdf", &npdf).unwrap();
        let bpdf = build_bom_pdf(&raw, &bom);
        let bpdf_text = String::from_utf8_lossy(&bpdf).to_string();
        assert!(bpdf_text.contains("/MediaBox [0 0 538.58 396.85]"), "190x140mm");
        std::fs::write("/tmp/qd_v070_bom.pdf", &bpdf).unwrap();

        // 2) 期初导入：错批整批拒绝报行号，不落半单
        let ledger_before = rows_of(&raw, "ledger").len();
        let bad = "物料编码,仓库,批号,生产日期,到期日,数量\n\
                   RM-A,原材料仓,LOT-BAD,2026-12-01,2027-12-01,10\n\
                   NOPE,原材料仓,,2026-12-01,,5\n\
                   BOX,包材仓,,,,0\n";
        let err = import_opening_csv(&mut raw, &mut counters, bad).unwrap_err();
        assert!(err.contains("第3行") && err.contains("第4行"), "{err}");
        assert_eq!(rows_of(&raw, "ledger").len(), ledger_before, "错批不落台账");
        assert!(find_in(&raw, "batches", "id", "LOT-BAD").is_none(), "错批不建批次");
        // 好批：结存 + 冲销还原
        let good = "物料编码,仓库,批号,生产日期,到期日,数量\n\
                    RM-A,原材料仓,LOT-OPEN,2026-12-01,2027-12-01,50\n\
                    BOX,包材仓,,,,1000\n";
        let (rows_n, se_id) = import_opening_csv(&mut raw, &mut counters, good).unwrap();
        assert_eq!(rows_n, 2);
        assert_eq!(bin_qty(&raw, "RM-A", "原材料仓", "LOT-OPEN"), 50.0);
        assert_eq!(s(find_in(&raw, "batches", "id", "LOT-OPEN").unwrap(),
                      "expiry_date"), "2027-12-01");
        reverse_stock_entry(&mut raw, &mut counters, &se_id).unwrap();
        assert_eq!(bin_qty(&raw, "RM-A", "原材料仓", "LOT-OPEN"), 0.0);
        assert_eq!(bin_qty(&raw, "BOX", "包材仓", ""), 0.0);
        // 物料导入查重跳过 + CSV 导出无金额
        let (added, skipped) = import_items_csv(&mut raw,
            "物料编码,物料名称,物料组,单位,规格,最低库存,保质期天,启用批次\n\
             NEW-1,新物料,原材料,个,,10,365,是\nFG,重复成品,成品,片,,0,0,否\n").unwrap();
        assert_eq!((added, skipped), (1, 1));
        for kind in ["items.csv", "bin.csv", "ledger.csv", "work-orders.csv"] {
            let csv = export_csv(&raw, kind);
            assert!(csv.starts_with('\u{feff}'), "{kind} BOM");
            for bad_word in ["金额", "单价", "标准价", "valuation"] {
                assert!(!csv.contains(bad_word), "{kind} 无金额列含 {bad_word}");
            }
        }
        assert!(export_csv(&raw, "bin.csv").contains("预留数量"));

        // 3) 备份无哈希 / 恢复 / 清空 / 预置补齐
        raw.entry("people".into()).or_default().push(serde_json::json!({
            "id": "PER-9001", "name": "测试员", "password_hash": "salt:deadbeefhash"}));
        let backup = backup_json(&raw, &counters, "东莞市荃鼎医疗用品有限公司");
        assert!(!backup.contains("deadbeefhash") && !backup.contains("password_hash"),
                "备份不含密码哈希");
        let (raw2, _c2, company2) = restore_backup(&backup).unwrap();
        assert_eq!(rows_of(&raw2, "items").len(), rows_of(&raw, "items").len());
        assert_eq!(company2, "东莞市荃鼎医疗用品有限公司");
        assert!(restore_backup("{\"foo\":1}").is_err());
        assert!(restore_backup("not json").is_err());
        let mut seed: HashMap<String, Vec<Value>> = HashMap::new();
        seed.insert("items".into(), vec![
            serde_json::json!({"code":"SEED-1","name":"种子物料","group":"原材料","category":"类","uom":"个"}),
            serde_json::json!({"code":"FG","name":"不覆盖","group":"成品","uom":"片"}),
        ]);
        seed.insert("people".into(), vec![
            serde_json::json!({"name":"测试员","signature":"data:image/svg+xml;base64,AAA"}),
            serde_json::json!({"name":"签名员","signature":"data:image/svg+xml;base64,BBB"}),
        ]);
        seed.insert("equipment".into(), vec![
            serde_json::json!({"id":"EQP-0001","code":"QDSC-001","name":"种子设备",
                               "kind":"生产设备","status":"在用"}),
        ]);
        // FG 停用后补齐不复活
        if let Some(fg) = raw.get_mut("items").unwrap()
            .iter_mut().find(|v| s(v, "code") == "FG") {
            fg.as_object_mut().unwrap().insert("disabled".into(), Value::Bool(true));
        }
        assert!(merge_seed(&mut raw, &mut counters, &seed));
        assert!(find_in(&raw, "items", "code", "SEED-1").is_some());
        let fg = find_in(&raw, "items", "code", "FG").unwrap();
        assert!(fbool(fg, "disabled") && s(fg, "name") == "成品电极", "已有不覆盖停用不删");
        assert!(!s(find_in(&raw, "people", "name", "测试员").unwrap(),
                   "signature").is_empty(), "签名空补签名");
        assert!(find_in(&raw, "people", "name", "签名员").is_some(), "签名人员缺失新建");
        assert_eq!(rows_of(&raw, "equipment").len(), 1, "设备空恢复");
        let (cleared, _cc) = cleared_state(&raw, Some(&seed));
        assert_eq!(rows_of(&cleared, "warehouses").len(), 6, "清空保留默认仓库");
        assert_eq!(rows_of(&cleared, "templates").len(), 4);
        assert_eq!(rows_of(&cleared, "equipment").len(), 1);
        assert!(rows_of(&cleared, "items").is_empty());

        // 4) 仪表台预警（固定 today）
        let mut araw: HashMap<String, Vec<Value>> = HashMap::new();
        araw.insert("items".into(), vec![
            serde_json::json!({"code":"LOW","name":"低库存料","uom":"个","min_stock":100,"disabled":false}),
            serde_json::json!({"code":"EXP","name":"临期料","uom":"个","disabled":false}),
        ]);
        araw.insert("batches".into(), vec![
            serde_json::json!({"id":"B-SOON","item_code":"EXP","expiry_date":"2027-01-15"}),
            serde_json::json!({"id":"B-OLD","item_code":"EXP","expiry_date":"2026-12-01"}),
            serde_json::json!({"id":"B-FAR","item_code":"EXP","expiry_date":"2027-03-01"}),
        ]);
        araw.insert("ledger".into(), vec![
            serde_json::json!({"item_code":"LOW","warehouse":"原材料仓","batch_no":"","actual_qty":10}),
            serde_json::json!({"item_code":"EXP","warehouse":"原材料仓","batch_no":"B-SOON","actual_qty":5}),
            serde_json::json!({"item_code":"EXP","warehouse":"原材料仓","batch_no":"B-OLD","actual_qty":3}),
            serde_json::json!({"item_code":"EXP","warehouse":"原材料仓","batch_no":"B-FAR","actual_qty":7}),
        ]);
        araw.insert("equipment".into(), vec![
            serde_json::json!({"code":"E1","name":"电子秤","status":"在用","next_calibration":"2027-01-20"}),
            serde_json::json!({"code":"E2","name":"模切机","status":"在用","next_maint":"2026-12-01"}),
            serde_json::json!({"code":"E3","name":"报废机","status":"报废","next_maint":"2026-12-01"}),
        ]);
        araw.insert("work_orders".into(), vec![
            serde_json::json!({"id":"WO1","status":"Not Started","items":[]}),
            serde_json::json!({"id":"WO2","status":"In Process","items":[]}),
            serde_json::json!({"id":"WO3","status":"Completed","items":[]}),
        ]);
        let alerts = dashboard_alerts(&araw, "2026-12-31");
        assert_eq!(alerts.low.len(), 1);
        assert_eq!(alerts.expiring.len(), 3, "90天内临期+过期（同Go版）");
        assert!(alerts.expiring.iter().any(|e| e.2 == "B-OLD" && e.6));
        assert!(alerts.expiring.iter().any(|e| e.2 == "B-SOON" && !e.6));
        assert_eq!(alerts.equip.len(), 2, "校准临期+保养过期，报废除外");
        assert_eq!((alerts.wo_not_started, alerts.wo_in_process,
                    alerts.wo_completed), (1, 1, 1));
    }

    #[test]
    fn final_flow_db() {
        // QD_ERP_DB 指向种子库副本：模板改页面 + 期初导入落库后重读，
        // 之后 Go 版打开同一测试库应能读到模板/单据/台账（见交付说明）。
        let data = load_data();
        assert!(data.error.is_empty(), "{}", data.error);
        let mut raw = data.raw.clone();
        let mut counters = data.counters.clone();
        let mut work = template_of(&raw, "notice");
        work.as_object_mut().unwrap().insert(
            "page_size".into(), Value::String("针式241二等分(241×140)".into()));
        save_template(&mut raw, &work).unwrap();
        raw.entry("items".into()).or_default().push(serde_json::json!({
            "code": "TEST-GPUI-V070", "name": "GPUI v0.7测试物料", "group": "原材料",
            "uom": "个", "has_batch": true, "shelf_life_days": 365,
            "disabled": false, "valuation_method": "Moving Average",
            "standard_rate": 0, "created_at": now_str(), "modified_at": now_str()
        }));
        let (rows_n, se_id) = import_opening_csv(&mut raw, &mut counters,
            "物料编码,仓库,批号,生产日期,到期日,数量\n\
             TEST-GPUI-V070,原材料仓,TEST-GPUI-V070-LOT,2026-12-31,2027-12-31,42\n")
            .unwrap();
        assert_eq!(rows_n, 1);
        save_data(&data, &raw, &counters).expect("save");
        let data2 = load_data();
        assert_eq!(s(&template_of(&data2.raw, "notice"), "page_size"),
                   "针式241二等分(241×140)");
        assert!(find_in(&data2.raw, "stock_entries", "id", &se_id).is_some());
        assert_eq!(bin_qty(&data2.raw, "TEST-GPUI-V070", "原材料仓",
                           "TEST-GPUI-V070-LOT"), 42.0);
        let backup = backup_json(&data2.raw, &data2.counters, &data2.company);
        assert!(!backup.contains("password_hash"));
    }


    #[test]
    fn v090_regressions() {
        // ---- NaN/inf 数值入口 ----
        for bad in ["NaN", "nan", "inf", "-inf", "infinity", "1e999",
                    "inf/inf", "1/0", "NaN/2", ""] {
            assert_eq!(parse_qty(bad), None, "parse_qty({bad:?}) 应拦截");
        }
        assert_eq!(parse_qty("1/25"), Some(0.04));
        assert_eq!(parse_qty(" 2.5 "), Some(2.5));

        let (mut raw, mut counters) = wo_synth();
        // ---- 选料一致性 ----
        // 点选 RM-A 后改编码栏为完整另一编码 -> 按输入重匹配
        assert_eq!(resolve_picker(&raw, "RM-B", "凝胶", "RM-A", "凝胶", "第1行")
            .unwrap_err().contains("不是同一物料"), true);
        assert_eq!(resolve_picker(&raw, "RM-B", "离型膜", "RM-A", "凝胶", "第1行")
            .unwrap(), "RM-B");
        assert_eq!(resolve_picker(&raw, "rm-b", "", "RM-A", "凝胶", "第1行")
            .unwrap(), "RM-B", "完整编码大小写不敏感重匹配");
        // 改成片段且另一栏也对不上已选 -> 拦截，不用隐藏旧编码；
        // 片段仍指向同一物料且另一栏完整一致时不算错料
        assert_eq!(resolve_picker(&raw, "RM-", "凝胶", "RM-A", "凝胶", "第1行")
            .unwrap(), "RM-A");
        assert!(resolve_picker(&raw, "RM-", "", "RM-A", "凝胶", "第1行")
            .unwrap_err().contains("不一致"));
        assert!(resolve_picker(&raw, "RM-A", "离型", "RM-A", "凝胶", "第1行")
            .unwrap_err().contains("不一致"));
        // 两栏清空 -> 拦截
        assert!(resolve_picker(&raw, "", "", "RM-A", "凝胶", "第1行").is_err());
        // 未点选只输片段 -> 拦截；输完整编码/名称 -> 匹配
        assert!(resolve_picker(&raw, "RM", "", "", "", "第1行").is_err());
        assert_eq!(resolve_picker(&raw, "RM-A", "", "", "", "第1行").unwrap(),
                   "RM-A");
        assert_eq!(resolve_picker(&raw, "", "凝胶", "", "", "第1行").unwrap(),
                   "RM-A");
        // 名称重名 -> 必须用编码确认
        raw.entry("items".into()).or_default().push(serde_json::json!(
            {"code":"RM-A2","name":"凝胶","group":"原材料","uom":"kg","disabled":false}));
        assert!(resolve_picker(&raw, "", "凝胶", "", "", "第1行")
            .unwrap_err().contains("对应 2 个物料"));
        assert_eq!(resolve_picker(&raw, "RM-A", "凝胶", "RM-A", "凝胶", "第1行")
            .unwrap(), "RM-A");
        raw.entry("items".into()).or_default()
            .retain(|v| s(v, "code") != "RM-A2");

        // ---- 核心函数 NaN/inf 守卫（绕过界面也拦）----
        assert!(create_stock_entry(&mut raw, &mut counters, "Material Receipt",
            "", &[line("RM-A", f64::NAN, "", "原材料仓", "")]).is_err());
        assert!(create_stock_entry(&mut raw, &mut counters, "Material Receipt",
            "", &[line("RM-A", f64::INFINITY, "", "原材料仓", "")]).is_err());
        assert!(save_bom(&mut raw, None, None,
            &bi("FG", "", true, vec![bl("RM-A", 1.0, f64::NAN, "原材料仓", "")]))
            .is_err(), "损耗率 NaN 拦截");
        assert!(save_bom(&mut raw, None, None,
            &bi("FG", "", true, vec![bl("RM-A", f64::INFINITY, 0.0, "原材料仓", "")]))
            .is_err(), "用量 inf 拦截");
        assert!(save_notice(&mut raw, &mut counters, None,
            &ni("客户甲", vec![nl("FG", f64::NAN)])).is_err());
        // 期初/物料 CSV
        assert!(import_opening_csv(&mut raw, &mut counters,
            "RM-A,原材料仓,,, ,NaN\n").is_err());
        assert!(import_opening_csv(&mut raw, &mut counters,
            "RM-A,原材料仓,,,,inf\n").is_err());
        assert!(import_items_csv(&mut raw,
            "物料编码,物料名称,物料组,单位,规格,最低库存,保质期天,启用批次\n\
             NEW-1,新物料,原材料,个,,NaN,365,是\n").is_err());
        assert!(import_items_csv(&mut raw,
            "物料编码,物料名称,物料组,单位,规格,最低库存,保质期天,启用批次\n\
             NEW-1,新物料,原材料,个,,5,-1,是\n").is_err());

        // ---- 源仓=在制仓禁止建单（标准模式）；直接消耗不拦 ----
        let wo_in = |skip: bool| WoCreateInput {
            production_item: "FG".into(), no_bom: true, qty: 10.0,
            source_warehouse: "在制仓".into(), wip_warehouse: "在制仓".into(),
            fg_warehouse: "成品仓".into(), skip_transfer: skip,
            ..Default::default()
        };
        assert!(create_work_order(&mut raw, &mut counters, &wo_in(false))
            .unwrap_err().contains("源仓库与在制仓不能相同"));
        let wo_skip = create_work_order(&mut raw, &mut counters, &wo_in(true))
            .unwrap();
        delete_work_order(&mut raw, &wo_skip).unwrap();
        assert!(create_work_order(&mut raw, &mut counters, &WoCreateInput {
            qty: f64::INFINITY, ..wo_in(true) }).is_err());

        // ---- 通知单行稳定 id：删未锁定行，锁定行不错位 ----
        let nid = save_notice(&mut raw, &mut counters, None,
            &ni("客户甲", vec![nl("FG2", 10.0), nl("FG", 100.0),
                               nl("FG2", 5.0)])).unwrap();
        let created = generate_notice_wos(&mut raw, &mut counters, &nid,
            &[(1, "NONE".into())], "原材料仓", "在制仓", "成品仓",
            false, false).unwrap();
        let notice = find_in(&raw, "notices", "id", &nid).unwrap().clone();
        let lines0 = notice_lines_of(&notice);
        let ids: Vec<String> = lines0.iter().map(|l| s(l, "line_id")).collect();
        assert!(ids.iter().all(|i| !i.is_empty()), "保存后每行有 line_id");
        assert_eq!(s(&lines0[1], "work_order_id"), created[0]);
        // 删第 1 行（未锁定），锁定行试图改产品/数量 -> 强制回原值且不错位
        let mut l_locked = nl("FG2", 999.0);
        l_locked.line_id = ids[1].clone();
        let mut l_third = nl("FG2", 7.0);
        l_third.line_id = ids[2].clone();
        save_notice(&mut raw, &mut counters, Some(&nid),
            &ni("客户甲", vec![l_locked, l_third])).unwrap();
        let notice = find_in(&raw, "notices", "id", &nid).unwrap().clone();
        let lines1 = notice_lines_of(&notice);
        assert_eq!(lines1.len(), 2);
        assert_eq!(s(&lines1[0], "item_code"), "FG", "锁定行产品不被改");
        assert_eq!(fnum(&lines1[0], "qty"), 100.0, "锁定行数量不被改");
        assert_eq!(s(&lines1[0], "work_order_id"), created[0]);
        assert_eq!(fnum(&lines1[1], "qty"), 7.0);
        // 删锁定行 -> 拦截
        let mut l_only = nl("FG2", 7.0);
        l_only.line_id = ids[2].clone();
        assert!(save_notice(&mut raw, &mut counters, Some(&nid),
            &ni("客户甲", vec![l_only])).unwrap_err().contains("不能删除"));
        // 旧数据无 line_id：legacy-行序对位，删首行锁定仍对
        if let Some(notices) = raw.get_mut("notices") {
            for n in notices.iter_mut().filter(|n| s(n, "id") == nid) {
                if let Some(arr) = n.get_mut("lines")
                    .and_then(|x| x.as_array_mut()) {
                    for l in arr.iter_mut() {
                        if let Some(o) = l.as_object_mut() {
                            o.remove("line_id");
                        }
                    }
                }
            }
        }
        let mut l_leg_locked = nl("FG2", 999.0);
        l_leg_locked.line_id = "legacy-0".into(); // 现首行即锁定行
        let mut l_leg_third = nl("FG2", 8.0);
        l_leg_third.line_id = "legacy-1".into();
        save_notice(&mut raw, &mut counters, Some(&nid),
            &ni("客户甲", vec![l_leg_locked, l_leg_third])).unwrap();
        let notice = find_in(&raw, "notices", "id", &nid).unwrap().clone();
        let lines2 = notice_lines_of(&notice);
        assert_eq!(s(&lines2[0], "item_code"), "FG");
        assert_eq!(fnum(&lines2[0], "qty"), 100.0);
        assert!(lines2.iter().all(|l| !s(l, "line_id").is_empty()));

        // ---- 删除权限判定 ----
        let ps = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert!(!perm_allows("张三", Some(&ps(&["boms"])), "delete"));
        assert!(perm_allows("张三", Some(&ps(&["boms", "delete"])), "delete"));
        assert!(perm_allows("张三", Some(&ps(&["admin"])), "delete"));
        assert!(perm_allows("张三", Some(&ps(&[])), "delete"));
        assert!(perm_allows("", Some(&ps(&["boms"])), "delete"));

        // ---- 恢复备份强校验 ----
        let (mut raw2, counters2) = wo_synth();
        raw2.insert("templates".into(), default_templates());
        let backup = backup_json(&raw2, &counters2, "测试公司");
        let (restored, _, company) = restore_backup(&backup).unwrap();
        assert_eq!(company, "测试公司");
        assert_eq!(restored["items"].len(), raw2["items"].len());
        assert!(restore_backup("{}").is_err());
        assert!(restore_backup("not json").is_err());
        assert!(restore_backup("[]").is_err());
        let mut bad: Value = serde_json::from_str(&backup).unwrap();
        let dup = bad["items"][0].clone();
        bad["items"].as_array_mut().unwrap().push(dup);
        assert!(restore_backup(&bad.to_string()).unwrap_err()
            .contains("重复"), "主键重复拒绝");
        let mut bad: Value = serde_json::from_str(&backup).unwrap();
        bad["items"][0].as_object_mut().unwrap().remove("name");
        assert!(restore_backup(&bad.to_string()).is_err(), "必填缺失拒绝");
        let mut bad: Value = serde_json::from_str(&backup).unwrap();
        bad["counters"] = serde_json::json!({"SE": 1.5});
        assert!(restore_backup(&bad.to_string()).is_err(), "counters 非整数拒绝");
        let mut bad: Value = serde_json::from_str(&backup).unwrap();
        bad.as_object_mut().unwrap().remove("ledger");
        assert!(restore_backup(&bad.to_string()).is_err(), "缺核心集合拒绝");
        // 文件里带 password_hash 也剥掉
        let mut with_hash: Value = serde_json::from_str(&backup).unwrap();
        with_hash["people"] = serde_json::json!([{
            "id": "PER-0001", "name": "张三", "password_hash": "abc:def"}]);
        let (restored, _, _) = restore_backup(&with_hash.to_string()).unwrap();
        assert!(restored["people"][0].get("password_hash").is_none());

        // ---- 坏库严格读 ----
        let dir = std::env::temp_dir().join(format!(
            "qd090-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let empty = dir.join("empty.db");
        std::fs::write(&empty, b"").unwrap();
        assert!(read_db_file(&empty, false).unwrap_err().contains("空文件"));
        let text_db = dir.join("text.db");
        std::fs::write(&text_db, b"hello not sqlite").unwrap();
        assert!(read_db_file(&text_db, false).unwrap_err()
            .contains("不是 SQLite"));
        let missing = dir.join("missing.db");
        {
            let conn = rusqlite::Connection::open(&missing).unwrap();
            conn.execute_batch(
                "CREATE TABLE items (k TEXT PRIMARY KEY, v TEXT NOT NULL);")
                .unwrap();
        }
        assert!(read_db_file(&missing, false).unwrap_err().contains("缺少表"));
        let bad_json = dir.join("badjson.db");
        {
            let conn = rusqlite::Connection::open(&bad_json).unwrap();
            for t in TABLES.iter().copied().chain(["meta"]) {
                conn.execute_batch(&format!(
                    "CREATE TABLE {t} (k TEXT PRIMARY KEY, v TEXT NOT NULL);"))
                    .unwrap();
            }
            conn.execute("INSERT INTO items(k,v) VALUES('A','not json')", [])
                .unwrap();
            conn.execute("INSERT INTO meta(k,v) VALUES('company','x')", [])
                .unwrap();
        }
        assert!(read_db_file(&bad_json, false).unwrap_err()
            .contains("JSON 已损坏"));
        let all_empty = dir.join("allempty.db");
        {
            let conn = rusqlite::Connection::open(&all_empty).unwrap();
            for t in TABLES.iter().copied().chain(["meta"]) {
                conn.execute_batch(&format!(
                    "CREATE TABLE {t} (k TEXT PRIMARY KEY, v TEXT NOT NULL);"))
                    .unwrap();
            }
        }
        assert!(read_db_file(&all_empty, false).unwrap_err()
            .contains("所有集合都是空的"));

        // ---- 种子原子释放 + 并发 counters/company 复检 ----
        // 依赖 QD_ERP_DB 指向种子副本（与其它落库测试同一前提，串行运行）
        let seed_src = db_path();
        if seed_src.exists() {
            let seed_copy = dir.join("qd_erp_seed.db");
            std::fs::copy(&seed_src, &seed_copy).unwrap();
            let target = dir.join("qd_erp.db");
            release_seed_atomic(&seed_copy, &target, false).unwrap();
            assert!(target.exists());
            let before = std::fs::read(&target).unwrap();
            std::fs::write(&target, b"sentinel").unwrap();
            release_seed_atomic(&seed_copy, &target, false).unwrap();
            assert_eq!(std::fs::read(&target).unwrap(), b"sentinel",
                       "已有库绝不覆盖");
            assert!(!before.is_empty());
            // 空文件重新释放
            std::fs::write(&target, b"").unwrap();
            release_seed_atomic(&seed_copy, &target, true).unwrap();
            assert_eq!(std::fs::read(&target).unwrap(), before);
            // 坏种子不释放、不建目标
            let bad_seed = dir.join("bad_seed.db");
            std::fs::write(&bad_seed, b"junk").unwrap();
            let target2 = dir.join("sub").join("qd_erp.db");
            std::fs::create_dir_all(target2.parent().unwrap()).unwrap();
            assert!(release_seed_atomic(&bad_seed, &target2, false).is_err());
            assert!(!target2.exists());

            // 并发：外部改 counters / company 都整单拒绝
            let orig_env = std::env::var("QD_ERP_DB").ok();
            std::env::set_var("QD_ERP_DB", &target);
            let data = load_data();
            assert!(data.error.is_empty(), "{}", data.error);
            {
                let conn = rusqlite::Connection::open(&target).unwrap();
                let mut c = data.counters.clone();
                c.insert("SE".into(), serde_json::json!(
                    c.get("SE").and_then(|x| x.as_i64()).unwrap_or(0) + 99));
                conn.execute("UPDATE meta SET v=?1 WHERE k='counters'",
                    [serde_json::to_string(&Value::Object(c)).unwrap()])
                    .unwrap();
            }
            assert_eq!(save_data(&data, &data.raw, &data.counters).unwrap_err(),
                       "EXTERNAL_CHANGED", "counters 外部改动拦截");
            let data = load_data();
            assert!(data.error.is_empty(), "{}", data.error);
            {
                let conn = rusqlite::Connection::open(&target).unwrap();
                conn.execute(
                    "UPDATE meta SET v='外部改的公司' WHERE k='company'", [])
                    .unwrap();
            }
            assert_eq!(save_data(&data, &data.raw, &data.counters).unwrap_err(),
                       "EXTERNAL_CHANGED", "company 外部改动拦截");
            let data = load_data();
            save_data(&data, &data.raw, &data.counters)
                .expect("无外部改动时正常保存");
            match orig_env {
                Some(v) => std::env::set_var("QD_ERP_DB", v),
                None => std::env::remove_var("QD_ERP_DB"),
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v100_regressions() {
        // ---- 边距/格内距允许 0，缺失才用默认 ----
        let tpl0 = serde_json::json!({"kind":"notice","margin_left":0,
            "margin_right":0,"margin_top":0,"margin_bottom":0,
            "pad_x":0,"pad_y":0});
        assert_eq!(tpl_margins(&tpl0), (0.0, 0.0, 0.0, 0.0));
        assert_eq!(tpl_pad_x(&tpl0), 0.0);
        assert_eq!(tpl_pad_y(&tpl0), 0.0);
        let tpl_missing = serde_json::json!({"kind":"notice"});
        assert_eq!(tpl_margins(&tpl_missing), (5.0, 5.0, 5.0, 10.0));
        assert_eq!(tpl_pad_x(&tpl_missing), 6.0);
        assert_eq!(tpl_pad_y(&tpl_missing), 4.0);
        // 保存模板保留显式 0
        let (mut raw, _) = wo_synth();
        let mut work = template_of(&raw, "notice");
        for k in ["margin_left", "margin_right", "margin_top", "margin_bottom",
                  "pad_x", "pad_y"] {
            work.as_object_mut().unwrap().insert(k.into(), serde_json::json!(0));
        }
        let saved = save_template(&mut raw, &work).unwrap();
        assert_eq!(tpl_margins(&saved), (0.0, 0.0, 0.0, 0.0));
        assert_eq!(tpl_pad_x(&saved), 0.0);
        assert_eq!(tpl_pad_y(&saved), 0.0);

        // ---- 部门确认跨列（Excel 原表 A:B/C/D/E:F/G:H/I）----
        let ws = dept_confirm_widths(&[10.0, 20.0, 30.0, 40.0, 50.0, 60.0,
                                       70.0, 80.0, 90.0]);
        assert_eq!(ws, vec![30.0, 30.0, 40.0, 110.0, 150.0, 90.0]);

        // ---- 长文本行高：模板行高作最小高，自动增高 ----
        let long = "规格描述".repeat(60);
        let h = est_row_h(&[(long.clone(), 120.0)], 13.33, 1.5, 6.0, 4.0, 65.0);
        assert!(h > 65.0, "长文本应增高: {h}");
        let h_short = est_row_h(&[("短".into(), 120.0)], 13.33, 1.5, 6.0, 4.0, 65.0);
        assert_eq!(h_short, 65.0);
        let xh = xlsx_row_ht(&[(long.clone(), 18.0)], 10.0, 1.5, 6.0, 4.0, 48.75);
        assert!(xh > 48.75, "Excel 长文本应增高: {xh}");

        // ---- 模板死参数口径 ----
        assert!(tpl_font_lock_note("notice").unwrap().contains("22"));
        assert!(tpl_font_lock_note("bom").unwrap().contains("18"));
        assert!(tpl_font_lock_note("workorder").is_none());
        assert!(tpl_font_lock_note("stockentry").is_none());
        assert_eq!(tpl_show_switches("notice").len(), 5);
        assert_eq!(tpl_show_switches("bom"),
                   vec![("show_sign", "编制/审核/批准")]);
        assert_eq!(tpl_show_switches("workorder"),
                   vec![("show_sign", "生产确认/制表")]);
        assert_eq!(tpl_locked_font_values("notice")[1].1, "22号");
        assert_eq!(tpl_locked_font_values("bom")[1].1, "18号");

        // ---- 合成 SVG 签名栅格化（class/transform/even-odd/白路径）----
        let (mut raw, _) = wo_synth();
        let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"200\" \
            height=\"60\" viewBox=\"0 0 200 60\"><style>.a{fill:#000}</style>\
            <rect width=\"200\" height=\"60\" fill=\"#ffffff\"/>\
            <g transform=\"translate(5,5)\"><path class=\"a\" fill-rule=\"evenodd\" \
            d=\"M0,0 L120,0 L120,40 L0,40 Z M20,10 L100,10 L100,30 L20,30 Z\"/></g></svg>";
        let b64 = {
            // 测试内自写 base64 编码（合成数据）
            const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
            let bytes = svg.as_bytes();
            let mut out = String::new();
            for ch in bytes.chunks(3) {
                let b = [ch[0], *ch.get(1).unwrap_or(&0), *ch.get(2).unwrap_or(&0)];
                let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
                out.push(T[(n >> 18) as usize & 63] as char);
                out.push(T[(n >> 12) as usize & 63] as char);
                out.push(if ch.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
                out.push(if ch.len() > 2 { T[n as usize & 63] as char } else { '=' });
            }
            out
        };
        raw.insert("people".into(), vec![
            serde_json::json!({"name":"审甲","signature":
                format!("data:image/svg+xml;base64,{b64}")}),
            serde_json::json!({"name":"制乙"}),
        ]);
        let sig = signature_image(&raw, "审甲").expect("SVG 签名应栅格化");
        assert_eq!(sig.ext, "png");
        let decoded = decode_png(&sig.data).expect("签名 PNG 应可解码");
        assert!(decoded.rgb.iter().any(|v| *v < 128), "签名应有深色像素");
        assert!(signature_image(&raw, "制乙").is_none(), "无签名回退姓名");
        assert!(signature_image(&raw, "").is_none());
        let (sw, sh) = sig_display_pt(sig.w, sig.h);
        assert!(sh <= 25.5 && sw <= 112.5);

        // ---- 通知单 Excel：只缩宽纵向分页 / 针式一单一张 / 签名图 / 长文本 ----
        let notice = serde_json::json!({
            "id":"QDW-TEST-1","customer":"客户甲","order_no":"O1",
            "salesman":"王虎","date":"2026-12-31","spare_note":"/",
            "payment":["货到付款"],"shipping":"快递","freight":"我司承担",
            "auditor":"审甲","maker":"制乙",
            "lines":[{"item_code":"FG","spec_desc":long,"gel_spec":"",
                "substrate":"","qty":200,"uom":"片","due_date":"2027-01-10",
                "remark":"备注".repeat(40)}]});
        raw.insert("notices".into(), vec![notice.clone()]);
        let xlsx = build_notice_xlsx(&raw, &notice);
        let xlsx_text = String::from_utf8_lossy(&xlsx);
        assert!(xlsx_text.contains("fitToWidth=\"1\" fitToHeight=\"0\""),
                "普通纸只缩宽纵向分页");
        assert!(xlsx_text.contains("xl/media/image1.png"), "签名图进 Excel");
        assert!(xlsx_text.contains("<drawing"), "签名 drawing 锚点");
        assert!(!xlsx_text.contains("审核：审甲"), "有签名图不重复姓名");
        assert!(xlsx_text.contains("制表：制乙"), "无签名回退姓名");
        // 长规格行高大于模板最小高 65px=48.75pt
        let max_ht = xlsx_text.match_indices("ht=\"").filter_map(|(i, _)| {
            xlsx_text[i + 4..].split('"').next()
                .and_then(|v| v.parse::<f64>().ok())
        }).fold(0.0f64, f64::max);
        assert!(max_ht > 48.75, "Excel 长文本行高应增高: {max_ht}");
        // 针式一单一张
        let mut tpl_pin = template_of(&raw, "notice");
        tpl_pin.as_object_mut().unwrap().insert(
            "page_size".into(), Value::String("针式241二等分(241×140)".into()));
        let xlsx_pin = build_notice_xlsx_tpl(&raw, &notice, &tpl_pin);
        assert!(String::from_utf8_lossy(&xlsx_pin)
            .contains("fitToWidth=\"1\" fitToHeight=\"1\""), "针式一单一张");
        // 通知单 PDF：签名 Image XObject；针式超页缩一页
        let pdf = build_notice_pdf(&raw, &notice);
        let pdf_text = String::from_utf8_lossy(&pdf);
        assert!(pdf_text.contains("/Subtype /Image"), "签名图进 PDF");
        let many_lines: Vec<Value> = (0..30).map(|i| serde_json::json!({
            "item_code":"FG","spec_desc":format!("规格{i}"),"qty":10,
            "uom":"片","due_date":"2027-01-10","remark":""})).collect();
        let mut big_notice = notice.clone();
        big_notice.as_object_mut().unwrap()
            .insert("lines".into(), Value::Array(many_lines));
        let pdf_a4 = build_notice_pdf(&raw, &big_notice);
        assert!(!String::from_utf8_lossy(&pdf_a4).contains("/Count 1 "),
                "A4 长通知单纵向分页");
        let pdf_pin = build_notice_pdf_tpl(&raw, &big_notice, &tpl_pin);
        let pin_text = String::from_utf8_lossy(&pdf_pin).to_string();
        assert!(pin_text.contains("/Count 1 "),
                "针式 PDF 一单一张: {:?}", pin_text.matches("/Count").count());

        // ---- 工单/库存单据导出选中第二张（非样张第一张）----
        let wo1 = serde_json::json!({"id":"WO-FIRST","production_item":"FG",
            "qty":10,"produced_qty":0,"status":"Not Started","notice_id":"",
            "wip_warehouse":"在制仓","items":[{"item_code":"RM-A","qty":5}]});
        let wo2 = serde_json::json!({"id":"WO-SECOND","production_item":"FG2",
            "qty":20,"produced_qty":3,"status":"In Process","notice_id":"",
            "wip_warehouse":"在制仓","items":[{"item_code":"RM-B","qty":7}]});
        raw.insert("work_orders".into(), vec![wo1, wo2.clone()]);
        let tpl_wo = template_of(&raw, "workorder");
        let wo_xlsx = build_generic_xlsx_obj(&raw, &tpl_wo, &wo2,
                                             &generic_rows_of("workorder", &wo2));
        let wo_text = String::from_utf8_lossy(&wo_xlsx);
        assert!(wo_text.contains("WO-SECOND"), "导出选中工单");
        assert!(!wo_text.contains("WO-FIRST"), "不导出第一张样张");
        let wo_pdf = build_generic_pdf_obj(&raw, &tpl_wo, &wo2,
                                           &generic_rows_of("workorder", &wo2));
        assert!(wo_pdf.starts_with(b"%PDF"));
        let se1 = serde_json::json!({"id":"STE-FIRST","purpose":"Material Receipt",
            "posting_date":"2026-12-30","status":"Submitted","remarks":"",
            "details":[{"item_code":"RM-A","qty":1,"target_warehouse":"原材料仓"}]});
        let se2 = serde_json::json!({"id":"STE-SECOND","purpose":"Material Issue",
            "posting_date":"2026-12-31","status":"Submitted","remarks":"选中单",
            "details":[{"item_code":"RM-B","qty":2,"source_warehouse":"原材料仓"}]});
        raw.insert("stock_entries".into(), vec![se1, se2.clone()]);
        let tpl_se = template_of(&raw, "stockentry");
        let se_xlsx = build_generic_xlsx_obj(&raw, &tpl_se, &se2,
                                             &generic_rows_of("stockentry", &se2));
        let se_text = String::from_utf8_lossy(&se_xlsx);
        assert!(se_text.contains("STE-SECOND"), "导出选中库存单据");
        assert!(!se_text.contains("STE-FIRST"), "不导出第一张样张");

        // ---- 工单搜索不限 50：60 张里能搜到第 60 张；无通知单可搜 ----
        let many_wos: Vec<Value> = (1..=60).map(|i| serde_json::json!({
            "id":format!("WO-{i:03}"),"production_item":"FG","qty":10,
            "produced_qty":0,"status":"Not Started","notice_id":"",
            "wip_warehouse":"在制仓","items":[]})).collect();
        let found: Vec<&Value> = many_wos.iter()
            .filter(|w| wo_search_text(&raw, w).contains("wo-060")).collect();
        assert_eq!(found.len(), 1);
        assert!(wo_search_text(&raw, &many_wos[59]).contains("成品电极"));
        assert!(se_search_text(&raw, &se2).contains("rm-b"));
        assert!(se_search_text(&raw, &se2).contains("离型膜"));

        // ---- BOM show_sign=false：Excel 无编制/审核/批准行 ----
        let bom = serde_json::json!({"id":"BOM-1","item_code":"FG","version":1,
            "customer":"客户甲","created_at":"2026-12-31","is_default":true,
            "items":[{"item_code":"RM-A","qty":1,"uom":"kg","remark":""}]});
        raw.insert("boms".into(), vec![bom.clone()]);
        let mut tpl_bom = template_of(&raw, "bom");
        tpl_bom.as_object_mut().unwrap()
            .insert("show_sign".into(), Value::Bool(false));
        let bom_xlsx = build_bom_xlsx_tpl(&raw, &bom, None, &tpl_bom);
        assert!(!String::from_utf8_lossy(&bom_xlsx).contains("编制："),
                "BOM 关签字开关后 Excel 无签字行");
        tpl_bom.as_object_mut().unwrap()
            .insert("show_sign".into(), Value::Bool(true));
        let bom_xlsx2 = build_bom_xlsx_tpl(&raw, &bom, None, &tpl_bom);
        assert!(String::from_utf8_lossy(&bom_xlsx2).contains("编制："));

        // ---- PDF 超长单行跨页拆段不丢（多页）----
        let mut long_wo = wo2.clone();
        long_wo.as_object_mut().unwrap().insert("items".into(),
            Value::Array(vec![serde_json::json!({"item_code":"RM-B","qty":7,
                "remark":"长备注".repeat(800)})]));
        // 工单模板栏目含备注时才进纸面；直接用通用 PDF 验证分页
        let long_pdf = build_generic_pdf_obj(&raw, &tpl_wo, &long_wo,
                                             &generic_rows_of("workorder", &long_wo));
        assert!(long_pdf.starts_with(b"%PDF"));
    }
    #[test]
    fn v110_regressions() {
        // ---- 主数据删除引用限制 + 批量停用 ----
        let (mut raw, _counters) = wo_synth();
        raw.insert("ledger".into(), vec![serde_json::json!({
            "id":"L1","item_code":"RM-A","warehouse":"原材料仓","batch_no":"B1","qty":1})]);
        raw.insert("batches".into(), vec![
            serde_json::json!({"id":"B1","item_code":"RM-A","disabled":false}),
            serde_json::json!({"id":"B2","item_code":"RM-A","disabled":false})]);
        raw.insert("equipment".into(), vec![
            serde_json::json!({"id":"EQ1","code":"EQ1","name":"设备一","status":"在用"}),
            serde_json::json!({"id":"EQ2","code":"EQ2","name":"设备二","status":"在用"})]);
        raw.entry("warehouses".into()).or_default().push(serde_json::json!({
            "name":"子仓","parent":"所有仓库","is_group":false,"disabled":false}));
        assert!(delete_master(&mut raw, "items", "RM-A").unwrap_err().contains("台账"));
        raw.entry("boms".into()).or_default().push(serde_json::json!({
            "id":"BOM-X","item_code":"FG","items":[{"item_code":"BOX","qty":1}]}));
        assert!(delete_master(&mut raw, "items", "BOX").unwrap_err().contains("BOM"));
        assert!(delete_master(&mut raw, "warehouses", "原材料仓").unwrap_err().contains("台账"));
        assert!(delete_master(&mut raw, "warehouses", "所有仓库").unwrap_err().contains("子仓库"));
        assert!(delete_master(&mut raw, "batches", "B1").unwrap_err().contains("台账"));
        delete_master(&mut raw, "batches", "B2").unwrap();
        delete_master(&mut raw, "people", "P-1").unwrap();
        delete_master(&mut raw, "customers", "CUS-1").unwrap();
        delete_master(&mut raw, "equipment", "EQ1").unwrap();
        assert_eq!(bulk_disable_master(&mut raw, "items", &["FG".into()]).unwrap(), 1);
        assert!(fbool(find_in(&raw, "items", "code", "FG").unwrap(), "disabled"));
        assert_eq!(bulk_disable_master(&mut raw, "equipment", &["EQ2".into()]).unwrap(), 1);
        assert_eq!(s(find_in(&raw, "equipment", "id", "EQ2").unwrap(), "status"), "停用");

        // ---- 导入不丢字段 / 空名负数 / 分数 / 显式 0 ----
        let (mut raw, mut counters) = wo_synth();
        let (added, _) = import_items_csv(&mut raw,
            "物料编码,物料名称,物料组,单位,规格,最低库存,保质期天,启用批次,物料类别,描述,停用\nNEW-110,新物料,组A,个,规格A,0,0,是,类别B,描述C,是\n").unwrap();
        assert_eq!(added, 1);
        let it = find_in(&raw, "items", "code", "NEW-110").unwrap();
        assert_eq!(s(it, "group"), "组A");
        assert_eq!(s(it, "category"), "类别B");
        assert_eq!(s(it, "description"), "描述C");
        assert!(fbool(it, "disabled"));
        assert_eq!(fnum(it, "min_stock"), 0.0);
        assert_eq!(fnum(it, "shelf_life_days"), 0.0);
        assert!(import_items_csv(&mut raw, "NEW-111,,组,个,,0,0,否\n").is_err());
        assert!(import_items_csv(&mut raw, "NEW-112,物料,组,个,,-1,0,否\n").is_err());
        assert!(import_items_csv(&mut raw, ",物料,组,个,,0,0,否\n").is_err());
        let (n, _) = import_opening_csv(&mut raw, &mut counters,
            "RM-A,原材料仓,BF110,2026-01-02,2027-01-02,1/25\n").unwrap();
        assert_eq!(n, 1);
        assert!((bin_qty(&raw, "RM-A", "原材料仓", "BF110") - 0.04).abs() < 1e-9);
        assert_eq!(s(find_in(&raw, "batches", "id", "BF110").unwrap(), "manufacturing_date"), "2026-01-02");
        assert!(import_opening_csv(&mut raw, &mut counters,
            ",原材料仓,BX,2026-01-02,2027-01-02,1\n").is_err());
        assert!(import_opening_csv(&mut raw, &mut counters,
            "RM-A,原材料仓,BY,2026-01-02,2027-01-02,-1\n").is_err());

        // ---- 已有批次日期不一致 / 生产日期落库 ----
        let mut l1 = line("RM-A", 2.0, "", "原材料仓", "BD110");
        l1.mfg_date = "2026-02-01".into(); l1.expiry_date = "2027-02-01".into();
        create_stock_entry(&mut raw, &mut counters, "Material Receipt", "入库", &[l1]).unwrap();
        let mut l2 = line("RM-A", 1.0, "", "原材料仓", "BD110");
        l2.expiry_date = "2027-03-01".into();
        assert!(create_stock_entry(&mut raw, &mut counters, "Material Receipt", "入库", &[l2])
            .unwrap_err().contains("到期日"));
        let mut l3 = line("RM-A", 1.0, "", "原材料仓", "BD110");
        l3.mfg_date = "2026-03-01".into();
        assert!(create_stock_entry(&mut raw, &mut counters, "Material Receipt", "入库", &[l3])
            .unwrap_err().contains("生产日期"));

        // ---- 客户/人员强制未停用主数据 ----
        let (mut raw, mut counters) = wo_synth();
        assert!(save_notice(&mut raw, &mut counters, None,
            &ni("不存在客户", vec![nl("FG", 1.0)])).is_err());
        if let Some(cs) = raw.get_mut("customers") {
            cs[0].as_object_mut().unwrap().insert("disabled".into(), Value::Bool(true));
        }
        assert!(save_notice(&mut raw, &mut counters, None,
            &ni("客户甲", vec![nl("FG", 1.0)])).unwrap_err().contains("已停用"));
        if let Some(cs) = raw.get_mut("customers") {
            cs[0].as_object_mut().unwrap().insert("disabled".into(), Value::Bool(false));
        }
        let mut bad_person = ni("客户甲", vec![nl("FG", 1.0)]);
        bad_person.salesman = "不存在人员".into();
        assert!(save_notice(&mut raw, &mut counters, None, &bad_person).is_err());
        if let Some(ps) = raw.get_mut("people") {
            ps[0].as_object_mut().unwrap().insert("disabled".into(), Value::Bool(true));
        }
        assert!(save_notice(&mut raw, &mut counters, None,
            &ni("客户甲", vec![nl("FG", 1.0)])).unwrap_err().contains("已停用"));
        assert!(active_person(&raw, "王虎", "设备责任人", false).is_err());
        assert!(save_bom(&mut raw, None, None,
            &bi("FG", "不存在客户", false, vec![bl("RM-A", 1.0, 0.0, "原材料仓", "")])).is_err());

        // ---- BOM 版本不重号 / 草稿与复制不抢现行 ----
        let mut raw = bom_synth();
        let b1 = save_bom(&mut raw, None, None,
            &bi("FG", "客户甲", true, vec![bl("LBL", 1.0, 0.0, "原材料仓", "")])).unwrap();
        assert!(!fbool(&bom_of(&raw, &b1), "is_default"), "新建草稿不抢现行");
        finalize_bom(&mut raw, &b1).unwrap();
        assert!(fbool(&bom_of(&raw, &b1), "is_default"));
        let b2 = save_bom(&mut raw, None, Some(&b1),
            &bi("FG", "客户甲", true, vec![bl("LBL", 2.0, 0.0, "原材料仓", "")])).unwrap();
        assert_eq!(fnum(&bom_of(&raw, &b2), "version"), 2.0);
        assert!(!fbool(&bom_of(&raw, &b2), "is_default"), "升版草稿不抢现行");
        assert_eq!(s(&default_bom(&raw, "FG").unwrap(), "id"), b1);
        let b3 = save_bom(&mut raw, None, Some(&b1),
            &bi("FG", "客户甲", true, vec![bl("LBL", 3.0, 0.0, "原材料仓", "")])).unwrap();
        assert_eq!(fnum(&bom_of(&raw, &b3), "version"), 3.0, "再次升版不重号");
        let copied = copy_bom(&mut raw, &b1, "FG").unwrap();
        assert_eq!(fnum(&bom_of(&raw, &copied), "version"), 4.0);
        assert!(!fbool(&bom_of(&raw, &copied), "is_default"), "复制不抢现行");

        // ---- 已取消工单行可重新生成 + 停用校验 ----
        let (mut raw, mut counters) = wo_synth();
        let nid = save_notice(&mut raw, &mut counters, None,
            &ni("客户甲", vec![nl("FG2", 5.0)])).unwrap();
        let created = generate_notice_wos(&mut raw, &mut counters, &nid,
            &[(0, "NONE".into())], "原材料仓", "在制仓", "成品仓", false, false).unwrap();
        cancel_work_order(&mut raw, &mut counters, &created[0]).unwrap();
        let notice = find_in(&raw, "notices", "id", &nid).unwrap().clone();
        assert_eq!(notice_status(&raw, &notice), "待生产");
        let created2 = generate_notice_wos(&mut raw, &mut counters, &nid,
            &[(0, "NONE".into())], "原材料仓", "在制仓", "成品仓", false, false).unwrap();
        assert_ne!(created2[0], created[0]);
        // 停用产品不能保存通知单 / 建工单 / 加需求；完工复查成品仓
        if let Some(items) = raw.get_mut("items") {
            for it in items.iter_mut().filter(|v| s(v, "code") == "FG2") {
                it.as_object_mut().unwrap().insert("disabled".into(), Value::Bool(true));
            }
        }
        assert!(save_notice(&mut raw, &mut counters, None,
            &ni("客户甲", vec![nl("FG2", 1.0)])).is_err());
        assert!(create_work_order(&mut raw, &mut counters, &WoCreateInput {
            production_item: "FG2".into(), no_bom: true, qty: 1.0,
            source_warehouse: "原材料仓".into(), wip_warehouse: "在制仓".into(),
            fg_warehouse: "成品仓".into(), ..Default::default() }).is_err());
        assert!(add_wo_item(&mut raw, &created2[0], "FG2", 1.0, "原材料仓").is_err());
        if let Some(items) = raw.get_mut("items") {
            for it in items.iter_mut().filter(|v| s(v, "code") == "FG2") {
                it.as_object_mut().unwrap().insert("disabled".into(), Value::Bool(false));
            }
        }
        if let Some(whs) = raw.get_mut("warehouses") {
            for w in whs.iter_mut().filter(|v| s(v, "name") == "成品仓") {
                w.as_object_mut().unwrap().insert("disabled".into(), Value::Bool(true));
            }
        }
        assert!(finish_work_order(&mut raw, &mut counters, &created2[0], 1.0, "", "")
            .unwrap_err().contains("成品仓"));

        // ---- 结存预留/预计可用 + 低库存扣预留 ----
        let (mut raw, mut counters) = wo_synth();
        if let Some(items) = raw.get_mut("items") {
            for it in items.iter_mut().filter(|v| s(v, "code") == "RM-A") {
                it.as_object_mut().unwrap().insert("min_stock".into(), serde_json::json!(50));
            }
        }
        create_stock_entry(&mut raw, &mut counters, "Material Receipt", "期初",
            &[line("RM-A", 100.0, "", "原材料仓", "BR110")]).unwrap();
        let wo_id = create_standalone_work_order(&mut raw, &mut counters, &WoCreateInput {
            production_item: "FG".into(), no_bom: true, qty: 1.0,
            source_warehouse: "原材料仓".into(), wip_warehouse: "在制仓".into(),
            fg_warehouse: "成品仓".into(), ..Default::default() },
            &[("RM-A".into(), 60.0, "原材料仓".into())]).unwrap();
        let _ = wo_id;
        let bins = bins_with_reserved(&raw);
        let totals = bins.iter().filter(|r| r.0 == "RM-A")
            .fold((0.0, 0.0, 0.0), |a, r| (a.0 + r.3, a.1 + r.4, a.2 + r.5));
        assert_eq!(totals, (100.0, 60.0, 40.0));
        let alerts = dashboard_alerts(&raw, &today_str());
        assert!(alerts.low.iter().any(|r| r.0 == "RM-A" && r.2 == 40.0),
                "低库存按预计可用 40 判断");

        // ---- Excel 数值/日期单元格，编码批号保持文本 ----
        let xlsx = build_list_xlsx("台账",
            &["物料编码".into(), "批号".into(), "数量".into(), "到期日".into(), "过账时间".into()],
            &[16.0, 16.0, 12.0, 14.0, 20.0],
            &[vec!["00123".into(), "0007".into(), "1/25".into(),
                   "2027-01-02".into(), "2027-01-02 03:04:05".into()]]);
        let text = String::from_utf8_lossy(&xlsx);
        assert!(text.contains("00123") && text.contains("0007"));
        assert!(text.contains("<c r=\"C2\" s=\"2\"><v>0.04</v></c>"), "数量数值单元格");
        assert!(text.contains("<c r=\"D2\" s=\"3\"><v>"), "日期 Excel 日期");
        assert!(text.contains("<c r=\"E2\" s=\"4\"><v>"), "时间 Excel 日期时间");
        assert!(text.contains("yyyy-mm-dd"));

        // ---- 快照/每日备份保留清理 ----
        let dir = std::env::temp_dir().join(format!("qd_erp_v110_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..35 {
            std::fs::write(dir.join(format!("qd_erp_202601{i:02}.db")), b"x").unwrap();
        }
        for i in 0..15 {
            std::fs::write(dir.join(format!("pre_delete_202601{i:02}.db")), b"x").unwrap();
        }
        prune_backups(&dir, "qd_erp_", 30);
        prune_backups(&dir, "pre_", 10);
        let names: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten()
            .map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert_eq!(names.iter().filter(|n| n.starts_with("qd_erp_")).count(), 30);
        assert_eq!(names.iter().filter(|n| n.starts_with("pre_")).count(), 10);
        let _ = std::fs::remove_dir_all(&dir);

        // ---- 密码盐系统随机、Go 格式兼容；本地时区格式 ----
        let h1 = hash_password("test-password-110");
        let h2 = hash_password("test-password-110");
        assert_ne!(h1, h2, "两次盐应不同");
        assert_eq!(h1.split(':').next().unwrap().len(), 16);
        assert!(check_password("test-password-110", &h1));
        assert!(!check_password("wrong-password", &h1));
        assert_eq!(today_str().len(), 10);
        assert_eq!(now_str().len(), 19);
        assert!(local_utc_offset_secs().abs() <= 14 * 3600);
    }

}
