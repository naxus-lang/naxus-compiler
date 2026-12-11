//! select 投影用の合成 struct。

use std::collections::HashMap;

use crate::ast::{StructDecl, StructField};
use crate::sem::decorators::table::TableCatalogEntry;

pub fn projection_struct_name(row_struct: &str, columns: &[String]) -> String {
    let mut cols = columns.to_vec();
    cols.sort();
    format!("{}_sel_{}", row_struct, cols.join("_"))
}

pub fn ensure_projection_struct(
    extra_structs: &mut HashMap<String, StructDecl>,
    row_structs: &HashMap<String, StructDecl>,
    catalog: &[TableCatalogEntry],
    row_struct: &str,
    columns: &[String],
) -> Result<String, String> {
    let entry = catalog
        .iter()
        .find(|e| e.row_struct_name == row_struct)
        .ok_or_else(|| format!("内部エラー: 行 struct `{row_struct}` が catalog にありません"))?;
    let row = row_structs
        .get(row_struct)
        .ok_or_else(|| format!("struct `{row_struct}` がありません"))?;
    if columns.len() == entry.columns.len()
        && columns
            .iter()
            .all(|c| entry.columns.iter().any(|col| col.name == *c))
    {
        return Ok(row_struct.to_string());
    }
    let name = projection_struct_name(row_struct, columns);
    if extra_structs.contains_key(&name) || row_structs.contains_key(&name) {
        return Ok(name);
    }
    let mut fields = Vec::new();
    for col_name in columns {
        let src = row
            .fields
            .iter()
            .find(|f| f.name == *col_name)
            .ok_or_else(|| format!("列 `{col_name}` が `{row_struct}` にありません"))?;
        fields.push(StructField {
            name: src.name.clone(),
            nullable: src.nullable,
            type_name: src.type_name.clone(),
            type_args: src.type_args.clone(),
        });
    }
    extra_structs.insert(
        name.clone(),
        StructDecl {
            decorators: vec![],
            name: name.clone(),
            fields,
        },
    );
    Ok(name)
}