//! `Pg.from.select.many` の型推論。

use crate::ast::Expr;
use crate::diagnostic::Diagnostic;
use crate::sem::db::column_list::parse_projection_array_arg;
use crate::sem::db::projection::ensure_projection_struct;
use crate::sem::decorators::table::table_entry_by_handle;
use crate::sem::types::{MethodTypes, ValType};

fn err(where_at: &str, msg: impl Into<String>) -> Diagnostic {
    Diagnostic::new(format!("{}: {}", where_at, msg.into()))
}

pub fn try_infer_pg_query_method(
    ctx: &mut MethodTypes<'_>,
    receiver: &Expr,
    method: &str,
    args: &[Expr],
    where_at: &str,
) -> Result<Option<ValType>, Diagnostic> {
    let catalog = &ctx.di.decorator_artifacts.table_catalog;
    if catalog.is_empty() {
        return Ok(None);
    }

    if method == "many" {
        if !args.is_empty() {
            return Err(err(where_at, "many() に引数は付けられません"));
        }
        let ValType::PgQuery {
            sql_table,
            columns,
            ..
        } = infer_expr_type_for_query(ctx, receiver, where_at)?
        else {
            return Ok(None);
        };
        if columns.is_empty() {
            return Err(err(
                where_at,
                "select([…]) のあとに many() を呼んでください",
            ));
        }
        let entry = catalog
            .iter()
            .find(|e| e.sql_table == sql_table)
            .ok_or_else(|| err(where_at, "内部エラー: テーブル catalog"))?;
        let proj = ensure_projection_struct(
            ctx.extra_structs,
            &ctx.di.structs,
            catalog,
            &entry.row_struct_name,
            &columns,
        )
        .map_err(|m| err(where_at, m))?;
        return Ok(Some(ValType::ListInstance {
            element_type: proj,
        }));
    }

    if method == "select" {
        if args.len() != 1 {
            return Err(err(
                where_at,
                "select の引数は配列 1 個です（例: select([users.id])）",
            ));
        }
        let ValType::PgQuery {
            sql_table,
            columns: prev,
            ..
        } = infer_expr_type_for_query(ctx, receiver, where_at)?
        else {
            return Ok(None);
        };
        if !prev.is_empty() {
            return Err(err(where_at, "select は 1 回だけ呼べます"));
        }
        let parsed = parse_projection_array_arg(catalog, &args[0])?;
        if parsed.iter().any(|c| c.sql_table != sql_table) {
            return Err(err(
                where_at,
                "select の列は from したテーブルと一致させてください",
            ));
        }
        let col_names: Vec<String> = parsed.iter().map(|c| c.column.clone()).collect();
        return Ok(Some(ValType::PgQuery {
            sql_table,
            columns: col_names,
        }));
    }

    if method == "from" {
        if args.len() != 1 {
            return Err(err(where_at, "from の引数はテーブルハンドル 1 個です"));
        }
        let is_pg_receiver = match receiver {
            Expr::Field { object, field } => {
                matches!(object.as_ref(), Expr::This) && field == "pg"
            }
            Expr::Variable { name, .. } => name == "pg",
            _ => false,
        };
        if !is_pg_receiver {
            return Ok(None);
        }
        let sql_table = table_handle_from_expr(catalog, &args[0])
            .ok_or_else(|| err(where_at, "from の引数は @Table のテーブルハンドルです"))?;
        return Ok(Some(ValType::PgQuery {
            sql_table,
            columns: Vec::new(),
        }));
    }

    Ok(None)
}

fn table_handle_from_expr(
    catalog: &[crate::sem::decorators::table::TableCatalogEntry],
    expr: &Expr,
) -> Option<String> {
    let Expr::Variable { name, .. } = expr else {
        return None;
    };
    table_entry_by_handle(catalog, name).map(|e| e.sql_table.clone())
}

fn infer_expr_type_for_query(
    ctx: &mut MethodTypes<'_>,
    expr: &Expr,
    where_at: &str,
) -> Result<ValType, Diagnostic> {
    crate::sem::types::infer_expr(ctx, expr, where_at)
}

pub fn resolve_table_handle_type(
    catalog: &[crate::sem::decorators::table::TableCatalogEntry],
    name: &str,
) -> Option<ValType> {
    table_entry_by_handle(catalog, name).map(|e| ValType::TableHandle {
        sql_table: e.sql_table.clone(),
    })
}

pub fn resolve_column_ref_on_table(
    catalog: &[crate::sem::decorators::table::TableCatalogEntry],
    sql_table: &str,
    field: &str,
) -> Option<ValType> {
    let entry = catalog.iter().find(|e| e.sql_table == sql_table)?;
    if !entry.columns.iter().any(|c| c.name == field) {
        return None;
    }
    Some(ValType::ColumnRef {
        sql_table: sql_table.to_string(),
        column: field.to_string(),
    })
}