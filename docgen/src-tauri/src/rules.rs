//! 程序文件编写规则引擎：体检 + 一键修复。
//! 规则来自《质量手册》《QD-ML-001 体系文件与表单总目录》与本次全套体例统一中确认的口径：
//! R01 章节层级不得跳级（没有 4.1 就不可能有 4.1.1）
//! R02 程序文件七章体例（目的/适用范围/职责/定义/工作程序/参考文件/使用表单）
//! R03 正文引用了的文件，「参考文件」章必须列出（含表格里的引用）
//! R04 表单一名一号、一号一名（同号异名必须合并）
//! R05 文件编号与版本写法规范
//! R06 标题写成整句话（正文长句被误判成标题）
//! R07 空章、R08 表单表结构、R09 章节内容过薄/条款覆盖提示

use crate::docx::{Block, DocModel};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub id: String,
    /// error / warn / info
    pub level: String,
    /// 规则号，如 R01
    pub rule: String,
    pub msg: String,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block_id: Option<String>,
    /// 可一键修复的动作：refs / level / forms / space / demote
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub issues: Vec<Issue>,
    pub errors: usize,
    pub warns: usize,
    pub infos: usize,
    /// 0~100，扣分：error -8、warn -3、info -1
    pub score: i32,
}

/// 表单编号 → 标准名称（同号异名合并后的唯一名称）
pub const FORMS_FIX: &[(&str, &str)] = &[
    ("QP-028FM001", "检测仪器一览表"),
    ("QP-005FM005", "入库单"),
    ("QP-019FM001", "工程变更申请单（ECR）"),
    ("QP-019FM002", "工程变更通知单（ECN）"),
    ("QP-005FM001", "成品检验报告"),
    ("QP-004FM001", "OQC全检验记录表"),
    ("QP-004FM003", "IPQC制程巡检记录表"),
    ("QP-004FM004", "首件检查记录表"),
    ("QP-003FM001", "来料检验报告"),
    ("QP-003FM002", "品质异常联络单"),
    ("QP-006FM002", "报废申请表"),
    ("QP-016FM005", "设备模治具外借/外修申请单"),
];

/// 已合并掉的旧编号
pub const CODE_REMAP: &[(&str, &str)] = &[("QP-006FM008", "QP-006FM002"), ("QP-017FM003", "QP-016FM005")];

/// 七章体例：章名（可接受的同义写法）
const CANON: &[(&str, &[&str])] = &[
    ("目的", &["目的", "目的和范围", "目的与范围"]),
    ("适用范围", &["适用范围", "范围", "适用领域"]),
    ("职责", &["职责", "权责", "职责与权限", "职责和权限", "职责分工"]),
    ("定义", &["定义", "术语和定义", "定义和术语", "术语"]),
    ("工作程序", &["工作程序", "程序内容", "工作程序与要求", "管理内容", "作业程序", "控制程序", "实施步骤"]),
    ("参考文件", &["参考文件", "相关文件", "引用文件", "关联文件", "规范性引用文件"]),
    ("使用表单", &["使用表单", "记录表单", "表单", "记录", "表单清单"]),
];

fn lvl_of(kind: &str) -> Option<usize> {
    match kind {
        "h1" => Some(1),
        "h2" => Some(2),
        "h3" => Some(3),
        "h4" => Some(4),
        "appendix" => Some(1),
        _ => None,
    }
}

fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{3000}')
        .collect::<String>()
        .replace('（', "(")
        .replace('）', ")")
        .to_lowercase()
}

fn is_heading(b: &Block) -> bool {
    lvl_of(&b.kind).is_some()
}

/// 标题文本前的多级编号：「4.1.1 校准周期」→ Some("4.1.1")
fn num_prefix(s: &str) -> Option<String> {
    let t = s.trim();
    let mut num = String::new();
    for (i, c) in t.char_indices() {
        if c.is_ascii_digit() || c == '.' || c == '．' {
            num.push(if c == '．' { '.' } else { c });
        } else {
            // 编号后必须紧跟分隔符，避免把「2020年度」当成编号
            let sep = c.is_whitespace() || c == '\u{3000}' || c == '、' || c == '.' || c == '。' || c == '）' || c == ')';
            let _ = i;
            return if sep && !num.is_empty() { clean_num(&num) } else { None };
        }
    }
    if num.is_empty() { None } else { clean_num(&num) }
}

fn clean_num(raw: &str) -> Option<String> {
    let n = raw.trim_matches('.').to_string();
    if n.is_empty() {
        return None;
    }
    let segs: Vec<&str> = n.split('.').collect();
    if segs.len() > 4 || segs.iter().any(|s| s.is_empty() || s.len() > 2) {
        return None;
    }
    Some(n)
}

