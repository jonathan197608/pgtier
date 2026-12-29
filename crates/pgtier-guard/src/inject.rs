use crate::token::{self, Tok};

/// 注入分级。业务侧只对 `Blocked` 硬拒，`Suspicious` 记指标、不拦（fail-open 口径）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InjectLevel {
    Clean,
    Suspicious,
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InjectVerdict {
    pub level: InjectLevel,
    pub reason: Reason,
}

impl InjectVerdict {
    pub fn is_blocked(&self) -> bool {
        self.level == InjectLevel::Blocked
    }
    pub const fn clean() -> Self {
        Self {
            level: InjectLevel::Clean,
            reason: Reason::None,
        }
    }
    fn suspicious(r: Reason) -> Self {
        Self {
            level: InjectLevel::Suspicious,
            reason: r,
        }
    }
    fn blocked(r: Reason) -> Self {
        Self {
            level: InjectLevel::Blocked,
            reason: r,
        }
    }
}

/// 稳定原因码：写进日志与 `sql_hits`，不改文案只加枚举。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    None,
    /// 多语句（`;` 分隔）
    MultiStatement,
    /// DDL（默认拒，白名单命令另走 §5.3 的 DDL 出口）
    Ddl,
    /// 注释切断关键字（`SEL/**/ECT`、`--` 续行拼接）
    CommentSplit,
    /// 明文口令 / 危险函数（`pg_sleep`、`dblink`、`lo_import` 一类）
    DangerousFunction,
    /// 语句过长
    TooLong,
    /// 不可判定（解析失败）
    Unparsable,
}

impl Reason {
    /// 稳定字符串码，供指标与告警去重。
    pub fn code(&self) -> &'static str {
        match self {
            Reason::None => "none",
            Reason::MultiStatement => "multi_statement",
            Reason::Ddl => "ddl",
            Reason::CommentSplit => "comment_split",
            Reason::DangerousFunction => "dangerous_function",
            Reason::TooLong => "too_long",
            Reason::Unparsable => "unparsable",
        }
    }
}

/// 网关自己发起的内部语句（建槽、促升、补导、清空）不受本判定约束：
/// 它们由 [`crate::analyze()`] 产出的 AST 重新生成，客户端文本不参与拼接。
pub fn check(sql: &str) -> InjectVerdict {
    if sql.len() > 1024 * 1024 {
        return InjectVerdict::blocked(Reason::TooLong);
    }
    let toks = token::lex(sql);
    let stmts = token::statement_count(&toks);

    if stmts > 1 {
        // 多语句：`;` 在字符串/注释内已被词法吃掉，这里剩下的都是真分隔符
        return InjectVerdict::blocked(Reason::MultiStatement);
    }
    if stmts == 0 {
        return InjectVerdict::suspicious(Reason::Unparsable);
    }

    // 注释切断：同一关键字被注释劈成两段（`SEL/**/ECT`），或 `--` 后接关键字续行
    if token::has_comment(&toks) && comment_interleaves_word(&toks) {
        return InjectVerdict::blocked(Reason::CommentSplit);
    }

    // DDL：默认拒；`tmp_*` 受控 CTAS 与非级联 DROP 由白名单放行，
    //                 这里只标记，放行判断在 `pgtier::route::rewrite`。
    if let Some(first) = first_keyword(&toks) {
        if matches!(
            first.as_str(),
            "CREATE" | "ALTER" | "DROP" | "TRUNCATE" | "COMMENT" | "GRANT" | "REVOKE"
        ) {
            return InjectVerdict::blocked(Reason::Ddl);
        }
    }

    if has_dangerous_function(&toks) {
        return InjectVerdict::suspicious(Reason::DangerousFunction);
    }

    InjectVerdict::clean()
}

fn comment_interleaves_word(toks: &[Tok]) -> bool {
    // 形如 `Word Comment Word`，且两段拼起来是关键字片段（`SEL` + `ECT`）
    toks.windows(3).any(|w| {
        matches!(
            (&w[0], &w[1], &w[2]),
            (Tok::Word(a), Tok::Comment, Tok::Word(b))
                if a.chars().all(|c| c.is_ascii_alphabetic())
                    && b.chars().all(|c| c.is_ascii_alphabetic())
                    && is_keyword_fragment(a, b)
        )
    })
}

fn is_keyword_fragment(a: &str, b: &str) -> bool {
    let joined = format!("{}{}", a.to_ascii_uppercase(), b.to_ascii_uppercase());
    matches!(
        joined.as_str(),
        "SELECT" | "INSERT" | "UPDATE" | "DELETE" | "UNION" | "EXECUTE" | "INFORMATIONSCHEMA"
    )
}

fn first_keyword(toks: &[Tok]) -> Option<String> {
    toks.iter().find_map(|t| match t {
        Tok::Word(w) => Some(w.to_ascii_uppercase()),
        _ => None,
    })
}

fn has_dangerous_function(toks: &[Tok]) -> bool {
    const BAD: &[&str] = &[
        "pg_sleep",
        "dblink",
        "lo_import",
        "lo_export",
        "pg_read_file",
        "pg_read_binary_file",
        "pg_ls_dir",
        "copy",
        "set_config",
    ];
    toks.windows(2).any(|w| {
        matches!((&w[0], &w[1]), (Tok::Word(f), Tok::Punct('(')) if {
            let f = f.to_ascii_lowercase();
            BAD.contains(&f.as_str())
        })
    })
}
