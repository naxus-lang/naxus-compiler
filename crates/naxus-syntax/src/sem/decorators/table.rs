//! `@Table` on struct → TableCatalog。

use std::collections::HashMap;

use super::{
    string_from_arg, DecoratorApplication, DecoratorArtifacts, DecoratorDefinition, DecoratorSite,
};
use crate::ast::{ClassDecl, StructDecl};

#[derive(Debug, Clone)]
pub struct TableColumn {
    pub name: String,
    pub type_name: String,
    pub nullable: bool,
}

#[derive(Debug, Clone)]
pub struct TableCatalogEntry {
    pub sql_table: String,
    pub handle_ident: String,
    pub row_struct_name: String,
    pub columns: Vec<TableColumn>,
}

pub fn accumulate_table(
    applications: &[DecoratorApplication],
    _classes: &HashMap<String, ClassDecl>,
    structs: &HashMap<String, StructDecl>,
    _definitions: &HashMap<String, DecoratorDefinition>,
    artifacts: &mut DecoratorArtifacts,
) -> Result<(), String> {
    for app in applications {
        if app.decorator_name != "Table" {
            continue;
        }
        let DecoratorSite::Struct { struct_name } = &app.site else {
            continue;
        };
        let st = structs
            .get(struct_name)
            .ok_or_else(|| format!("内部エラー: struct `{struct_name}` がありません"))?;
        if app.args.len() != 1 {
            return Err("`@Table` の引数は string 1 個です".to_string());
        }
        let sql_table = string_from_arg(&app.args[0])?;
        let handle_ident = sql_table_to_handle(&sql_table)?;
        if artifacts
            .table_catalog
            .iter()
            .any(|e| e.sql_table == sql_table)
        {
            return Err(format!(
                "テーブル `{sql_table}` は既に @Table で登録されています"
            ));
        }
        if artifacts
            .table_catalog
            .iter()
            .any(|e| e.handle_ident == handle_ident)
        {
            return Err(format!(
                "テーブルハンドル `{handle_ident}` が衝突しています"
            ));
        }
        let columns = st
            .fields
            .iter()
            .map(|f| TableColumn {
                name: f.name.clone(),
                type_name: f.type_name.clone(),
                nullable: f.nullable,
            })
            .collect();
        artifacts.table_catalog.push(TableCatalogEntry {
            sql_table,
            handle_ident,
            row_struct_name: st.name.clone(),
            columns,
        });
    }
    Ok(())
}

fn sql_table_to_handle(sql: &str) -> Result<String, String> {
    if sql.is_empty() {
        return Err("@Table のテーブル名が空です".to_string());
    }
    if !sql
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(format!(
            "@Table のテーブル名 `{sql}` は識別子にできません（英数字と _ のみ）"
        ));
    }
    if sql.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        return Err(format!("@Table のテーブル名 `{sql}` は数字始まりにできません"));
    }
    Ok(sql.to_string())
}

pub fn table_entry_by_handle<'a>(
    catalog: &'a [TableCatalogEntry],
    handle: &str,
) -> Option<&'a TableCatalogEntry> {
    catalog.iter().find(|e| e.handle_ident == handle)
}

pub fn table_handles_exported_from_struct(st: &crate::ast::StructDecl) -> Option<String> {
    for dec in &st.decorators {
        if dec.name != "Table" || dec.args.len() != 1 {
            continue;
        }
        if let crate::ast::Expr::String(s) = &dec.args[0] {
            if let Ok(h) = sql_table_to_handle(s) {
                return Some(h);
            }
        }
    }
    None
}

pub fn table_entry_by_row_struct<'a>(
    catalog: &'a [TableCatalogEntry],
    row_struct: &str,
) -> Option<&'a TableCatalogEntry> {
    catalog.iter().find(|e| e.row_struct_name == row_struct)
}