/// 去掉标题前的编号（1 / 4.1 / 4.1.1 / 1、/ 第一章 / 第1节），只留标题文字
fn strip_num(s: &str) -> String {
    let t = s.trim();
    let cut_chars = |c: char| {
        c.is_ascii_digit() || c == '.' || c == '。' || c == '、' || c == ' ' || c == '\u{3000}' || c == '-' || c == '_'
            || c == '(' || c == ')' || c == '（' || c == '）'
    };
    let mut seen_digit = false;
    let mut cut = 0usize;
    for (i, c) in t.char_indices() {
        if cut_chars(c) {
            if c.is_ascii_digit() {
                seen_digit = true;
            }
            cut = i + c.len_utf8();
        } else {
            break;
        }
    }
    let rest = if seen_digit { t[cut..].trim() } else { t };
    // 「第一章 目的」「第 4 节 ...」
    let mut r = rest;
    if r.starts_with('第') {
        if let Some(pos) = r.find(['章', '节']) {
            let head = &r[..pos];
            if head.chars().any(|c| c.is_ascii_digit() || "一二三四五六七八九十".contains(c)) {
                r = r[pos + '章'.len_utf8()..].trim_start_matches([' ', '\u{3000}', '、', '.', '。']);
            }
        }
    }
    if r.is_empty() { t.to_string() } else { r.to_string() }
}

/// 章的规范键（用于七章与「参考文件」定位）
fn canon_key(text: &str) -> Option<usize> {
    let t = norm(&strip_num(text));
    CANON.iter()
        .position(|(_, alias)| alias.iter().any(|a| norm(a) == t))
}

/// 抽出《名称》以及紧随其后的（编号）
fn quote_pairs(s: &str) -> Vec<(String, Option<String>)> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '《' {
            if let Some(rel_end) = chars[i + 1..].iter().position(|c| *c == '》') {
                let end = i + 1 + rel_end;
                let name: String = chars[i + 1..end].iter().collect();
                // 书名号后紧跟的（编号）/（编号）
                let mut code = None;
                let mut j = end + 1;
                while j < chars.len() && chars[j].is_whitespace() {
                    j += 1;
                }
                if j < chars.len() && (chars[j] == '（' || chars[j] == '(') {
                    if let Some(rel2) = chars[j + 1..].iter().position(|c| *c == '）' || *c == ')') {
                        let cend = j + 1 + rel2;
                        let raw: String = chars[j + 1..cend].iter().collect();
                        if !raw.trim().is_empty() && raw.chars().any(|c| c.is_ascii_digit()) {
                            code = Some(raw.trim().to_string());
                        }
                        i = cend + 1;
                        out.push((name.trim().to_string(), code));
                        continue;
                    }
                }
                out.push((name.trim().to_string(), code));
                i = end + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn is_code_char(c: char) -> bool {
    c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-' || c == '/'
}

/// 抽文件编号：QP-001 / QP-028FM001 / QA-WI-013 / QM-01 / QD-ML-001
fn codes_in(s: &str) -> Vec<String> {
    let chars: Vec<char> = s.chars().collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_uppercase() {
            let start = i;
            let mut j = i;
            while j < chars.len() && is_code_char(chars[j]) {
                j += 1;
            }
            // 去掉尾部不合法字符
            let mut end = j;
            while end > start && !chars[end - 1].is_ascii_digit() {
                end -= 1;
            }
            let tok: String = chars[start..end].iter().collect();
            let letters = tok.chars().filter(|c| c.is_ascii_uppercase()).count();
            let digits = tok.chars().filter(|c| c.is_ascii_digit()).count();
            // 至少 2 个字母 + 2 位数字，且形如 XX-000
            if letters >= 2 && digits >= 2 && tok.contains('-') && !tok.starts_with("GB") && !tok.starts_with("ISO") {
                let first_digit = tok.find(|c: char| c.is_ascii_digit()).unwrap_or(0);
                let prefix_letters = tok[..first_digit].chars().filter(|c| c.is_ascii_uppercase()).count();
                if prefix_letters >= 2 && prefix_letters <= 4 {
                    if !out.contains(&tok) {
                        out.push(tok.clone());
                    }
                }
            }
            i = if end > start { end } else { start + 1 };
        } else {
            i += 1;
        }
    }
    out
}

/// 只有这些前缀才是「体系文件」编号；设备编号（JC-001）、表单编号（QP-028FM001）不算引用文件
fn is_doc_code(code: &str) -> bool {
    if code.contains("FM") {
        return false; // 表单编号归「使用表单」章
    }
    let head: String = code.chars().take_while(|c| *c != '-').collect();
    matches!(head.as_str(), "QP" | "QM" | "QD" | "QA" | "WI" | "GL" | "SOP" | "SP")
}

fn block_texts(b: &Block) -> Vec<String> {
    let mut v = vec![b.text.clone()];
    if let Some(c) = &b.caption {
        v.push(c.clone());
    }
    if let Some(rows) = &b.rows {
        for r in rows {
            for c in r {
                v.push(c.clone());
            }
        }
    }
    v
}

/// 「参考文件」章所占的块区间（从该 h1 到下一个 h1）
fn ref_section(blocks: &[Block]) -> Option<(usize, usize)> {
    for (i, b) in blocks.iter().enumerate() {
        if b.kind == "h1" && canon_key(&b.text) == Some(5) {
            let mut end = i + 1;
            while end < blocks.len() && blocks[end].kind != "h1" {
                end += 1;
            }
            return Some((i, end));
        }
    }
    None
}

fn is_form_table(b: &Block) -> bool {
    if b.kind != "table" && b.kind != "sheet" {
        return false;
    }
    let cap = b.caption.clone().unwrap_or_default();
    if cap.contains("表单") || cap.contains("记录表") || cap.contains("一览表") || cap.contains("清单") {
        return true;
    }
    if codes_in(&cap).iter().any(|c| c.contains("FM")) {
        return true;
    }
    b.rows
        .as_ref()
        .and_then(|r| r.first())
        .map(|h| h.iter().any(|c| c.replace(' ', "").contains("表单编号")))
        .unwrap_or(false)
}

struct Ctx<'a> {
    blocks: &'a [Block],
}

