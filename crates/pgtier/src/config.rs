//! 业务面配置（方案 §5.4 / 附录 A.2）。
//!
//! 规则：
//! - **业务面缺项跑不起来**：`schema`、`app_role`、`role_rw/ro`、`families`、`classes`
//!   缺失即 `Error::Config`；
//! - 业务面留业务仓库，随库发版（`PGTIER_CONF` 指向 JSON 文件或直接给内联 JSON）；
//! - 部署面（地址、端口、库名、账号、开关）只走环境变量，见 [`Deploy`]。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::conf::env;
use crate::error::Error;
use crate::quarter::Quarter;

/// A/B 分类。`A` 建槽池；`B` 不建，越线自动升 A（单向）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Class {
    A,
    B,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Switch {
    /// 打开：走网关端点
    #[default]
    On,
    /// 关闭：完全旁路，等同未接入
    Off,
}

impl Switch {
    pub fn parse(s: &str) -> Self {
        if s.eq_ignore_ascii_case("on") || s == "1" || s.eq_ignore_ascii_case("true") {
            Switch::On
        } else {
            Switch::Off
        }
    }
}

/// 业务面：与库绑定，随库发版。默认全空（开源门禁：crate 内不含真实表名）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// 受管表所在 schema，季表同 schema
    pub schema: String,
    /// 唯一登录账号：`pgtier` 与 `duck` 身份、季表 owner
    pub app_role: String,
    /// 派生的 `NOLOGIN` 虚拟账号（主库池 `SET ROLE` 进来）
    pub role_rw: String,
    /// 派生的 `NOLOGIN` 虚拟账号（从库池 `SET ROLE` 进来）
    pub role_ro: String,
    /// 受管族根名（拼接写目标的唯一来源）
    pub families: Vec<String>,
    /// 源表 → class（未登记即 `0A000`）
    pub classes: BTreeMap<String, Class>,
    /// 历史区产片起点，如 `23q1`
    pub plan_start_quarter: String,
    /// 在库窗口 N（含当季），缺省取内置默认 4
    #[serde(default)]
    pub in_library_quarters: Option<u8>,
    /// 在库季上界（雪花号时间位移）；缺省由 `quarter_bounds` 自算
    #[serde(default)]
    pub id_window_upper: Option<i64>,

    #[serde(skip)]
    pub deploy: Deploy,
}

impl Config {
    /// 从 `PGTIER_CONF` + 部署环境变量装配。
    pub fn from_env() -> Result<Self, Error> {
        let raw = std::env::var(env::PGTIER_CONF).map_err(|_| {
            Error::Config(format!("{} 未设置（业务面必须显式给出）", env::PGTIER_CONF))
        })?;
        let text = if raw.trim_start().starts_with('{') {
            raw
        } else {
            std::fs::read_to_string(&raw)
                .map_err(|e| Error::Config(format!("读 {} 失败: {e}", raw)))?
        };
        let mut cfg: Config = serde_json::from_str(&text)
            .map_err(|e| Error::Config(format!("PGTIER_CONF 解析失败: {e}")))?;
        cfg.deploy = Deploy::from_env();
        cfg.validate()?;
        Ok(cfg)
    }

    /// 业务面必填项校验；缺项直接拒装。
    pub fn validate(&self) -> Result<(), Error> {
        if self.schema.is_empty() {
            return Err(Error::Config("schema 为空".into()));
        }
        if self.app_role.is_empty() || self.role_rw.is_empty() || self.role_ro.is_empty() {
            return Err(Error::Config(
                "app_role / role_rw / role_ro 必须全部给出".into(),
            ));
        }
        if self.families.is_empty() {
            return Err(Error::Config("families 为空".into()));
        }
        if self.classes.is_empty() {
            return Err(Error::Config("classes 为空".into()));
        }
        Quarter::parse(&self.plan_start_quarter).ok_or_else(|| {
            Error::Config(format!(
                "plan_start_quarter 非法: {}",
                self.plan_start_quarter
            ))
        })?;
        Ok(())
    }

    pub fn start_quarter(&self) -> Quarter {
        Quarter::parse(&self.plan_start_quarter).expect("validate() 已校验")
    }

    /// A 类源表清单（建槽池的对象）。
    pub fn a_class(&self) -> Vec<&str> {
        self.classes
            .iter()
            .filter(|(_, c)| **c == Class::A)
            .map(|(k, _)| k.as_str())
            .collect()
    }

    /// 该源表是否已登记；未登记即写侧 `0A000`。
    pub fn class_of(&self, table: &str) -> Option<Class> {
        self.classes.get(table).copied()
    }
}

/// 部署面：只走环境变量。
#[derive(Debug, Clone, Default)]
pub struct Deploy {
    pub host: String,
    pub port: u16,
    pub port_ro: u16,
    pub db: String,
    pub db_his: String,
    pub user: String,
    pub user_other: String,
    pub app: String,
    pub switch: Switch,
    /// 季表切表开关：建壳落表那一批翻 `on`，此前只空跑
    pub quarter_split: Switch,
    /// 注入检测开关（可关，便于定位误报）
    pub sqli_check: Switch,
    /// 端点 socket 目录（Unix socket，不绑 TCP）
    pub socket_dir: String,
}

impl Deploy {
    pub fn from_env() -> Self {
        let get = |k: &str| std::env::var(k).unwrap_or_default();
        let num = |k: &str, d: u16| get(k).parse::<u16>().unwrap_or(d);
        Deploy {
            host: get(env::PG_HOST),
            port: num(env::PG_PORT, 5432),
            port_ro: num(env::PG_PORT_RO, 5432),
            db: get(env::PG_DB),
            db_his: get(env::PG_DB_HIS),
            user: get(env::PG_USER),
            user_other: get(env::PG_USER_OTHER),
            app: get(env::PG_APP),
            switch: Switch::parse(&std::env::var(env::PG_GATEWAY).unwrap_or_else(|_| "on".into())),
            quarter_split: Switch::parse(
                &std::env::var(env::PG_QUARTER_SPLIT).unwrap_or_else(|_| "off".into()),
            ),
            sqli_check: Switch::parse(
                &std::env::var(env::SQLI_CHECK).unwrap_or_else(|_| "on".into()),
            ),
            socket_dir: "/tmp/pgtier".to_string(),
        }
    }
}
