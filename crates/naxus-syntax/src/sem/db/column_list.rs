//! `select([users.id, …])` の列リスト。

use crate::ast::Expr;
use crate::diagnostic::Diagnostic;
use crate::sem::decorators::table::TableCatalogEntry;
use crate::sem::types::{ValType, PRIMITIVE_STRING};

pub struct ParsedColumn {
    pub sql_table: String,
    pub column: String,
}

pub fn parse_projection_array_arg(
    catalog: &[TableCatalogEntry],
    arg: &Expr,
) -> Result<Vec<ParsedColumn>, Diagnostic> {
    let Expr::ArrayLit { elements } = arg else {
        return Err(Diagnostic::new(
            "select の引数は配列リテラル `[ users.id, … ]` です".to_string(),
        ));
    };
    if elements.is_empty() {
        return Err(Diagnostic::new(
            "select の配列に列を 1 個以上指定してください".to_string(),
        ));
    }
    let mut out = Vec::new();
    let mut table: Option<String> = None;
    for elem in elements {
        let col = column_ref_from_expr(catalog, elem)?;
        if let Some(ref t) = table {
            if *t != col.sql_table {
                return Err(Diagnostic::new(
                    "select の列は同じテーブルに属している必要があります".to_string(),
                ));
            }
        } else {
            table = Some(col.sql_table.clone());
        }
        out.push(col);
    }
    Ok(out)
}

fn column_ref_from_expr(
    catalog: &[TableCatalogEntry],
    expr: &Expr,
) -> Result<ParsedColumn, Diagnostic> {
    let Expr::Field { object, field } = expr else {
        return Err(Diagnostic::new(
            "select の配列要素は `users.列名` 形式の列参照です".to_string(),
        ));
    };
    let Expr::Variable { name: handle, .. } = object.as_ref() else {
        return Err(Diagnostic::new(
            "select の列参照は `テーブルハンドル.列` です".to_string(),
        ));
    };
    let Some(entry) = catalog
        .iter()
        .find(|e| e.handle_ident == *handle)
    else {
        return Err(Diagnostic::new(format!(
            "未知のテーブルハンドル `{handle}`（@Table を import しましたか？）"
        )));
    };
    if !entry.columns.iter().any(|c| c.name == *field) {
        return Err(Diagnostic::new(format!(
            "テーブル `{}` に列 `{field}` がありません",
            entry.sql_table
        )));
    }
    Ok(ParsedColumn {
        sql_table: entry.sql_table.clone(),
        column: field.clone(),
    })
}

pub fn build_select_sql(table: &str, columns: &[String]) -> String {
    let cols = columns.join(", ");
    format!("SELECT {cols} FROM {table}")
}