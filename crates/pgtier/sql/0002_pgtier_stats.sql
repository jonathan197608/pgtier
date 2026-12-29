-- 0002_pgtier_stats.sql —— 访问统计（能力 ③）
-- 口径：统计回写 fail-open（统计失败不影响查询）；按 (表, 季, 日) 聚合，运行期只 upsert。

CREATE SCHEMA IF NOT EXISTS pgtier_stats;

-- 命中统计：at 命中 / id 命中 / 两族拒（0A000、53100）分列
CREATE TABLE IF NOT EXISTS pgtier_stats.hits (
    family              text    NOT NULL,
    table_name          text    NOT NULL,
    quarter             text,
    day                 date    NOT NULL,
    at_hit              bigint  NOT NULL DEFAULT 0,
    id_hit              bigint  NOT NULL DEFAULT 0,
    rejected_permanent  bigint  NOT NULL DEFAULT 0,
    rejected_transient  bigint  NOT NULL DEFAULT 0,
    PRIMARY KEY (family, table_name, day)
);

CREATE INDEX IF NOT EXISTS hits_day_idx ON pgtier_stats.hits (day);

-- 语句形状归并（指纹）：只记次数，不存原文（原文含参数值，不落库）
CREATE TABLE IF NOT EXISTS pgtier_stats.sql_hits (
    table_name  text    NOT NULL,
    fingerprint text    NOT NULL,
    day         date    NOT NULL,
    hits        bigint  NOT NULL DEFAULT 0,
    PRIMARY KEY (table_name, fingerprint, day)
);

-- 慢查询采样（statement_timeout 触发与 P99 观测）
CREATE TABLE IF NOT EXISTS pgtier_stats.slow (
    table_name   text        NOT NULL,
    fingerprint  text        NOT NULL,
    day          date        NOT NULL,
    p50_ms       real        NOT NULL DEFAULT 0,
    p99_ms       real        NOT NULL DEFAULT 0,
    max_ms       real        NOT NULL DEFAULT 0,
    samples      bigint      NOT NULL DEFAULT 0,
    PRIMARY KEY (table_name, fingerprint, day)
);

-- 健康采样：五域（主库/从库/片/PV/S3），30 s 一次，保留 400 天
CREATE TABLE IF NOT EXISTS pgtier_stats.health (
    domain      text        NOT NULL,
    metric      text        NOT NULL,
    at          timestamptz NOT NULL,
    value       double precision NOT NULL,
    level       text        NOT NULL CHECK (level IN ('p0','p1','p2')),
    PRIMARY KEY (domain, metric, at)
);

CREATE INDEX IF NOT EXISTS health_at_idx ON pgtier_stats.health (at);
