use crate::token::{self, Tok};

/// 归一化：折叠空白、统一关键字小写、去掉注释、字符串换成占位符。
///
/// 归一化只为「同形状语句归并」服务（`sql_hits` / `leaf_hits` 的键），
/// **不参与改写**——改写永远基于 AST。
pub fn normalize(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len());
    for t in token::lex(sql) {
        match t {
            Tok::Word(w) => {
                out.push_str(&w.to_ascii_lowercase());
                out.push(' ');
            }
            Tok::Number(_) => out.push_str("?n "),
            Tok::Str(_) => out.push_str("?s "),
            Tok::Param(_) => out.push_str("?p "),
            Tok::Punct(c) => {
                out.push(c);
                out.push(' ');
            }
            Tok::Comment => {}
        }
    }
    out.trim_end().to_string()
}

/// `blake3` 指纹（32 字节）。对归一化文本取哈希，忽略注释与空白差异。
pub fn fingerprint(sql: &str) -> [u8; 32] {
    let n = normalize(sql);
    *blake3::hash(n.as_bytes()).as_bytes()
}

/// 指纹的十六进制形式（日志与 `audit --json` 用）。
pub fn fingerprint_hex(sql: &str) -> String {
    blake3::hash(normalize(sql).as_bytes()).to_hex().to_string()
}
