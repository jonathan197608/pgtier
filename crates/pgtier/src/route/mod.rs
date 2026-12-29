//! 路由：池级分派（`ro → 从 / rw → 主`）+ 语句改写（按季区间复制 + 参数重编号）。
//!
//! 两条不越界的约定：
//! - **语句层不判读写**：读写由池决定（`.sqlx` 里 `ro`/`rw` 池是显式建的）；
//! - **改写在 AST 层**：客户端文本从不参与拼接，内部语句由网关生成、参数自己编号。

pub mod pool;
pub mod rewrite;

pub use pool::{decide_read, PoolKind, PrimaryWhy, ReadTarget};
pub use rewrite::{live_sources, renumber_params, InternalStmt, RewritePlan};