impl<'a> Ctx<'a> {
    fn body_citations(&self, skip: Option<(usize, usize)>) -> Vec<(String, Option<String>)> {
        let mut out: Vec<(String, Option<String>)> = Vec::new();
        let mut codes: Vec<String> = Vec::new();
        for (i, b) in self.blocks.iter().enumerate() {
            if let Some((s, e)) = skip {
                if i >= s && i < e {
                    continue;
                }
            }
            let mut joined = String::new();
            for t in block_texts(b) {
                joined.push_str(&t);
                joined.push('\n');
            }
            for (name, code) in quote_pairs(&joined) {
                if !out.iter().any(|(n, _)| *n == name) {
                    out.push((name, code));
                }
            }
            for c in codes_in(&joined) {
                if !is_doc_code(&c) {
                    continue;
                }
                if !codes.contains(&c) {
                    codes.push(c);
                }
            }
        }
        for c in codes {
            if !out.iter().any(|(_, code)| code.as_deref() == Some(c.as_str())) {
                out.push((String::new(), Some(c)));
            }
        }
        out
    }
}

pub fn check(model: &DocModel) -> Report {
    let blocks = &model.blocks;
    let mut issues: Vec<Issue> = Vec::new();
    let mut seq = 0usize;
    let mut push = |level: &str, rule: &str, msg: String, detail: String, block_id: Option<String>, fix: Option<&str>| {
        seq += 1;
        issues.push(Issue {
            id: format!("i{seq}"),
            level: level.to_string(),
            rule: rule.to_string(),
            msg,
            detail,
            block_id,
            fix: fix.map(|s| s.to_string()),
        });
    };

    // ---------- R01 层级不得跳级 ----------
    let mut prev: Option<usize> = None;
    let mut first_ck = true;
    for b in blocks.iter() {
        if let Some(l) = lvl_of(&b.kind) {
            if first_ck {
                first_ck = false;
                if l != 1 && b.kind != "appendix" {
                    push("warn", "R01", format!("第 1 个标题是 {} 级，文档应以一级章开头", l), format!("《{}》", b.text), Some(b.id.clone()), None);
                }
            }
            if let Some(p) = prev {
                if l > p + 1 {
                    push(
                        "error",
                        "R01",
                        format!("章节层级跳级：上一级是 {} 级，这里是 {} 级", p, l),
                        format!("《{}》——没有 {} 就写 {}，中间必须补一级标题，或把它降为 {} 级", b.text, p, l, p + 1),
                        Some(b.id.clone()),
                        Some("level"),
                    );
                }
            }
            prev = Some(l);
        }
    }

    // ---------- R01b 编号父级必须存在（「没有 4.1 就不可能有 4.1.1」）----------
    let mut num_lvl: HashMap<String, (usize, String)> = HashMap::new();
    for b in blocks.iter() {
        if let (Some(l), Some(n)) = (lvl_of(&b.kind), num_prefix(&b.text)) {
            num_lvl.entry(n).or_insert((l, b.id.clone()));
        }
    }
    for b in blocks.iter() {
        let Some(l) = lvl_of(&b.kind) else { continue };
        let Some(n) = num_prefix(&b.text) else { continue };
        let segs: Vec<&str> = n.split('.').collect();
        if segs.len() != l {
            push(
                "error",
                "R01",
                format!("编号 {} 与标题级别 {} 级不一致", n, l),
                format!("《{}》标题级别是 {}，编号却有 {} 段；{} 级标题就该是 {} 段编号", b.text, l, segs.len(), l, l),
                Some(b.id.clone()),
                Some("level"),
            );
            continue;
        }
        if segs.len() >= 2 {
            let parent = segs[..segs.len() - 1].join(".");
            match num_lvl.get(&parent) {
                None => push(
                    "error",
                    "R01",
                    format!("没有 {} 就不可能有 {}", parent, n),
                    format!("《{}》的上级编号 {} 不存在；要么补写上位的 {} 级标题，要么点「重排编号」把它顺排成现有章节下的编号", b.text, parent, l - 1),
                    Some(b.id.clone()),
                    Some("renumber"),
                ),
                Some((pl, _)) if *pl != l - 1 => push(
                    "error",
                    "R01",
                    format!("{} 的上级 {} 不在 {} 级", n, parent, l - 1),
                    format!("《{}》上级编号 {} 是 {} 级标题，父子级别必须差 1 级", b.text, parent, pl),
                    Some(b.id.clone()),
                    Some("level"),
                ),
                _ => {}
            }
        }
    }

    // ---------- R02 七章体例 ----------
    let is_procedure = model.meta.doc_type.contains("程序") || model.meta.doc_no.contains("QP");
    let mut seen_ch: Vec<usize> = Vec::new();
    let mut order_break = false;
    let mut last = 0usize;
    for b in blocks.iter() {
        if b.kind == "h1" {
            if let Some(k) = canon_key(&b.text) {
                if !seen_ch.contains(&k) {
                    seen_ch.push(k);
                    if k < last {
                        order_break = true;
                    }
                    last = k;
                }
            }
        }
    }
    if is_procedure {
        for (i, (name, _)) in CANON.iter().enumerate() {
            if !seen_ch.contains(&i) {
                push(
                    "warn",
                    "R02",
                    format!("七章体例缺「{}」章", name),
                    "程序文件固定七章：1 目的 / 2 适用范围 / 3 职责 / 4 定义 / 5 工作程序 / 6 参考文件 / 7 使用表单".to_string(),
                    None,
                    None,
                );
            }
        }
        if order_break {
            push("warn", "R02", "七章顺序错乱".into(), "章节须按 目的→适用范围→职责→定义→工作程序→参考文件→使用表单 排列".into(), None, None);
        }
    }

    // ---------- R03 参考文件必须覆盖正文引用 ----------
    let rs = ref_section(blocks);
    let ctx = Ctx { blocks };
    let cites = ctx.body_citations(rs);
    let mut have_names: Vec<String> = Vec::new();
    let mut have_codes: Vec<String> = Vec::new();
    if let Some((s, e)) = rs {
        for b in &blocks[s..e] {
            let mut joined = String::new();
            for t in block_texts(b) {
                joined.push_str(&t);
                joined.push('\n');
            }
            for (n, c) in quote_pairs(&joined) {
                have_names.push(norm(&n));
                if let Some(c) = c {
                    have_codes.push(norm(&c));
                }
            }
            for c in codes_in(&joined) {
                have_codes.push(norm(&c));
            }
        }
    }
    let mut missing: Vec<String> = Vec::new();
    for (name, code) in &cites {
        if !name.is_empty() && norm(name) == norm(&model.meta.title) {
            continue; // 自我引用不用列
        }
        let ok_name = !name.is_empty() && have_names.iter().any(|h| *h == norm(name));
        let ok_code = code.as_ref().map(|c| have_codes.iter().any(|h| *h == norm(c))).unwrap_or(false);
        let has_any = !name.is_empty() || code.is_some();
        if has_any && !ok_name && !ok_code {
            let label = if name.is_empty() {
                code.clone().unwrap_or_default()
            } else if let Some(c) = code {
                format!("《{}》（{}）", name, c)
            } else {
                format!("《{}》", name)
            };
            missing.push(label);
        }
    }
    if rs.is_none() && !cites.is_empty() {
        push("error", "R03", "没有「参考文件」章".into(), format!("正文引用了 {} 个文件，但没有参考文件章", cites.len()), None, Some("refs"));
    } else if !missing.is_empty() {
        let shown: Vec<String> = missing.iter().take(8).cloned().collect();
        push(
            "error",
            "R03",
            format!("参考文件章漏列 {} 项正文引用", missing.len()),
            format!("漏列：{}{}", shown.join("、"), if missing.len() > 8 { " …" } else { "" }),
            rs.map(|(i, _)| blocks[i].id.clone()),
            Some("refs"),
        );
    }

    // ---------- R04 表单一号一名 ----------
    // 4.1 题注里的编号与标准名称对不上（同号异名），不论表格有几列都要报
    for b in blocks.iter() {
        if b.kind != "table" && b.kind != "sheet" {
            continue;
        }
        let cap = b.caption.clone().unwrap_or_default();
        for code in codes_in(&cap) {
            let Some((_, std_name)) = FORMS_FIX.iter().find(|(c, _)| *c == code) else { continue };
            let rest = cap.replace(&code, "");
            let shown: String = rest
                .chars()
                .filter(|c| !"{《》<>【】[]()（）:：-—_ ".contains(*c))
                .collect();
            if shown.is_empty() {
                continue;
            }
            if !shown.contains(std_name) && !std_name.contains(&shown) {
                push(
                    "warn",
                    "R04",
                    format!("表单同号异名：{}", code),
                    format!("题注写作「{}」，{} 的标准名称是《{}》，一个编号只能有一个名称", cap.trim(), code, std_name),
                    Some(b.id.clone()),
                    Some("forms"),
                );
            }
        }
    }
    for b in blocks.iter() {
        if !is_form_table(b) {
            continue;
        }
        let rows = b.rows.clone().unwrap_or_default();
        let header = rows.first().cloned().unwrap_or_default();
        let ci = header.iter().position(|h| h.replace(' ', "").contains("表单编号"));
        let ni = header
            .iter()
            .position(|h| h.replace(' ', "").contains("表单名称") || h.replace(' ', "").contains("名称"));
        match (ci, ni) {
            (Some(ci), Some(ni)) => {
                let mut by_code: Vec<(String, Vec<String>)> = Vec::new();
                let mut by_name: Vec<(String, Vec<String>)> = Vec::new();
                for r in rows.iter().skip(1) {
                    let code = r.get(ci).cloned().unwrap_or_default().replace(' ', "");
                    let name = r.get(ni).cloned().unwrap_or_default();
                    if code.is_empty() && name.is_empty() {
                        continue;
                    }
                    if !code.is_empty() {
                        match by_code.iter_mut().find(|(c, _)| *c == code) {
                            Some((_, names)) => {
                                if !name.is_empty() && !names.contains(&name) {
                                    names.push(name.clone());
                                }
                            }
                            None => by_code.push((code.clone(), if name.is_empty() { vec![] } else { vec![name.clone()] })),
                        }
                    }
                    if !name.is_empty() {
                        match by_name.iter_mut().find(|(n, _)| *n == name) {
                            Some((_, codes)) => {
                                if !code.is_empty() && !codes.contains(&code) {
                                    codes.push(code.clone());
                                }
                            }
                            None => by_name.push((name.clone(), if code.is_empty() { vec![] } else { vec![code.clone()] })),
                        }
                    }
                }
                for (code, names) in by_code.iter() {
                    if names.len() > 1 {
                        push(
                            "error",
                            "R04",
                            format!("表单同号异名：{}", code),
                            format!("{} 同时叫「{}」，一个编号只能有一个名称", code, names.join("」「")),
                            Some(b.id.clone()),
                            Some("forms"),
                        );
                    }
                }
                for (name, codes) in by_name.iter() {
                    if codes.len() > 1 {
                        push(
                            "error",
                            "R04",
                            format!("表单同名多号：《{}》", name),
                            format!("「{}」同时挂着 {}，一个名称只能有一个编号", name, codes.join("、")),
                            Some(b.id.clone()),
                            Some("forms"),
                        );
                    }
                }
                // 旧编号未合并
                for r in rows.iter().skip(1) {
                    let code = r.get(ci).cloned().unwrap_or_default().replace(' ', "");
                    if let Some((_, new)) = CODE_REMAP.iter().find(|(old, _)| *old == code) {
                        push(
                            "warn",
                            "R04",
                            format!("用了已合并的旧编号 {}", code),
                            format!("{} 已并入 {}，请统一改过来", code, new),
                            Some(b.id.clone()),
                            Some("forms"),
                        );
                    }
                }
            }
            _ => {
                push(
                    "info",
                    "R08",
                    "表单表没有「表单编号 / 表单名称」两列，无法做一号一名校验".into(),
                    "建议表头写成：序号 | 表单编号 | 表单名称 | 保存部门 | 保存期限；随文表格请另起表名，不要与使用表单混排".into(),
                    Some(b.id.clone()),
                    None,
                );
            }
        }
    }

    // ---------- R05 编号与版本写法 ----------
    let doc_no = model.meta.doc_no.clone();
    if doc_no.contains(' ') || doc_no.contains('\u{3000}') {
        push("warn", "R05", "文件编号里带空格".into(), format!("「{}」应写成 {}", doc_no, doc_no.split_whitespace().collect::<String>()), None, Some("space"));
    }
    let ver_ok = {
        let v = model.meta.version.trim();
        let chars: Vec<char> = v.chars().collect();
        (chars.len() == 2 && chars[0].is_ascii_uppercase() && chars[1].is_ascii_digit())
            || (v.contains('.') && v.chars().all(|c| c.is_ascii_digit() || c == '.'))
    };
    if !model.meta.version.trim().is_empty() && !ver_ok {
        push("warn", "R05", "版本号写法不规范".into(), format!("「{}」建议用 A0/B0/D0/F0（改版用 A1、B1）或 1.0", model.meta.version), None, None);
    }
    let expect: &[&str] = if model.meta.doc_type.contains("作业指导") || model.meta.doc_type.contains("规范") {
        &["QA-WI", "QD-WI", "WI"]
    } else if model.meta.doc_type.contains("制度") {
        &["QD-GL", "GL"]
    } else if model.meta.doc_type.contains("目录") || model.meta.doc_type.contains("清单") {
        &["QD-ML", "QM", "QP"]
    } else {
        &["QP", "QM"]
    };
    if !doc_no.trim().is_empty() && !expect.iter().any(|p| doc_no.contains(p)) {
        push("warn", "R05", "编号前缀与文件类型不符".into(), format!("「{}」是{}，编号前缀习惯用 {}", doc_no, model.meta.doc_type, expect.join(" / ")), None, None);
    }

    // ---------- R06 标题写成整句话 ----------
    for b in blocks.iter() {
        if let Some(_l) = lvl_of(&b.kind) {
            if b.kind == "appendix" {
                continue;
            }
            let t = b.text.trim();
            let n = t.chars().count();
            if n > 40 || t.ends_with('。') || t.ends_with('；') || t.ends_with('，') {
                push(
                    "warn",
                    "R06",
                    "标题像正文长句".into(),
                    format!("《{}》{} 字且以标点结尾，应是正文段落被标成了标题；标题只写名词性短句", t, n),
                    Some(b.id.clone()),
                    Some("demote"),
                );
            }
        }
    }

    // ---------- R07 空章 ----------
    for (i, b) in blocks.iter().enumerate() {
        if b.kind != "h1" {
            continue;
        }
        let mut has = false;
        for nb in blocks.iter().skip(i + 1) {
            if nb.kind == "h1" || nb.kind == "appendix" {
                break;
            }
            let empty = nb.text.trim().is_empty()
                && nb.rows.as_ref().map(|r| r.iter().all(|row| row.iter().all(|c| c.trim().is_empty()))).unwrap_or(true)
                && nb.flow.is_none();
            if !empty {
                has = true;
                break;
            }
        }
        if !has {
            push("warn", "R07", format!("「{}」章是空的", b.text), "一级章下面没有内容，审核时会被判为形式文件".into(), Some(b.id.clone()), None);
        }
    }

    // ---------- R09 章节内容过薄（程序文件）----------
    if is_procedure {
        let mut i = 0;
        while i < blocks.len() {
            if blocks[i].kind == "h1" {
                let mut end = i + 1;
                while end < blocks.len() && blocks[end].kind != "h1" {
                    end += 1;
                }
                let chars: usize = blocks[i + 1..end]
                    .iter()
                    .map(|b| b.text.chars().count() + b.rows.as_ref().map(|r| r.iter().flatten().map(|c| c.chars().count()).sum::<usize>()).unwrap_or(0))
                    .sum();
                let key = canon_key(&blocks[i].text);
                let need = match key {
                    Some(0) => 40,
                    Some(1) => 30,
                    Some(2) => 80,
                    Some(4) => 600,
                    Some(6) => 30,
                    _ => 0,
                };
                if need > 0 && chars < need {
                    push(
                        "warn",
                        "R09",
                        format!("「{}」内容过薄（{} 字）", blocks[i].text, chars),
                        format!("建议不少于 {} 字：目的写清依据与要解决的问题，工作程序按 5.1/5.2/5.3 分步写到可执行", need),
                        Some(blocks[i].id.clone()),
                        None,
                    );
                }
                i = end;
            } else {
                i += 1;
            }
        }
    }

    let errors = issues.iter().filter(|i| i.level == "error").count();
    let warns = issues.iter().filter(|i| i.level == "warn").count();
    let infos = issues.iter().filter(|i| i.level == "info").count();
    let score = (100i32 - errors as i32 * 8 - warns as i32 * 3 - infos as i32).max(0);
    Report { issues, errors, warns, infos, score }
}

