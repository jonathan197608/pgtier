use std::fmt;

/// 分析期的错误。对外只暴露「解析失败」与「不可判定」两类——
/// 拒写的判定（DDL、多语句、注入）走 [`crate::inject::InjectVerdict`]，不走这里。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardError {
    /// `sqlparser` 解析失败（原文已在解析前做过长度与编码校验）。
    Parse(String),
    /// 语句为空（只有空白或注释）。
    EmptyStatement,
    /// 超出 `MAX_STMT_BYTES` 或 `MAX_ROWS` 一类静态护栏。
    LimitExceeded {
        what: &'static str,
        limit: usize,
        actual: usize,
    },
}

impl fmt::Display for GuardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GuardError::Parse(e) => write!(f, "sql parse failed: {e}"),
            GuardError::EmptyStatement => write!(f, "empty statement"),
            GuardError::LimitExceeded {
                what,
                limit,
                actual,
            } => {
                write!(f, "{what} exceeds limit {limit} (actual {actual})")
            }
        }
    }
}

impl std::error::Error for GuardError {}

impl From<sqlparser::parser::ParserError> for GuardError {
    fn from(e: sqlparser::parser::ParserError) -> Self {
        GuardError::Parse(e.to_string())
    }
}
