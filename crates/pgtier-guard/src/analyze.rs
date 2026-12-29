use sqlparser::ast::Statement;
use sqlparser::dialect::PostgreSqlDialect;
use sqlparser::parser::Parser;

use crate::error::GuardError;
use crate::fingerprint::fingerprint;
use crate::token;

/// 语句形状。只区分「网关行为不同」的几类；其余一律 `Other`（透传不改写）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatementKind {
    /// `SELECT`（含 `WITH … SELECT`）
    Select,
    /// `INSERT`（含 `INSERT … ON CONFLICT`）
    Insert,
    /// `UPDATE`
    Update,
    /// `DELETE`
    Delete,
    /// DDL（`CREATE/ALTER/DROP/TRUNCATE/COMMENT/GRANT/REVOKE`）：默认一律拒，只有白名单命令放行
    Ddl,
    /// 事务控制、`SET`、`SHOW`、`EXPLAIN` 等：透传
    Other,
}

/// 一次分析的结果。字段都是「改写要用到的最小集」。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Analyze {
    pub kind: StatementKind,
    /// 语句条数；>1 即拒（扩展协议下客户端一条语句只能是一条）
    pub statements: usize,
    /// 粗表清单（`schema.table` 或 `table`），供 class 校验与写目标定位
    pub tables: Vec<String>,
    /// 归一化 SQL 的指纹（`blake3`），供 `pgtier_stats` 归并
    pub fingerprint: [u8; 32],
    /// 是否带 `id` 谓词（骨架阶段用词法粗判，精确判定在改写阶段用 AST 完成）
    pub has_id_predicate: bool,
    /// 是否出现注释（供注入分级）
    pub has_comment: bool,
}

/// 解析 + 形状判定。**不做**注入判定（见 [`crate::check`]）。
pub fn analyze(sql: &str) -> Result<Analyze, GuardError> {
    if sql.trim().is_empty() {
        return Err(GuardError::EmptyStatement);
    }
    let dialect = PostgreSqlDialect {};
    let statements = Parser::parse_sql(&dialect, sql)?;
    let toks = token::lex(sql);
    let stmt_count = token::statement_count(&toks);

    let kind = match statements.first() {
        None => StatementKind::Other,
        Some(s) => classify(s),
    };
    let mut tables = token::relations(&toks);
    tables.retain(|t| !t.is_empty());

    let has_id_predicate = toks.windows(2).any(|w| {
        matches!(&w[0], token::Tok::Word(x) if x.eq_ignore_ascii_case("id"))
            && matches!(&w[1], token::Tok::Punct('='))
    });

    Ok(Analyze {
        kind,
        statements: stmt_count.max(statements.len()),
        tables,
        fingerprint: fingerprint(sql),
        has_id_predicate,
        has_comment: token::has_comment(&toks),
    })
}

fn classify(stmt: &Statement) -> StatementKind {
    match stmt {
        Statement::Query(_) => StatementKind::Select,
        Statement::Insert(_) => StatementKind::Insert,
        Statement::Update { .. } => StatementKind::Update,
        Statement::Delete(_) => StatementKind::Delete,
        // DDL 分支的变体名在 sqlparser 各小版本间会调整（`Drop` / `Truncate` 曾是
        // 元组变体），所以这里用 Display 的首关键字判定，避免版本锁死。
        _ => classify_by_keyword(&stmt.to_string()),
    }
}

fn classify_by_keyword(text: &str) -> StatementKind {
    let head = text
        .trim_start()
        .split(|c: char| c.is_whitespace() || c == '(')
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    match head.as_str() {
        "CREATE" | "ALTER" | "DROP" | "TRUNCATE" | "COMMENT" | "GRANT" | "REVOKE" | "VACUUM"
        | "ANALYZE" | "REINDEX" | "REFRESH" => StatementKind::Ddl,
        "WITH" => StatementKind::Select,
        _ => StatementKind::Other,
    }
}