// ---------------- 一键修复 ----------------

fn set_heading_level(b: &mut Block, l: usize) {
    b.kind = match l {
        1 => "h1",
        2 => "h2",
        3 => "h3",
        _ => "h4",
    }
    .to_string();
}

/// 按 fixes 里勾选的动作就地修复模型，返回修掉的条目数
pub fn autofix(model: &mut DocModel, fixes: &[String]) -> usize {
    let mut done = 0usize;
    let want = |k: &str| fixes.iter().any(|f| f == k || f == "all");

    if want("level") {
        let mut prev = 0usize;
        for b in model.blocks.iter_mut() {
            if let Some(l) = lvl_of(&b.kind) {
                if b.kind == "appendix" {
                    prev = 1;
                    continue;
                }
                if prev > 0 && l > prev + 1 {
                    set_heading_level(b, prev + 1);
                    done += 1;
                }
                prev = lvl_of(&b.kind).unwrap_or(1);
            }
        }
    }

    if want("renumber") {
        let mut cnt = [0usize; 5];
        for b in model.blocks.iter_mut() {
            let Some(l) = lvl_of(&b.kind) else { continue };
            if b.kind == "appendix" {
                continue;
            }
            let Some(old) = num_prefix(&b.text) else { continue };
            if l > 4 {
                continue;
            }
            cnt[l] += 1;
            for d in (l + 1)..=4 {
                cnt[d] = 0;
            }
            if cnt[1..l].iter().any(|c| *c == 0) {
                // 上位编号还没开始（首个标题不是一级章），只补本级
                continue;
            }
            let new_num = (1..=l).map(|d| cnt[d].to_string()).collect::<Vec<_>>().join(".");
            if new_num != old {
                let title = strip_num(&b.text);
                b.text = format!("{} {}", new_num, title);
                done += 1;
            }
        }
    }

    if want("demote") {
        for b in model.blocks.iter_mut() {
            if lvl_of(&b.kind).is_some() && b.kind != "appendix" {
                let t = b.text.trim().to_string();
                let n = t.chars().count();
                if n > 40 || t.ends_with('。') || t.ends_with('；') || t.ends_with('，') {
                    b.kind = "p".to_string();
                    b.text = t;
                    done += 1;
                }
            }
        }
    }

    if want("space") {
        let cleaned = model.meta.doc_no.split_whitespace().collect::<String>();
        if cleaned != model.meta.doc_no {
            model.meta.doc_no = cleaned;
            done += 1;
        }
        for b in model.blocks.iter_mut() {
            if b.kind == "table" || b.kind == "sheet" {
                if let Some(rows) = b.rows.as_mut() {
                    for r in rows.iter_mut() {
                        for c in r.iter_mut() {
                            if c.contains(' ') && codes_in(c).len() == 1 && !c.contains('《') {
                                let n = c.replace(' ', "");
                                if n != *c {
                                    *c = n;
                                    done += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if want("forms") {
        // 题注里的同号异名 → 改成该编号的标准名称
        for b in model.blocks.iter_mut() {
            if b.kind != "table" && b.kind != "sheet" {
                continue;
            }
            let Some(cap) = b.caption.clone() else { continue };
            for code in codes_in(&cap) {
                let Some((_, std_name)) = FORMS_FIX.iter().find(|(c, _)| *c == code) else { continue };
                let shown: String = cap
                    .replace(&code, "")
                    .chars()
                    .filter(|c| !"{《》<>【】[]()（）:：-—_ ".contains(*c))
                    .collect();
                if shown.is_empty() || shown.contains(std_name) || std_name.contains(&shown) {
                    continue;
                }
                let prefix = cap.split(&code).next().unwrap_or("").trim().to_string();
                let new_cap = if prefix.is_empty() {
                    format!("{} {}", code, std_name)
                } else {
                    format!("{} {} {}", prefix, code, std_name)
                };
                b.caption = Some(new_cap);
                done += 1;
                break;
            }
        }
        for b in model.blocks.iter_mut() {
            if !is_form_table(b) {
                continue;
            }
            let header = b.rows.as_ref().and_then(|r| r.first()).cloned().unwrap_or_default();
            let ci = header.iter().position(|h| h.replace(' ', "").contains("表单编号"));
            let ni = header.iter().position(|h| h.replace(' ', "").contains("表单名称"));
            let (Some(ci), Some(ni)) = (ci, ni) else { continue };
            if let Some(rows) = b.rows.as_mut() {
                for r in rows.iter_mut().skip(1) {
                    let mut code = r.get(ci).cloned().unwrap_or_default().replace(' ', "");
                    let name = r.get(ni).cloned().unwrap_or_default();
                    if let Some((_, new)) = CODE_REMAP.iter().find(|(old, _)| *old == code) {
                        code = new.to_string();
                    }
                    // 名称定编号：同一编号的标准名称优先
                    if let Some((std_code, _)) = FORMS_FIX.iter().find(|(_, std_name)| !name.is_empty() && name.trim() == *std_name) {
                        code = std_code.to_string();
                    }
                    if !code.is_empty() && r.len() > ci {
                        if r[ci] != code {
                            r[ci] = code;
                            done += 1;
                        }
                    }
                }
            }
        }
    }

    if want("refs") {
        let blocks_snapshot = model.blocks.clone();
        let rs = ref_section(&blocks_snapshot);
        let ctx = Ctx { blocks: &blocks_snapshot };
        let cites = ctx.body_citations(rs);
        // 先算已有，再算缺的
        let mut have_names: Vec<String> = Vec::new();
        let mut have_codes: Vec<String> = Vec::new();
        if let Some((s, e)) = rs {
            for b in &blocks_snapshot[s..e] {
                let mut joined = String::new();
                for t in block_texts(b) {
                    joined.push_str(&t);
                    joined.push('\n');
                }
                for (n, c) in quote_pairs(&joined) {
                    have_names.push(norm(&n));
                    if let Some(c) = c {
                        have_codes.push(norm(&c));
                    }
                }
                for c in codes_in(&joined) {
                    have_codes.push(norm(&c));
                }
            }
        }
        let mut add: Vec<String> = Vec::new();
        for (name, code) in &cites {
            if !name.is_empty() && norm(name) == norm(&model.meta.title) {
                continue;
            }
            let ok_name = !name.is_empty() && have_names.iter().any(|h| *h == norm(name));
            let ok_code = code.as_ref().map(|c| have_codes.iter().any(|h| *h == norm(c))).unwrap_or(false);
            if !ok_name && !ok_code {
                let label = if name.is_empty() {
                    code.clone().unwrap_or_default()
                } else if let Some(c) = code {
                    format!("《{}》（{}）", name, c)
                } else {
                    format!("《{}》", name)
                };
                if !label.is_empty() && !add.contains(&label) {
                    add.push(label);
                }
            }
        }
        if !add.is_empty() {
            let new_blocks: Vec<Block> = add
                .iter()
                .map(|t| Block {
                    id: format!("fix{}", t.len() * 7 + t.chars().next().map(|c| c as usize).unwrap_or(0)),
                    kind: "p".to_string(),
                    text: t.clone(),
                    caption: None,
                    rows: None,
                    ordered: None,
                    list_style: None,
                    flow: None,
                    col_widths: None,
                    row_heights: None,
                    table_width: None,
                    sheet_name: None,
                    font_family: None,
                    font_size: None,
                })
                .collect();
            match rs {
                Some((s, e)) => {
                    let mut next = model.blocks[..e].to_vec();
                    // 插在原有条目之后，但不要插到下一章里
                    next.extend(new_blocks);
                    next.extend_from_slice(&model.blocks[e..]);
                    model.blocks = next;
                    let _ = s;
                }
                None => {
                    let h = Block {
                        id: "fixrefh".into(),
                        kind: "h1".into(),
                        text: "参考文件".into(),
                        caption: None,
                        rows: None,
                        ordered: None,
                        list_style: None,
                        flow: None,
                        col_widths: None,
                        row_heights: None,
                        table_width: None,
                        sheet_name: None,
                        font_family: None,
                        font_size: None,
                    };
                    model.blocks.push(h);
                    model.blocks.extend(new_blocks);
                }
            }
            done += add.len();
        }
    }

    done
}
