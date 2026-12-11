//! DB catalog 連携（@Table クエリビルダー）。

mod column_list;
pub mod projection;
pub mod query;

pub use column_list::{build_select_sql, parse_projection_array_arg};
pub use projection::{ensure_projection_struct, projection_struct_name};
pub use query::try_infer_pg_query_method;
pub mod plan;
pub use plan::{plan_pg_many_call, PgManyPlan};