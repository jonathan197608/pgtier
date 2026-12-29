//! 命令行定义（方案 §6）。命令集与正文一一对应，多一个都不加。

use clap::{Args, Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "duck",
    about = "PG 季表网关运维面：建池 / 翻季 / 下沉 / 审计 / 修复 / 授权扫描",
    version
)]
pub struct Cli {
    /// 输出 JSON（默认人读）
    #[arg(long, global = true)]
    pub json: bool,

    /// 指定配置（等价 PGTIER_CONF，内联 JSON 或文件路径）
    #[arg(long, global = true)]
    pub conf: Option<String>,

    #[command(subcommand)]
    pub cmd: Cmd,
}

#[derive(Debug, Subcommand)]
pub enum Cmd {
    /// 连通性与前置条件
    Probe(Probe),
    /// 目录：刷新 / 查看
    #[command(subcommand)]
    Catalog(Catalog),
    /// 槽：建池 / 补格
    #[command(subcommand)]
    Slot(Slot),
    /// 季：绑定 / 计划 / 下沉
    #[command(subcommand)]
    Quarter(Quarter),
    /// 单表下沉推进
    #[command(subcommand)]
    Sink(Sink),
    /// ⑥ 起：片级下沉/恢复
    #[command(subcommand)]
    Tier(Tier),
    /// 全案核对（结构 / 权限 / 索引 / 容量）
    Audit(Audit),
    /// 跑一条流水
    Worker(Worker),
    /// 修复：表级 / 从备份目录重导
    #[command(subcommand)]
    Repair(Repair),
    /// 授权扫描：列出缺口并打印补齐 SQL
    Grants(Grants),
    /// 验收：抽样 / 状态
    #[command(subcommand)]
    Verify(Verify),
    /// 健康采样
    Health(Health),
    /// 告警：测试 / 状态 / 静默
    #[command(subcommand)]
    Alert(Alert),
}

#[derive(Debug, Args)]
pub struct Probe {
    /// `pg`（连库）/ `catalog`（读目录）/ `preflight`（前置校验）
    #[arg(value_name = "TARGET")]
    pub target: String,
}

#[derive(Debug, Subcommand)]
pub enum Catalog {
    Refresh {
        /// 同时刷新 `quarter_bounds`
        #[arg(long)]
        bounds: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum Slot {
    /// 建池（幂等；`--table` 限一张）
    Build {
        #[arg(long)]
        table: Option<String>,
        /// 只打印 DDL，不执行
        #[arg(long)]
        dry_run: bool,
    },
    /// 补格：环内空槽不足时补 1 张空壳
    Cycle {
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum Quarter {
    /// 把某季绑到某槽
    Bind {
        #[arg(long)]
        quarter: String,
        #[arg(long)]
        slot: String,
        #[arg(long)]
        table: Option<String>,
    },
    /// 打印/校验当季计划
    Plan {
        #[arg(long)]
        verify: bool,
    },
    /// 季龄扫描（进下沉队列）
    Sink {
        #[arg(long)]
        dry_run: bool,
    },
    /// 翻当季壳 `live`（零 DDL、幂等）
    Live {
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum Sink {
    /// 推进下一张
    Next {
        #[arg(long)]
        dry_run: bool,
    },
    /// 推进指定表
    Table {
        #[arg(long)]
        table: String,
        /// 人工放行（唯一出口，必带理由）
        #[arg(long)]
        force: bool,
        #[arg(long, requires = "force")]
        reason: Option<String>,
    },
    /// 某表当前进度
    Status {
        #[arg(long)]
        table: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum Tier {
    /// 片级导出/上传/清空
    Sink {
        #[arg(long)]
        table: Option<String>,
        #[arg(long)]
        dry_run: bool,
    },
    /// 从 PV/S3 恢复指定片
    Restore {
        #[arg(long)]
        table: String,
        #[arg(long)]
        quarter: String,
        #[arg(long)]
        part: Option<u32>,
    },
    /// 校验下沉判据与槽位形态
    Plan {
        #[arg(long)]
        verify: bool,
    },
}

#[derive(Debug, Args)]
pub struct Audit {
    /// 只看结构与权限（不扫数据）
    #[arg(long)]
    pub quick: bool,
    /// 深扫：抽样对账 + 索引使用
    #[arg(long)]
    pub deep: bool,
    #[arg(long)]
    pub family: Option<String>,
    #[arg(long)]
    pub window: Option<String>,
    /// 只看已下沉的季
    #[arg(long)]
    pub sunk: bool,
}

#[derive(Debug, Args)]
pub struct Worker {
    /// 只跑一次后退出（配合 cron / k8s CronJob）
    #[arg(long)]
    pub once: bool,
    /// 流水名：slot_build|slot_cycle|quarter_live|quarter_sink|delta_merge|plan|audit|part_compact|s3_lifecycle
    #[arg(long)]
    pub job: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum Repair {
    /// 表级修复：缺表/缺索引/壳未清空
    Table {
        #[arg(long)]
        table: String,
    },
    /// 从备份目录重导某表某季
    Load {
        #[arg(long)]
        table: String,
        #[arg(long)]
        quarter: String,
        #[arg(long)]
        from_dir: String,
    },
}

#[derive(Debug, Args)]
pub struct Grants {
    /// 打印补齐 SQL 而不是执行
    #[arg(long)]
    pub print_sql: bool,
}

#[derive(Debug, Subcommand)]
pub enum Verify {
    /// 抽样逐行对账
    Sample {
        /// 抽样比例（默认 0.001 即退避后的 1% 当量）
        #[arg(long, default_value_t = 0.01)]
        ratio: f64,
        #[arg(long)]
        table: Option<String>,
    },
    /// 网关状态摘要
    Status,
}

#[derive(Debug, Args)]
pub struct Health {
    /// 只采一次
    #[arg(long)]
    pub json: bool,
    /// 持续采样
    #[arg(long)]
    pub watch: bool,
    /// 日报
    #[arg(long)]
    pub daily: bool,
}

#[derive(Debug, Subcommand)]
pub enum Alert {
    /// 注入一条测试告警
    Test {
        #[arg(long)]
        level: Option<String>,
    },
    Status,
    /// 静默 N 分钟
    Silence {
        #[arg(long)]
        minutes: u32,
        #[arg(long)]
        metric: Option<String>,
    },
}
