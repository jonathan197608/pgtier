-- 0001_pgtier_meta.sql —— 元数据库（不动业务表，独立 schema）
-- 口径：季↔槽绑定在库里（改绑一条 UPDATE，单事务原子）；实例按 ver 懒刷新，30 s TTL。

CREATE SCHEMA IF NOT EXISTS pgtier_meta;

-- 季 ↔ 槽绑定：一行一季。ver 单调递增，实例按 30 s TTL 懒刷新
CREATE TABLE IF NOT EXISTS pgtier_meta.slot_map (
    quarter     text        NOT NULL,
    slot        text        NOT NULL,
    state       text        NOT NULL DEFAULT 'pending'
                CHECK (state IN ('pending','backfilling','moved','live','sunk','returned')),
    ver         bigint      NOT NULL DEFAULT 1,
    updated_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (quarter, slot)
);

CREATE INDEX IF NOT EXISTS slot_map_state_idx ON pgtier_meta.slot_map (state);

-- A/B 台账：B 类连续 3 天（每日 05:00 量）越 4 GiB 自动置切升 A，单向、无人工
CREATE TABLE IF NOT EXISTS pgtier_meta.classes (
    table_name  text        PRIMARY KEY,
    class       char(1)     NOT NULL CHECK (class IN ('A','B')),
    promoted_at timestamptz,
    size_bytes  bigint      NOT NULL DEFAULT 0,
    streak      smallint    NOT NULL DEFAULT 0,
    updated_at  timestamptz NOT NULL DEFAULT now()
);

-- 每叶体量（决定 B 类是否升 A、排队序）
CREATE TABLE IF NOT EXISTS pgtier_meta.leaf_size (
    table_name  text        NOT NULL,
    quarter     text        NOT NULL,
    bytes       bigint      NOT NULL,
    cold_rows   bigint      NOT NULL DEFAULT 0,
    measured_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (table_name, quarter)
);

-- id → 季 的反解包络（自算：lo = (Q.start - 1599613749) << 32）
CREATE TABLE IF NOT EXISTS pgtier_meta.quarter_bounds (
    quarter     text   PRIMARY KEY,
    lo          bigint NOT NULL,
    hi          bigint NOT NULL
);

-- 片 manifest 的索引：manifest 本体在 PV/S3，库里只存索引与状态
CREATE TABLE IF NOT EXISTS pgtier_meta.parquet_files (
    table_name  text   NOT NULL,
    quarter     text   NOT NULL,
    part_no     integer NOT NULL,
    seq         smallint NOT NULL,
    bytes       bigint NOT NULL,
    status      text   NOT NULL CHECK (status IN ('exported','completed','merge_failed','present')),
    pv_state    text   NOT NULL DEFAULT 'absent' CHECK (pv_state IN ('on_pv','evicted','absent')),
    id_lo       bigint NOT NULL,
    id_hi       bigint NOT NULL,
    object_key  text   NOT NULL,
    part_live_xid text,
    created_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (table_name, quarter, part_no, seq)
);

CREATE INDEX IF NOT EXISTS parquet_files_status_idx
    ON pgtier_meta.parquet_files (status, pv_state);

-- 告警静默
CREATE TABLE IF NOT EXISTS pgtier_meta.alert_silence (
    metric      text        NOT NULL,
    until_at    timestamptz NOT NULL,
    reason      text,
    PRIMARY KEY (metric, until_at)
);

-- 季龄台账（季首翻 live 时一行）
CREATE TABLE IF NOT EXISTS pgtier_meta.quarters (
    quarter     text   PRIMARY KEY,
    start_at    timestamptz NOT NULL,
    end_at      timestamptz NOT NULL,
    live_at     timestamptz,
    sunk_at     timestamptz
);

-- 叶拆分记录：backfilling（≤2.4 min）期间该叶读写都拒 53100
CREATE TABLE IF NOT EXISTS pgtier_meta.leaf_split (
    table_name  text        NOT NULL,
    quarter     text        NOT NULL,
    state       text        NOT NULL CHECK (state IN ('pending','backfilling','moved','live','sunk','returned')),
    started_at  timestamptz,
    finished_at timestamptz,
    PRIMARY KEY (table_name, quarter)
);
