//! 极简词法扫描：只做「关键字 / 表名 / 分隔符 / 注释」四件事。
//!
//! 为什么不用 AST 遍历：`sqlparser` 的 `visitor` 特性会引入 `sqlparser_derive`
//! 依赖，而本 crate 的发布约束是「只依赖 `sqlparser` + `blake3`」。这里的扫描器
//! 只服务于两个便宜的判断——**语句条数**与**粗表清单**；任何需要精确语义的地方
//! （改写、谓词定位）都走 AST（[`crate::analyze()`]）。
//!
//! 已知限制（够用即止，遇到就补）：
//! - 不解析 dollar-quoted 字符串（`$$…$$`），出现即按普通符号处理；
//! - 块注释不处理嵌套（PG 允许嵌套，生产中极罕见）；
//! - 表名只取 `FROM / JOIN / INTO / UPDATE / TABLE` 后的第一段限定名。

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tok {
    /// 标识符或关键字（已按调用方需要保留原始大小写）
    Word(String),
    /// 数字字面量
    Number(String),
    /// 标点（含 `.` `(` `)` `,` `;` `*` `=` 等）
    Punct(char),
    /// 字符串字面量（内容已剥离引号）
    Str(String),
    /// 参数占位符 `$n`
    Param(u32),
    /// 注释（保留占位，便于「注释里藏关键字」这类判定）
    Comment,
}

pub fn lex(sql: &str) -> Vec<Tok> {
    let b: Vec<char> = sql.chars().collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < b.len() {
        let c = b[i];
        match c {
            c if c.is_whitespace() => i += 1,
            '-' if i + 1 < b.len() && b[i + 1] == '-' => {
                i += 2;
                while i < b.len() && b[i] != '\n' {
                    i += 1;
                }
                out.push(Tok::Comment);
            }
            '/' if i + 1 < b.len() && b[i + 1] == '*' => {
                i += 2;
                while i + 1 < b.len() && !(b[i] == '*' && b[i + 1] == '/') {
                    i += 1;
                }
                i = (i + 2).min(b.len());
                out.push(Tok::Comment);
            }
            '\'' => {
                i += 1;
                let mut s = String::new();
                while i < b.len() {
                    if b[i] == '\'' {
                        if i + 1 < b.len() && b[i + 1] == '\'' {
                            s.push('\'');
                            i += 2;
                            continue;
                        }
                        i += 1;
                        break;
                    }
                    s.push(b[i]);
                    i += 1;
                }
                out.push(Tok::Str(s));
            }
            '"' => {
                i += 1;
                let mut s = String::new();
                while i < b.len() && b[i] != '"' {
                    s.push(b[i]);
                    i += 1;
                }
                i = (i + 1).min(b.len());
                out.push(Tok::Word(s));
            }
            '$' => {
                let mut j = i + 1;
                let mut n = String::new();
                while j < b.len() && b[j].is_ascii_digit() {
                    n.push(b[j]);
                    j += 1;
                }
                if n.is_empty() {
                    out.push(Tok::Punct('$'));
                    i += 1;
                } else {
                    out.push(Tok::Param(n.parse().unwrap_or(0)));
                    i = j;
                }
            }
            c if c.is_ascii_digit() => {
                let mut j = i;
                let mut n = String::new();
                while j < b.len() && (b[j].is_ascii_digit() || b[j] == '.' || b[j] == '_') {
                    n.push(b[j]);
                    j += 1;
                }
                out.push(Tok::Number(n));
                i = j;
            }
            c if c.is_alphanumeric() || c == '_' => {
                let mut j = i;
                let mut w = String::new();
                while j < b.len() && (b[j].is_alphanumeric() || b[j] == '_') {
                    w.push(b[j]);
                    j += 1;
                }
                out.push(Tok::Word(w));
                i = j;
            }
            other => {
                out.push(Tok::Punct(other));
                i += 1;
            }
        }
    }
    out
}

/// 语句条数：按顶层 `;` 切分，忽略「只有注释/空白」的段。
pub fn statement_count(toks: &[Tok]) -> usize {
    let mut n = 0usize;
    let mut cur_has_content = false;
    for t in toks {
        match t {
            Tok::Punct(';') => {
                if cur_has_content {
                    n += 1;
                    cur_has_content = false;
                }
            }
            Tok::Comment => {}
            _ => cur_has_content = true,
        }
    }
    if cur_has_content {
        n += 1;
    }
    n
}

/// 粗表清单：`FROM / JOIN / INTO / UPDATE / TABLE` 后的第一段限定名。
/// 结果去重、保持出现顺序；`(`、`SELECT`、`LATERAL` 一类紧随其后视为子查询，跳过。
pub fn relations(toks: &[Tok]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < toks.len() {
        let is_kw = matches!(&toks[i], Tok::Word(w) if matches!(
            w.to_ascii_uppercase().as_str(),
            "FROM" | "JOIN" | "INTO" | "UPDATE" | "TABLE"
        ));
        if !is_kw {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        // 跳过一个可选的 ONLY / LATERAL
        if let Some(Tok::Word(w)) = toks.get(j) {
            if w.eq_ignore_ascii_case("ONLY") || w.eq_ignore_ascii_case("LATERAL") {
                j += 1;
            }
        }
        let mut name = String::new();
        match toks.get(j) {
            Some(Tok::Word(w)) => {
                let up = w.to_ascii_uppercase();
                if up == "SELECT" || up == "VALUES" {
                    i = j + 1;
                    continue;
                }
                name.push_str(w);
                j += 1;
                while matches!(toks.get(j), Some(Tok::Punct('.'))) {
                    if let Some(Tok::Word(w2)) = toks.get(j + 1) {
                        name.push('.');
                        name.push_str(w2);
                        j += 2;
                    } else {
                        break;
                    }
                }
            }
            // `FROM (`：子查询，跳过
            _ => {
                i = j + 1;
                continue;
            }
        }
        if !name.is_empty() && !out.iter().any(|x| x == &name) {
            out.push(name);
        }
        i = j;
    }
    out
}

/// 是否出现过注释（用于「注释切断关键字」这类注入手法）。
pub fn has_comment(toks: &[Tok]) -> bool {
    toks.iter().any(|t| matches!(t, Tok::Comment))
}
