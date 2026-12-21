//! 条款库：新版《医疗器械生产质量管理规范》（2025 年第 107 号）与 ISO 13485:2016
//! 的编写要点，按章分组，供起草时检索、插入、对照。

const CLAUSES: &str = include_str!("../assets/clauses.json");

#[tauri::command]
pub fn clause_library() -> String {
    CLAUSES.to_string()
}
