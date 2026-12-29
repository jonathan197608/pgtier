//! `duck worker` 的流水集合（方案 §4.3 / §5.3 / §6）。
//!
//! 调度全部每日一次、可重放；**一次一张表**（清空串行、导出/上传两级流水），
//! 状态即恢复点：任何时刻崩溃，下一轮扫到判据仍绿就接着做。

use crate::error::Error;
use crate::Gateway;

/// 流水名。与 `duck worker --once --job <name>` 一一对应。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Job {
    /// 首跑建池：每叶 7 槽 + 1 迟到写壳（208 表 + 760 索引 ≈ 970 条 DDL）
    SlotBuild,
    /// 环内空槽不足即补格（补 1 张空壳回环）
    SlotCycle,
    /// 季首 00:05 翻当季壳 `live`（零 DDL、幂等；出窗季先沉再翻）
    QuarterLive,
    /// 每晚 22:30 核季龄：季龄 ≥ N 的季进下沉队列
    QuarterSink,
    /// 阶段 B 逐表推进：导出 → 零写证明 → 上传 → 秒级清空 → 收窄索引
    TierSink,
    /// 壳增量合并到片（唯一门限：全库 2 GiB）
    DeltaMerge,
    /// 每日 03:00：B 类体量、空槽、队列、表数预算
    Plan,
    /// 每日 04:00：结构/权限/索引/容量聚合核对
    Audit,
    /// 压实（22:00–08:00）：`.tmp` + 新 `seq` 双份同存后再 `rename`
    PartCompact,
    /// S3 生命周期：按 10 年/40 季删整季前缀
    S3Lifecycle,
}

impl Job {
    pub fn as_str(&self) -> &'static str {
        match self {
            Job::SlotBuild => "slot_build",
            Job::SlotCycle => "slot_cycle",
            Job::QuarterLive => "quarter_live",
            Job::QuarterSink => "quarter_sink",
            Job::TierSink => "tier_sink",
            Job::DeltaMerge => "delta_merge",
            Job::Plan => "plan",
            Job::Audit => "audit",
            Job::PartCompact => "part_compact",
            Job::S3Lifecycle => "s3_lifecycle",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "slot_build" => Job::SlotBuild,
            "slot_cycle" => Job::SlotCycle,
            "quarter_live" => Job::QuarterLive,
            "quarter_sink" => Job::QuarterSink,
            "tier_sink" => Job::TierSink,
            "delta_merge" => Job::DeltaMerge,
            "plan" => Job::Plan,
            "audit" => Job::Audit,
            "part_compact" => Job::PartCompact,
            "s3_lifecycle" => Job::S3Lifecycle,
            _ => return None,
        })
    }

    /// 该流水是否允许在白天跑（小表全天可季化；大表只在 22:00–08:00）。
    pub fn daytime_allowed(&self) -> bool {
        matches!(
            self,
            Job::Plan | Job::Audit | Job::SlotCycle | Job::DeltaMerge | Job::S3Lifecycle
        )
    }
}

/// 单次运行的产出（`duck worker --once` 与 `--json` 都能直接打）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobReport {
    pub job: &'static str,
    /// 本轮推进的对象（表/季/片），按顺序
    pub advanced: Vec<String>,
    /// 被跳过（`deferred`/`stalled`）的对象与原因
    pub skipped: Vec<(String, String)>,
    pub todo: bool,
}

impl JobReport {
    pub fn empty(job: &'static str) -> Self {
        Self {
            job,
            advanced: Vec::new(),
            skipped: Vec::new(),
            todo: false,
        }
    }
}

/// 跑一次流水。
///
/// 骨架阶段只做「参数解析 + 报告结构」，真正的 SQL 与文件流水随批次落地：
/// 建池、季龄、导出、清空都在这里排队，但当前返回 [`Error::Todo`] 以便 CLI 明确报「未实现」，
/// 而不是静默成功。
pub async fn run_once(job: Job, gw: &Gateway) -> Result<JobReport, Error> {
    let _ = gw;
    match job {
        Job::Plan => Ok(JobReport::empty(job.as_str())),
        _ => Err(Error::Todo(
            match job {
                Job::SlotBuild => "slot_build：建池 DDL 生成器（7 槽 + 1 迟到写壳）",
                Job::SlotCycle => "slot_cycle：补格与延迟位回收",
                Job::QuarterLive => "quarter_live：翻季 live（零 DDL）",
                Job::QuarterSink => "quarter_sink：季龄扫描进队列",
                Job::TierSink => "tier_sink：阶段 B 导出/上传/清空",
                Job::DeltaMerge => "delta_merge：壳增量并片",
                Job::Audit => "audit：证据矩阵聚合",
                Job::PartCompact => "part_compact：片压实",
                Job::S3Lifecycle => "s3_lifecycle：整季前缀删除",
                Job::Plan => "plan",
            }
            .into(),
        )),
    }
}
