use pgtier_guard::{analyze, check, fingerprint_hex, InjectLevel, Reason, StatementKind};

#[test]
fn plain_select_is_clean() {
    let v = check("select id, at from t_main where id = $1");
    assert_eq!(v.level, InjectLevel::Clean);
    assert_eq!(v.reason, Reason::None);
}

#[test]
fn multi_statement_is_blocked() {
    let v = check("select 1; drop table t_main");
    assert_eq!(v.level, InjectLevel::Blocked);
    assert_eq!(v.reason, Reason::MultiStatement);
}

#[test]
fn ddl_is_blocked() {
    assert_eq!(check("drop table t_main").reason, Reason::Ddl);
    assert_eq!(check("truncate only t_main").reason, Reason::Ddl);
    assert_eq!(
        check("alter table t_main add column x int").reason,
        Reason::Ddl
    );
}

#[test]
fn comment_split_keyword_is_blocked() {
    // `SEL/**/ECT` 这类把关键字劈开的经典手法
    let v = check("SEL/**/ECT 1");
    assert_eq!(v.level, InjectLevel::Blocked);
    assert_eq!(v.reason, Reason::CommentSplit);
}

#[test]
fn dangerous_function_is_suspicious_not_blocked() {
    let v = check("select pg_sleep(10)");
    assert_eq!(v.level, InjectLevel::Suspicious);
    assert_eq!(v.reason, Reason::DangerousFunction);
}

#[test]
fn semicolon_inside_string_is_not_multi_statement() {
    let v = check("select id from t_main where memo = 'a;b'");
    assert_eq!(v.level, InjectLevel::Clean);
}

#[test]
fn analyze_classifies_shape_and_tables() {
    let a = analyze("insert into t_main (id) values ($1) on conflict (id) do nothing").unwrap();
    assert_eq!(a.kind, StatementKind::Insert);
    assert_eq!(a.statements, 1);
    assert!(a.tables.iter().any(|t| t == "t_main"));

    let a = analyze("update only t_main_qs0 set status = $2 where id = $1").unwrap();
    assert_eq!(a.kind, StatementKind::Update);
    assert!(a.tables.iter().any(|t| t == "t_main_qs0"));

    let a = analyze("delete from t_main where id = $1").unwrap();
    assert_eq!(a.kind, StatementKind::Delete);
}

#[test]
fn analyze_flags_id_predicate_and_comment() {
    let a = analyze("select * from t_main where id = $1").unwrap();
    assert!(a.has_id_predicate);
    assert!(!a.has_comment);

    let a = analyze("select * from t_main -- note\n").unwrap();
    assert!(a.has_comment);
}

#[test]
fn fingerprint_ignores_whitespace_and_comments() {
    let a = fingerprint_hex("select id from t_main where id = $1");
    let b = fingerprint_hex("SELECT  id\nFROM t_main WHERE id=$1 -- x");
    assert_eq!(a, b);
}
