//! 式・メソッドの値型（プリミティブ: `double` / `int` / `boolean` / `string`）。

use std::collections::HashMap;

use crate::ast::{Block, ClassDecl, Expr, MethodDecl, Stmt, StructDecl, StructField};
use crate::di::ResolvedDi;
use crate::diagnostic::Diagnostic;
use crate::sem::builtin::{MAP_BUILTIN, PG_CONNECTION_BUILTIN};

pub const LIST_BUILTIN: &str = "List";

pub const PRIMITIVE_DOUBLE: &str = "double";
pub const PRIMITIVE_INT: &str = "int";
pub const PRIMITIVE_BOOLEAN: &str = "boolean";
pub const PRIMITIVE_STRING: &str = "string";
/// FFI・`this` 受け渡し用の不透明ポインタ（LLVM `ptr`）。
pub const PRIMITIVE_NATIVE: &str = "native";

pub const HTTP_SERVE_METHOD: &str = "serve";
pub const HTTP_PARSE_QUERY_METHOD: &str = "parseQuery";
pub const HTTP_GET_METHOD: &str = "get";
pub const HTTP_HANDLE_METHOD: &str = "handle";
pub const HTTP_REQUEST_STRUCT: &str = "HttpRequest";
pub const HTTP_RESPONSE_STRUCT: &str = "HttpResponse";

const KV_BUILTIN: &str = "Kv";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValType {
    Double,
    Int,
    Bool,
    String,
    Native,
    Struct(String),
    /// 組み込み `Map<K,V>` instance（`new Map<K,V> { … }`）。
    MapInstance { key_type: String, value_type: String },
    /// 組み込み `List<T>`（JSON デコード・将来の式用）。
    ListInstance { element_type: String },
    /// 組み込み `PgConnection.open` の戻り（不透明ハンドル、`ptr`）。
    PgConnectionInstance,
    /// `field?: T`（`T` はプリミティブ）。値が無い状態を `null` で表す。
    Nullable(Box<ValType>),
    /// `@Table` 合成ハンドル（例: `users`）。
    TableHandle { sql_table: String },
    /// `users.id`
    ColumnRef { sql_table: String, column: String },
    /// `pg.from(…).select(…)` ビルダー（コンパイル時のみ）。
    PgQuery {
        sql_table: String,
        columns: Vec<String>,
    },
}

fn resolve_named_type(di: &ResolvedDi, type_name: &str) -> Result<ValType, Diagnostic> {
    if let Some(v) = primitive_name_to_val(type_name) {
        if v != ValType::Native {
            return Ok(v);
        }
    }
    if di.structs.contains_key(type_name) {
        return Ok(ValType::Struct(type_name.to_string()));
    }
    Err(Diagnostic::new(format!("未知の型です: {type_name}")))
}

fn resolve_field_inner(field: &StructField, di: &ResolvedDi) -> Result<ValType, Diagnostic> {
    match field.type_name.as_str() {
        LIST_BUILTIN => {
            if field.type_args.len() != 1 {
                return Err(Diagnostic::new(
                    "List フィールドは型引数 1 個です（例: List<string>）".to_string(),
                ));
            }
            let elem = &field.type_args[0];
            if !json_collection_element_allowed(di, elem) {
                return Err(Diagnostic::new(format!(
                    "List の要素型 `{elem}` は未対応です（プリミティブまたは struct）"
                )));
            }
            Ok(ValType::ListInstance {
                element_type: elem.clone(),
            })
        }
        MAP_BUILTIN => {
            if field.type_args.len() != 2 {
                return Err(Diagnostic::new(
                    "Map フィールドは型引数 2 個です（例: Map<string, string>）".to_string(),
                ));
            }
            if field.type_args[0] != PRIMITIVE_STRING {
                return Err(Diagnostic::new(
                    "Map のキー型は string のみです（JSON オブジェクトのキーは string）".to_string(),
                ));
            }
            let vt = &field.type_args[1];
            if !json_collection_element_allowed(di, vt) {
                return Err(Diagnostic::new(format!(
                    "Map の値型 `{vt}` は未対応です（プリミティブまたは struct）"
                )));
            }
            Ok(ValType::MapInstance {
                key_type: PRIMITIVE_STRING.to_string(),
                value_type: vt.clone(),
            })
        }
        _ => resolve_named_type(di, &field.type_name),
    }
}

fn json_collection_element_allowed(di: &ResolvedDi, name: &str) -> bool {
    is_primitive_type(name) || di.structs.contains_key(name)
}

pub fn struct_field_decl_type(
    field: &StructField,
    di: &ResolvedDi,
) -> Result<ValType, Diagnostic> {
    let inner = resolve_field_inner(field, di)?;
    if field.nullable {
        Ok(ValType::Nullable(Box::new(inner)))
    } else {
        Ok(inner)
    }
}

pub fn nullable_inner<'a>(ty: &'a ValType) -> Option<&'a ValType> {
    match ty {
        ValType::Nullable(inner) => Some(inner.as_ref()),
        _ => None,
    }
}

pub fn struct_field_val_type(
    di: &ResolvedDi,
    struct_name: &str,
    field: &str,
) -> Result<ValType, Diagnostic> {
    let st = di.structs.get(struct_name).ok_or_else(|| {
        Diagnostic::new(format!("struct が見つかりません: {struct_name}"))
    })?;
    let f = st
        .fields
        .iter()
        .find(|f| f.name == field)
        .ok_or_else(|| Diagnostic::new(format!("struct {struct_name} にフィールド {field} がありません")))?;
    struct_field_decl_type(f, di)
}

fn primitive_name_to_val(name: &str) -> Option<ValType> {
    match name {
        PRIMITIVE_DOUBLE => Some(ValType::Double),
        PRIMITIVE_INT => Some(ValType::Int),
        PRIMITIVE_BOOLEAN => Some(ValType::Bool),
        PRIMITIVE_STRING => Some(ValType::String),
        PRIMITIVE_NATIVE => Some(ValType::Native),
        _ => None,
    }
}

pub fn is_primitive_type(name: &str) -> bool {
    matches!(
        name,
        PRIMITIVE_DOUBLE | PRIMITIVE_INT | PRIMITIVE_BOOLEAN | PRIMITIVE_STRING
    )
}

pub fn is_condition_type(ty: &ValType) -> bool {
    matches!(ty, ValType::Double | ValType::Int | ValType::Bool)
}

pub fn extern_return_type(
    di: &ResolvedDi,
    func: &crate::ast::FunctionAst,
) -> Result<ValType, Diagnostic> {
    resolve_ffi_type(di, &func.return_type_name)
}

pub fn extern_param_types(
    di: &ResolvedDi,
    func: &crate::ast::FunctionAst,
) -> Result<HashMap<String, ValType>, Diagnostic> {
    let mut m = HashMap::new();
    for p in &func.params {
        m.insert(p.name.clone(), resolve_ffi_type(di, &p.type_name)?);
    }
    Ok(m)
}

fn resolve_ffi_type(di: &ResolvedDi, type_name: &str) -> Result<ValType, Diagnostic> {
    if let Some(v) = primitive_name_to_val(type_name) {
        return Ok(v);
    }
    if di.structs.contains_key(type_name) {
        return Ok(ValType::Struct(type_name.to_string()));
    }
    Err(Diagnostic::new(format!("extern の未知の型です: {type_name}")))
}

pub fn method_return_type(
    di: &ResolvedDi,
    class_name: &str,
    method: &str,
) -> Result<ValType, Diagnostic> {
    let class = di
        .classes
        .get(class_name)
        .ok_or_else(|| Diagnostic::new(format!("クラスが見つかりません: {class_name}")))?;
    let m = class
        .methods
        .iter()
        .find(|m| m.name == method)
        .ok_or_else(|| {
            Diagnostic::new(format!("class {class_name} にメソッド {method} がありません"))
        })?;
    let mut scratch = HashMap::new();
    infer_method_return_core(di, class, m, &mut scratch, false)
}

pub fn entry_run_return_type(di: &mut ResolvedDi) -> Result<ValType, Diagnostic> {
    let ty = method_return_type(di, &di.entry_class, &di.entry_method)?;
    if !matches!(ty, ValType::Double | ValType::String) {
        return Err(Diagnostic::new(
            "App.run() の戻りは double または string である必要があります".to_string(),
        ));
    }
    Ok(ty)
}

pub fn infer_method_return(
    di: &mut ResolvedDi,
    class: &ClassDecl,
    method: &MethodDecl,
) -> Result<ValType, Diagnostic> {
    let mut extra_structs = HashMap::new();
    let ty = infer_method_return_core(di, class, method, &mut extra_structs, true)?;
    di.structs.extend(extra_structs);
    Ok(ty)
}

fn infer_method_return_core(
    di: &ResolvedDi,
    class: &ClassDecl,
    method: &MethodDecl,
    extra_structs: &mut HashMap<String, StructDecl>,
    enforce_http_return_rules: bool,
) -> Result<ValType, Diagnostic> {
    let where_at = format!("class {}.{}()", class.name, method.name);
    let mut ctx = MethodTypes {
        class,
        di,
        extra_structs,
        params: method_param_set(di, method)?,
        locals: HashMap::new(),
    };
    let mut found: Option<ValType> = None;
    for stmt in &method.body.stmts {
        if let Some(ty) = return_type_from_stmt(&mut ctx, stmt, &where_at)? {
            match found {
                None => found = Some(ty),
                Some(ref prev) if prev == &ty => {}
                Some(prev) => {
                    return Err(Diagnostic::new(format!(
                        "{where_at}: return の型が一致しません（{prev:?} と {ty:?}）"
                    )));
                }
            }
        }
    }
    let ty = found.ok_or_else(|| {
        Diagnostic::new(format!(
            "{where_at}: return がないか、return の型を決定できません"
        ))
    })?;
    if enforce_http_return_rules {
        if matches!(&ty, ValType::Struct(name) if name != HTTP_RESPONSE_STRUCT) {
            return Err(Diagnostic::new(format!(
                "{where_at}: メソッドの戻りに struct は使えません（MVP: `HttpResponse` のみ `handle()` で可）"
            )));
        }
        if matches!(ty, ValType::MapInstance { .. } | ValType::ListInstance { .. }) {
            return Err(Diagnostic::new(format!(
                "{where_at}: メソッドの戻りに Map / List は使えません（非コピー型は return 時に所有権が移動します）"
            )));
        }
    }
    Ok(ty)
}

pub(crate) struct MethodTypes<'a> {
    pub(crate) class: &'a ClassDecl,
    pub(crate) di: &'a ResolvedDi,
    /// `select` 投影用合成 struct（check 終了時に `di.structs` へマージ）。
    pub(crate) extra_structs: &'a mut HashMap<String, StructDecl>,
    pub(crate) params: HashMap<String, ValType>,
    pub(crate) locals: HashMap<String, ValType>,
}

pub fn method_param_types(
    di: &ResolvedDi,
    method: &MethodDecl,
) -> Result<HashMap<String, ValType>, Diagnostic> {
    let mut m = HashMap::new();
    for p in &method.params {
        let ty = resolve_method_param_type(di, &p.type_name)?;
        m.insert(p.name.clone(), ty);
    }
    Ok(m)
}

fn resolve_method_param_type(di: &ResolvedDi, type_name: &str) -> Result<ValType, Diagnostic> {
    let nullable = type_name.ends_with('?');
    let base = if nullable {
        &type_name[..type_name.len().wrapping_sub(1)]
    } else {
        type_name
    };
    if base == PG_CONNECTION_BUILTIN {
        let inner = ValType::PgConnectionInstance;
        return if nullable {
            Ok(ValType::Nullable(Box::new(inner)))
        } else {
            Ok(inner)
        };
    }
    let inner = resolve_named_type(di, base)?;
    if di.classes.contains_key(base) {
        return Err(Diagnostic::new(format!(
            "メソッド仮引数にクラス型 `{base}` は使えません（struct・プリミティブ・nullable・PgConnection のみ）"
        )));
    }
    if nullable {
        Ok(ValType::Nullable(Box::new(inner)))
    } else {
        Ok(inner)
    }
}

fn method_param_set(di: &ResolvedDi, method: &MethodDecl) -> Result<HashMap<String, ValType>, Diagnostic> {
    method_param_types(di, method)
}

fn return_type_from_stmt(
    ctx: &mut MethodTypes<'_>,
    stmt: &Stmt,
    where_at: &str,
) -> Result<Option<ValType>, Diagnostic> {
    match stmt {
        Stmt::Return(expr) => Ok(Some(infer_expr(ctx, expr, where_at)?)),
        Stmt::Let { name, init } => {
            if let Some(init) = init {
                let ty = infer_expr(ctx, init, where_at)?;
                ctx.locals.insert(name.clone(), ty);
            } else {
                ctx.locals.insert(name.clone(), ValType::Double);
            }
            Ok(None)
        }
        Stmt::If {
            then_branch,
            else_branch,
            ..
        } => {
            let mut found: Option<ValType> = None;
            let branches: Vec<&Block> = else_branch
                .as_ref()
                .map(|b| vec![then_branch, b])
                .unwrap_or_else(|| vec![then_branch]);
            for b in branches {
                if let Some(ty) = return_types_from_block(ctx, b, where_at)? {
                    match found {
                        None => found = Some(ty),
                        Some(ref prev) if prev == &ty => {}
                        Some(prev) => {
                            return Err(Diagnostic::new(format!(
                                "{where_at}: return の型が一致しません（{prev:?} と {ty:?}）"
                            )));
                        }
                    }
                }
            }
            Ok(found)
        }
        Stmt::Block(b) => return_types_from_block(ctx, b, where_at),
        Stmt::For { init, body, .. } => {
            if let Some(init) = init {
                return_type_from_stmt(ctx, init, where_at)?;
            }
            return_types_from_block(ctx, body, where_at)
        }
        Stmt::Expr(_) => Ok(None),
    }
}

fn return_types_from_block(
    ctx: &mut MethodTypes<'_>,
    block: &Block,
    where_at: &str,
) -> Result<Option<ValType>, Diagnostic> {
    let mut found: Option<ValType> = None;
    for stmt in &block.stmts {
        if let Some(ty) = return_type_from_stmt(ctx, stmt, where_at)? {
            match found {
                None => found = Some(ty),
                Some(ref prev) if prev == &ty => {}
                Some(prev) => {
                    return Err(Diagnostic::new(format!(
                        "{where_at}: return の型が一致しません（{prev:?} と {ty:?}）"
                    )));
                }
            }
        }
    }
    Ok(found)
}

pub(crate) fn infer_expr(
    ctx: &mut MethodTypes<'_>,
    expr: &Expr,
    where_at: &str,
) -> Result<ValType, Diagnostic> {
    match expr {
        Expr::Number(_) => Ok(ValType::Double),
        Expr::Int(_) => Ok(ValType::Int),
        Expr::Bool(_) => Ok(ValType::Bool),
        Expr::Null => Err(err(
            where_at,
            "null リテラルは struct 初期化など期待型が決まる文脈でのみ使えます",
        )),
        Expr::String(_) => Ok(ValType::String),
        Expr::This => Ok(ValType::Native),
        Expr::Variable { name, span } => {
            if let Some(ty) = ctx.params.get(name) {
                return Ok(ty.clone());
            }
            if let Some(ty) = ctx.locals.get(name) {
                return Ok(ty.clone());
            }
            if let Some(ty) = crate::sem::db::query::resolve_table_handle_type(
                &ctx.di.decorator_artifacts.table_catalog,
                name,
            ) {
                return Ok(ty);
            }
            if name == MAP_BUILTIN {
                return Err(span_diag(
                    span,
                    "組み込み Map は `new Map<…> { … }` で作ってください（import 不要）",
                ));
            }
            Err(span_diag(
                span,
                format!("未定義の変数です: {name}（{where_at}）"),
            ))
        }
        Expr::Binary { op, left, right } => {
            if matches!(op.as_str(), "==" | "!=") {
                if matches!(right.as_ref(), Expr::Null) {
                    let lt = infer_expr(ctx, left, where_at)?;
                    if nullable_inner(&lt).is_some() {
                        return Ok(ValType::Bool);
                    }
                }
                if matches!(left.as_ref(), Expr::Null) {
                    let rt = infer_expr(ctx, right, where_at)?;
                    if nullable_inner(&rt).is_some() {
                        return Ok(ValType::Bool);
                    }
                }
            }
            let lt = infer_expr(ctx, left, where_at)?;
            let rt = infer_expr(ctx, right, where_at)?;
            if matches!(op.as_str(), "==" | "!=") && lt == ValType::String && rt == ValType::String {
                return Ok(ValType::Double);
            }
            if lt == ValType::Bool && rt == ValType::Bool {
                if matches!(op.as_str(), "==" | "!=") {
                    return Ok(ValType::Bool);
                }
                return Err(err(
                    where_at,
                    "boolean では == と != のみ使えます".to_string(),
                ));
            }
            if lt == ValType::Int && rt == ValType::Int {
                return match op.as_str() {
                    "==" | "!=" | "<" | ">" | "<=" | ">=" => Ok(ValType::Bool),
                    "+" | "-" | "*" | "/" => Ok(ValType::Int),
                    _ => Err(err(where_at, format!("int では未対応の演算子です: {op}"))),
                };
            }
            if lt == ValType::Double && rt == ValType::Double {
                return Ok(ValType::Double);
            }
            Err(err(
                where_at,
                format!(
                    "演算子 {op} は同型の double / int / boolean、または string の == / != で使えます"
                ),
            ))
        }
        Expr::Ternary { cond, then_expr, else_expr } => {
            let ct = infer_expr(ctx, cond, where_at)?;
            if !is_condition_type(&ct) {
                return Err(err(
                    where_at,
                    "条件式は double / int / boolean である必要があります".to_string(),
                ));
            }
            let tt = infer_expr(ctx, then_expr, where_at)?;
            let et = infer_expr(ctx, else_expr, where_at)?;
            if tt != et {
                return Err(err(where_at, "三項演算子の両分支の型が一致しません"));
            }
            Ok(tt)
        }
        Expr::Field { object, field } => {
            if matches!(object.as_ref(), Expr::This) {
                if field_type(ctx.class, field).is_none() {
                    return Err(err(where_at, format!("未知のフィールドです: {field}")));
                }
                return Err(err(
                    where_at,
                    format!("this.{field} は値として使えません（メソッド呼び出しを使ってください）"),
                ));
            }
            let ot = infer_expr(ctx, object, where_at)?;
            if let ValType::TableHandle { sql_table } = ot {
                if let Some(ty) = crate::sem::db::query::resolve_column_ref_on_table(
                    &ctx.di.decorator_artifacts.table_catalog,
                    &sql_table,
                    field,
                ) {
                    return Ok(ty);
                }
                return Err(err(
                    where_at,
                    format!("テーブル `{sql_table}` に列 `{field}` がありません"),
                ));
            }
            let ValType::Struct(struct_name) = ot else {
                return Err(err(where_at, "フィールドアクセスは struct 変数に対してのみできます（MVP）"));
            };
            struct_field_val_type(ctx.di, &struct_name, field)
        }
        Expr::StructLit { type_name, .. } => Err(err(
            where_at,
            format!(
                "`{type_name} {{ … }}` は使えません。`new {type_name} {{ … }}` を使ってください"
            ),
        )),
        Expr::AnonStructLit { .. } => Err(err(
            where_at,
            "匿名 struct `{ … }` は式単体では使えません（`new Map<…> { (\"k\", { x: … }) }` の右側など）",
        )),
        Expr::New {
            type_name,
            type_args,
            entries,
            struct_fields,
            span,
        } => {
            if type_name == MAP_BUILTIN {
                infer_new_map(ctx, type_name, type_args, entries, struct_fields, span, where_at)
            } else {
                infer_new_struct(ctx, type_name, type_args, entries, struct_fields, span, where_at)
            }
        }
        Expr::ArrayLit { .. } => Err(err(
            where_at,
            "配列リテラルは式単体では使えません（select([users.id, …]) の引数など）",
        )),
        Expr::MethodCall {
            receiver,
            method,
            type_args,
            args,
            span,
        } => {
            if let Some(ty) = crate::sem::db::query::try_infer_pg_query_method(
                ctx, receiver, method, args, where_at,
            )? {
                return Ok(ty);
            }
            if let Expr::Variable { name, .. } = receiver.as_ref() {
                if name == KV_BUILTIN {
                    return infer_kv_builtin(ctx, method, args, span, where_at);
                }
                if name == PG_CONNECTION_BUILTIN {
                    if method == "open" {
                        return infer_pg_connection_open(ctx, args, span, where_at);
                    }
                    return Err(span_diag(
                        span,
                        format!(
                            "PgConnection.{method} は未対応です。組み込みは PgConnection.open のみです（インスタンスは conn.scalar / conn.close）"
                        ),
                    ));
                }
                if name == "Json" && method == "decode" {
                    return infer_json_decode(ctx, type_args, args, span, where_at);
                }
                if name == "Json" && method == "peekDecodeOk" {
                    if !type_args.is_empty() || !args.is_empty() {
                        return Err(span_diag(
                            span,
                            "Json.peekDecodeOk() に引数や型引数は付けられません",
                        ));
                    }
                    return Ok(ValType::Bool);
                }
                if name == "Http" {
                    return infer_http_builtin(ctx, method, args, span, where_at);
                }
            }
            if let Expr::Variable { name, .. } = receiver.as_ref() {
                if let Some(ValType::Struct(_)) = ctx.locals.get(name) {
                    return Err(span_diag(
                        span,
                        format!("struct 変数 {name} にメソッドはありません（MVP）"),
                    ));
                }
                if name == "console" {
                    if method != "log" {
                        return Err(span_diag(
                            span,
                            format!(
                                "console.{method} は未対応です。組み込みは console.log(...) のみです（import 不要）"
                            ),
                        ));
                    }
                    if args.is_empty() {
                        return Err(span_diag(
                            span,
                            "console.log には引数が 1 個以上必要です（すべて double）",
                        ));
                    }
                    for arg in args {
                        if infer_expr(ctx, arg, where_at)? != ValType::Double {
                            return Err(span_diag(
                                span,
                                "console.log の引数はすべて double です（MVP）",
                            ));
                        }
                    }
                    return Ok(ValType::Double);
                }
                if let Some(ValType::MapInstance { value_type, .. }) = ctx.locals.get(name) {
                    let value_type = value_type.clone();
                    return infer_map_instance_method(ctx, method, args, span, where_at, &value_type);
                }
                if let Some(ValType::ListInstance { element_type }) = ctx.locals.get(name) {
                    let element_type = element_type.clone();
                    return infer_list_instance_method(ctx, method, args, span, where_at, &element_type);
                }
                if ctx.locals.get(name) == Some(&ValType::PgConnectionInstance)
                    || ctx.params.get(name) == Some(&ValType::PgConnectionInstance)
                {
                    return infer_pg_connection_instance_method(ctx, method, args, span, where_at);
                }
                return Err(err(where_at, format!("未定義の変数です: {name}")));
            }
            if let Expr::Field { object, field } = receiver.as_ref() {
                if let Expr::Variable { name, .. } = object.as_ref() {
                    let struct_ty = ctx
                        .locals
                        .get(name)
                        .or_else(|| ctx.params.get(name));
                    if let Some(ValType::Struct(struct_name)) = struct_ty {
                        let fty =
                            struct_field_val_type(ctx.di, struct_name, field).map_err(|d| err(where_at, d.message))?;
                        if let Some(elem) = list_element_type_name(&fty) {
                            return infer_list_instance_method(
                                ctx, method, args, span, where_at, &elem,
                            );
                        }
                        if let Some(vt) = map_value_type_name(&fty) {
                            return infer_map_instance_method(ctx, method, args, span, where_at, &vt);
                        }
                    }
                }
            }
            let (field_name, recv_class) = match receiver.as_ref() {
                Expr::This => (String::new(), ctx.class.name.clone()),
                Expr::Field { object, field } => {
                    if !matches!(object.as_ref(), Expr::This) {
                        return Err(err(
                            where_at,
                            "メソッド呼び出しは this.フィールド.method() を想定しています",
                        ));
                    }
                    let ty = field_type(ctx.class, field)
                        .ok_or_else(|| err(where_at, format!("未知のフィールドです: {field}")))?;
                    if is_primitive_type(ty) {
                        return Err(err(
                            where_at,
                            format!("this.{field} はクラス型ではないためメソッドを呼べません"),
                        ));
                    }
                    (field.clone(), ty.to_string())
                }
                _ => {
                    return Err(err(
                        where_at,
                        "メソッド呼び出しのレシーバが不正です（this または this.フィールド.method() を想定）",
                    ));
                }
            };
            let recv = ctx
                .di
                .classes
                .get(&recv_class)
                .ok_or_else(|| err(where_at, format!("クラスが見つかりません: {recv_class}")))?;
            let m = recv
                .methods
                .iter()
                .find(|m| m.name == *method)
                .ok_or_else(|| {
                    let at = if field_name.is_empty() {
                        format!("this.{method}")
                    } else {
                        format!("this.{field_name}.{method}")
                    };
                    span_diag(
                        span,
                        format!("class {recv_class} にメソッド {method} がありません（{at}）"),
                    )
                })?;
            if args.len() != m.params.len() {
                return Err(span_diag(
                    span,
                    format!(
                        "引数の個数が合いません: {recv_class}.{method} は {} 個（いま: {}）",
                        m.params.len(),
                        args.len()
                    ),
                ));
            }
            let param_tys = method_param_types(ctx.di, m)?;
            for (arg, p) in args.iter().zip(&m.params) {
                let at = infer_expr(ctx, arg, where_at)?;
                let expected = param_tys
                    .get(&p.name)
                    .cloned()
                    .ok_or_else(|| Diagnostic::new("内部エラー: 仮引数型がありません".to_string()))?;
                if at != expected {
                    return Err(span_diag(
                        span,
                        format!(
                            "引数 `{}` の型が合いません（期待 {expected:?}、いま {at:?}）",
                            p.name
                        ),
                    ));
                }
            }
            method_return_type(ctx.di, &recv_class, method)
        }
        Expr::Call { callee, args, .. } => infer_extern_call(ctx, callee, args, where_at),
        Expr::Assign { name, value } => {
            let vt = infer_expr(ctx, value, where_at)?;
            if let Some(local) = ctx.locals.get(name) {
                if *local != vt {
                    return Err(err(
                        where_at,
                        format!("変数 {name} への代入の型が一致しません"),
                    ));
                }
            }
            Ok(vt)
        }
    }
}

fn check_struct_literal(
    ctx: &mut MethodTypes<'_>,
    type_name: &str,
    fields: &[(String, Expr)],
    where_at: &str,
) -> Result<(), Diagnostic> {
    let st = ctx.di.structs.get(type_name).ok_or_else(|| {
        Diagnostic::new(format!("{where_at}: 未知の struct です: {type_name}"))
    })?;
    for decl in &st.fields {
        let Some((_, lit_expr)) = fields.iter().find(|(n, _)| n == &decl.name) else {
            if decl.nullable {
                continue;
            }
            return Err(Diagnostic::new(format!(
                "{where_at}: struct {type_name} のリテラルにフィールド `{}` がありません",
                decl.name
            )));
        };
        let expected = struct_field_decl_type(decl, ctx.di)?;
        if matches!(lit_expr, Expr::Null) {
            if !decl.nullable {
                return Err(Diagnostic::new(format!(
                    "{where_at}: struct {type_name}.{} は null を許しません",
                    decl.name
                )));
            }
            continue;
        }
        let got = infer_expr(ctx, lit_expr, where_at)?;
        match &expected {
            ValType::Nullable(inner) => {
                if got != **inner {
                    return Err(Diagnostic::new(format!(
                        "{where_at}: struct {type_name}.{} の型が一致しません（期待 {inner:?}、いま {got:?}）",
                        decl.name
                    )));
                }
            }
            other => {
                if got != *other {
                    return Err(Diagnostic::new(format!(
                        "{where_at}: struct {type_name}.{} の型が一致しません（期待 {other:?}、いま {got:?}）",
                        decl.name
                    )));
                }
            }
        }
    }
    for (extra, _) in fields {
        if !st.fields.iter().any(|f| f.name == *extra) {
            return Err(Diagnostic::new(format!(
                "{where_at}: struct {type_name} にフィールド `{extra}` はありません"
            )));
        }
    }
    Ok(())
}

fn infer_new_struct(
    ctx: &mut MethodTypes<'_>,
    type_name: &str,
    type_args: &[String],
    entries: &[(Expr, Expr)],
    struct_fields: &[(String, Expr)],
    span: &Option<crate::ast::SourceSpan>,
    where_at: &str,
) -> Result<ValType, Diagnostic> {
    if !type_args.is_empty() {
        return Err(span_diag(
            span,
            format!("`new {type_name}<…>` は MVP では未対応です（struct は型引数なしの `new {type_name} {{ … }}`）"),
        ));
    }
    if !entries.is_empty() {
        return Err(span_diag(
            span,
            "struct の初期化は `new Point { x: …, y: … }` 形式です（Map の `(key, value)` 構文ではありません）",
        ));
    }
    if !ctx.di.structs.contains_key(type_name) {
        return Err(span_diag(
            span,
            format!("struct `{type_name}` が見つかりません"),
        ));
    }
    check_struct_literal(ctx, type_name, struct_fields, where_at)?;
    Ok(ValType::Struct(type_name.to_string()))
}

fn infer_new_map(
    ctx: &mut MethodTypes<'_>,
    _type_name: &str,
    type_args: &[String],
    entries: &[(Expr, Expr)],
    struct_fields: &[(String, Expr)],
    span: &Option<crate::ast::SourceSpan>,
    where_at: &str,
) -> Result<ValType, Diagnostic> {
    if !struct_fields.is_empty() {
        return Err(span_diag(
            span,
            "Map の初期化は `(key, value)` のタプル列です（struct フィールド構文ではありません）",
        ));
    }
    if type_args.len() != 2 {
        return Err(span_diag(
            span,
            "組み込み Map は型引数が 2 個必要です（例: `new Map<string, Point> { … }`）",
        ));
    }
    let key_type = &type_args[0];
    let value_type = &type_args[1];
    if key_type != PRIMITIVE_STRING {
        return Err(span_diag(
            span,
            format!("Map のキー型は `string` のみです（いま: {key_type}）"),
        ));
    }
    if value_type != PRIMITIVE_STRING && !ctx.di.structs.contains_key(value_type) {
        return Err(span_diag(
            span,
            format!("Map の値型 `{value_type}` が見つかりません（`string` または struct 名）"),
        ));
    }
    for (key, value) in entries {
        let kt = infer_expr(ctx, key, where_at)?;
        if kt != ValType::String {
            return Err(span_diag(span, "Map 初期化のキーは string です"));
        }
        infer_map_value_expr(ctx, value_type, value, where_at)?;
    }
    Ok(ValType::MapInstance {
        key_type: key_type.clone(),
        value_type: value_type.clone(),
    })
}

fn infer_map_value_expr(
    ctx: &mut MethodTypes<'_>,
    value_type: &str,
    expr: &Expr,
    where_at: &str,
) -> Result<(), Diagnostic> {
    if value_type == PRIMITIVE_STRING {
        if infer_expr(ctx, expr, where_at)? != ValType::String {
            return Err(err(where_at, "Map<string, string> の値は string です"));
        }
        return Ok(());
    }
    match expr {
        Expr::New {
            type_name,
            struct_fields,
            entries,
            type_args,
            ..
        } if entries.is_empty() && type_args.is_empty() => {
            if type_name != value_type {
                return Err(err(
                    where_at,
                    format!("Map の値型は {value_type} です（いま: {type_name}）"),
                ));
            }
            check_struct_literal(ctx, type_name, struct_fields, where_at)?;
            Ok(())
        }
        Expr::AnonStructLit { fields } => {
            check_struct_literal(ctx, value_type, fields, where_at)?;
            Ok(())
        }
        _ => {
            if infer_expr(ctx, expr, where_at)? != ValType::Struct(value_type.to_string()) {
                return Err(err(
                    where_at,
                    format!(
                        "Map<string, {value_type}> の値は `new {value_type} {{ … }}` または `{{ x: …, y: … }}` です"
                    ),
                ));
            }
            Ok(())
        }
    }
}

pub(crate) fn list_element_type_name(ty: &ValType) -> Option<String> {
    match ty {
        ValType::ListInstance { element_type } => Some(element_type.clone()),
        ValType::Nullable(inner) => list_element_type_name(inner.as_ref()),
        _ => None,
    }
}

pub(crate) fn map_value_type_name(ty: &ValType) -> Option<String> {
    match ty {
        ValType::MapInstance { value_type, .. } => Some(value_type.clone()),
        ValType::Nullable(inner) => map_value_type_name(inner.as_ref()),
        _ => None,
    }
}

fn infer_list_instance_method(
    ctx: &mut MethodTypes<'_>,
    method: &str,
    args: &[Expr],
    span: &Option<crate::ast::SourceSpan>,
    where_at: &str,
    element_type: &str,
) -> Result<ValType, Diagnostic> {
    let class = ctx
        .di
        .classes
        .get(LIST_BUILTIN)
        .ok_or_else(|| Diagnostic::new("内部エラー: 組み込み List がありません".to_string()))?;
    let m = class
        .methods
        .iter()
        .find(|m| m.name == method)
        .ok_or_else(|| {
            span_diag(
                span,
                format!("List にメソッド {method} がありません（length / getString / getInt）"),
            )
        })?;
    if args.len() != m.params.len() {
        return Err(span_diag(
            span,
            format!(
                "引数の個数が合いません: {method} は {} 個（いま: {}）",
                m.params.len(),
                args.len()
            ),
        ));
    }
    let param_tys = method_param_types(ctx.di, m)?;
    for (arg, p) in args.iter().zip(&m.params) {
        let at = infer_expr(ctx, arg, where_at)?;
        let expected = param_tys
            .get(&p.name)
            .cloned()
            .ok_or_else(|| Diagnostic::new("内部エラー: 仮引数型がありません".to_string()))?;
        if at != expected {
            return Err(span_diag(
                span,
                format!(
                    "引数 `{}` の型が合いません（期待 {expected:?}、いま {at:?}）",
                    p.name
                ),
            ));
        }
    }
    match method {
        "length" if args.is_empty() => Ok(ValType::Int),
        "getString" if element_type == PRIMITIVE_STRING => method_return_type(ctx.di, LIST_BUILTIN, method),
        "getInt" if element_type == PRIMITIVE_INT => method_return_type(ctx.di, LIST_BUILTIN, method),
        _ => Err(span_diag(
            span,
            format!("List<{element_type}> ではメソッド {method} は使えません"),
        )),
    }
}

fn infer_map_instance_method(
    ctx: &mut MethodTypes<'_>,
    method: &str,
    args: &[Expr],
    span: &Option<crate::ast::SourceSpan>,
    where_at: &str,
    value_type: &str,
) -> Result<ValType, Diagnostic> {
    let class = ctx
        .di
        .classes
        .get(MAP_BUILTIN)
        .ok_or_else(|| Diagnostic::new("内部エラー: 組み込み Map がありません".to_string()))?;
    let m = class
        .methods
        .iter()
        .find(|m| m.name == method)
        .ok_or_else(|| {
            span_diag(
                span,
                format!(
                    "Map にメソッド {method} がありません（setString / getString / getInt / setPoint / getPointInto）"
                ),
            )
        })?;
    match method {
        "getString" if value_type != PRIMITIVE_STRING => {
            return Err(span_diag(
                span,
                format!("Map<string, {value_type}> では getString は使えません"),
            ));
        }
        "getInt" if value_type != PRIMITIVE_INT => {
            return Err(span_diag(
                span,
                format!("Map<string, {value_type}> では getInt は使えません"),
            ));
        }
        "setString" if value_type != PRIMITIVE_STRING => {
            return Err(span_diag(
                span,
                format!("Map<string, {value_type}> では setString は使えません"),
            ));
        }
        _ => {}
    }
    if args.len() != m.params.len() {
        return Err(span_diag(
            span,
            format!(
                "引数の個数が合いません: {method} は {} 個（いま: {}）",
                m.params.len(),
                args.len()
            ),
        ));
    }
    let param_tys = method_param_types(ctx.di, m)?;
    for (arg, p) in args.iter().zip(&m.params) {
        let at = infer_expr(ctx, arg, where_at)?;
        let expected = param_tys
            .get(&p.name)
            .cloned()
            .ok_or_else(|| Diagnostic::new("内部エラー: 仮引数型がありません".to_string()))?;
        if at != expected {
            return Err(span_diag(
                span,
                format!(
                    "引数 `{}` の型が合いません（期待 {expected:?}、いま {at:?}）",
                    p.name
                ),
            ));
        }
    }
    method_return_type(ctx.di, MAP_BUILTIN, method)
}

fn infer_json_decode(
    ctx: &mut MethodTypes<'_>,
    type_args: &[String],
    args: &[Expr],
    span: &Option<crate::ast::SourceSpan>,
    where_at: &str,
) -> Result<ValType, Diagnostic> {
    if type_args.len() != 1 {
        return Err(span_diag(
            span,
            "Json.decode は型引数 1 個（struct 名）です。例: Json.decode<User>(req.body)",
        ));
    }
    let st = &type_args[0];
    if !ctx.di.structs.contains_key(st) {
        return Err(span_diag(
            span,
            format!("Json.decode の型引数 `{st}` は struct である必要があります"),
        ));
    }
    if args.len() != 1 {
        return Err(span_diag(
            span,
            "Json.decode は JSON 文字列 1 引数です",
        ));
    }
    if infer_expr(ctx, &args[0], where_at)? != ValType::String {
        return Err(span_diag(
            span,
            "Json.decode の引数は string（例: req.body）です",
        ));
    }
    Ok(ValType::Struct(st.clone()))
}

fn infer_pg_connection_open(
    ctx: &mut MethodTypes<'_>,
    args: &[Expr],
    span: &Option<crate::ast::SourceSpan>,
    where_at: &str,
) -> Result<ValType, Diagnostic> {
    if args.len() != 1 {
        return Err(span_diag(
            span,
            "PgConnection.open は conninfo 文字列 1 引数です",
        ));
    }
    if infer_expr(ctx, &args[0], where_at)? != ValType::String {
        return Err(span_diag(
            span,
            "PgConnection.open の引数は string です",
        ));
    }
    Ok(ValType::PgConnectionInstance)
}

fn infer_pg_connection_instance_method(
    ctx: &mut MethodTypes<'_>,
    method: &str,
    args: &[Expr],
    span: &Option<crate::ast::SourceSpan>,
    where_at: &str,
) -> Result<ValType, Diagnostic> {
    match method {
        "scalar" => {
            if args.len() != 1 {
                return Err(span_diag(
                    span,
                    "PgConnection.scalar は SQL 文字列 1 引数です",
                ));
            }
            if infer_expr(ctx, &args[0], where_at)? != ValType::String {
                return Err(span_diag(
                    span,
                    "PgConnection.scalar の引数は string です",
                ));
            }
            Ok(ValType::Double)
        }
        "close" => {
            if !args.is_empty() {
                return Err(span_diag(
                    span,
                    "PgConnection.close に引数は付けられません",
                ));
            }
            Ok(ValType::Double)
        }
        _ => Err(span_diag(
            span,
            format!(
                "PgConnection ではメソッド {method} は使えません（scalar / close のみ）"
            ),
        )),
    }
}

fn infer_kv_builtin(
    ctx: &mut MethodTypes<'_>,
    method: &str,
    args: &[Expr],
    span: &Option<crate::ast::SourceSpan>,
    where_at: &str,
) -> Result<ValType, Diagnostic> {
    match method {
        "set" => {
            if args.len() != 2 {
                return Err(span_diag(
                    span,
                    "Kv.set はキーと値の 2 引数です（いずれも string）",
                ));
            }
            if infer_expr(ctx, &args[0], where_at)? != ValType::String {
                return Err(span_diag(span, "Kv.set の第1引数は string です"));
            }
            if infer_expr(ctx, &args[1], where_at)? != ValType::String {
                return Err(span_diag(span, "Kv.set の第2引数は string です"));
            }
            Ok(ValType::Double)
        }
        "get" => {
            if args.len() != 1 {
                return Err(span_diag(span, "Kv.get はキー 1 引数です（string）"));
            }
            if infer_expr(ctx, &args[0], where_at)? != ValType::String {
                return Err(span_diag(span, "Kv.get の引数は string です"));
            }
            Ok(ValType::String)
        }
        "del" => {
            if args.len() != 1 {
                return Err(span_diag(span, "Kv.del はキー 1 引数です（string）"));
            }
            if infer_expr(ctx, &args[0], where_at)? != ValType::String {
                return Err(span_diag(span, "Kv.del の引数は string です"));
            }
            Ok(ValType::Double)
        }
        _ => Err(span_diag(
            span,
            format!(
                "Kv.{method} は未対応です。組み込みは Kv.set / Kv.get / Kv.del のみです（import 不要）"
            ),
        )),
    }
}

fn infer_http_builtin(
    ctx: &mut MethodTypes<'_>,
    method: &str,
    args: &[Expr],
    span: &Option<crate::ast::SourceSpan>,
    where_at: &str,
) -> Result<ValType, Diagnostic> {
    match method {
        HTTP_SERVE_METHOD => {
            check_http_serve(ctx, args, span, where_at)?;
            Ok(ValType::Double)
        }
        HTTP_PARSE_QUERY_METHOD => {
            if args.len() != 1 {
                return Err(span_diag(
                    span,
                    "Http.parseQuery は query 文字列 1 引数です",
                ));
            }
            if infer_expr(ctx, &args[0], where_at)? != ValType::String {
                return Err(span_diag(span, "Http.parseQuery の引数は string です"));
            }
            Ok(ValType::MapInstance {
                key_type: PRIMITIVE_STRING.to_string(),
                value_type: PRIMITIVE_STRING.to_string(),
            })
        }
        HTTP_GET_METHOD => {
            if args.len() != 1 {
                return Err(span_diag(span, "Http.get は URL 文字列 1 引数です"));
            }
            if infer_expr(ctx, &args[0], where_at)? != ValType::String {
                return Err(span_diag(span, "Http.get の引数は string です"));
            }
            Ok(ValType::String)
        }
        _ => Err(span_diag(
            span,
            format!(
                "Http.{method} は未対応です。組み込みは Http.serve / Http.parseQuery / Http.get です（import 不要）"
            ),
        )),
    }
}

pub(crate) fn check_http_serve(
    ctx: &mut MethodTypes<'_>,
    args: &[Expr],
    span: &Option<crate::ast::SourceSpan>,
    where_at: &str,
) -> Result<(), Diagnostic> {
    if args.len() != 2 {
        return Err(span_diag(
            span,
            "Http.serve は port（double）と this.フィールドの 2 引数です",
        ));
    }
    if infer_expr(ctx, &args[0], where_at)? != ValType::Double {
        return Err(span_diag(span, "Http.serve の第1引数は double（ポート）です"));
    }
    let handler_class = http_handler_class(ctx, &args[1], span, where_at)?;
    let class = ctx
        .di
        .classes
        .get(&handler_class)
        .ok_or_else(|| err(where_at, format!("クラスが見つかりません: {handler_class}")))?;
    let routes = ctx.di.decorator_artifacts.http_routes.get(&handler_class);
    let handle = class
        .methods
        .iter()
        .find(|m| m.name == HTTP_HANDLE_METHOD);
    if handle.is_none() && routes.is_none_or(|r| r.is_empty()) {
        return Err(span_diag(
            span,
            format!(
                "class {handler_class} に `handle(req: HttpRequest)` か `@Get` デコレータが必要です"
            ),
        ));
    }
    if let Some(routes) = routes {
        if !routes.is_empty() {
            if handle.is_some() {
                return Err(span_diag(
                    span,
                    format!("class {handler_class}: `handle()` と `@Get` は同時に使えません"),
                ));
            }
            if !ctx.di.structs.contains_key(HTTP_REQUEST_STRUCT) {
                return Err(span_diag(
                    span,
                    format!(
                        "struct `{HTTP_REQUEST_STRUCT}` がプログラムにありません（http-types などを import してください）"
                    ),
                ));
            }
            if !ctx.di.structs.contains_key(HTTP_RESPONSE_STRUCT) {
                return Err(span_diag(
                    span,
                    format!("struct `{HTTP_RESPONSE_STRUCT}` がプログラムにありません"),
                ));
            }
            return Ok(());
        }
    }
    let handle = handle.ok_or_else(|| {
        span_diag(
            span,
            format!("class {handler_class} に `handle(req: HttpRequest)` が必要です"),
        )
    })?;
    if handle.params.len() != 1 {
        return Err(span_diag(
            span,
            format!(
                "{handler_class}.handle は仮引数 1 個（`req: HttpRequest`）である必要があります"
            ),
        ));
    }
    let pty = resolve_method_param_type(ctx.di, &handle.params[0].type_name)?;
    if pty != ValType::Struct(HTTP_REQUEST_STRUCT.to_string()) {
        return Err(span_diag(
            span,
            format!(
                "{handler_class}.handle の仮引数は `{HTTP_REQUEST_STRUCT}` 型です（いま: `{}`）",
                handle.params[0].type_name
            ),
        ));
    }
    if !ctx.di.structs.contains_key(HTTP_REQUEST_STRUCT) {
        return Err(span_diag(
            span,
            format!("struct `{HTTP_REQUEST_STRUCT}` がプログラムにありません（http-types などを import してください）"),
        ));
    }
    if !ctx.di.structs.contains_key(HTTP_RESPONSE_STRUCT) {
        return Err(span_diag(
            span,
            format!("struct `{HTTP_RESPONSE_STRUCT}` がプログラムにありません"),
        ));
    }
    match method_return_type(ctx.di, &handler_class, HTTP_HANDLE_METHOD) {
        Ok(ValType::Struct(name)) if name == HTTP_RESPONSE_STRUCT => Ok(()),
        Ok(_) => Err(span_diag(
            span,
            format!("{handler_class}.handle() の戻りは `{HTTP_RESPONSE_STRUCT}` である必要があります"),
        )),
        Err(e) => Err(e),
    }
}

fn http_handler_class(
    ctx: &mut MethodTypes<'_>,
    expr: &Expr,
    span: &Option<crate::ast::SourceSpan>,
    where_at: &str,
) -> Result<String, Diagnostic> {
    match expr {
        Expr::Field { object, field } if matches!(object.as_ref(), Expr::This) => {
            let ty = field_type(ctx.class, field)
                .ok_or_else(|| err(where_at, format!("未知のフィールドです: {field}")))?;
            if is_primitive_type(ty) {
                return Err(span_diag(
                    span,
                    format!("Http.serve の第2引数はクラス型フィールドです（this.{field}）"),
                ));
            }
            Ok(ty.to_string())
        }
        _ => Err(span_diag(
            span,
            "Http.serve の第2引数は this.フィールド（クラス型）です",
        )),
    }
}

fn infer_extern_call(
    ctx: &mut MethodTypes<'_>,
    callee: &str,
    args: &[Expr],
    where_at: &str,
) -> Result<ValType, Diagnostic> {
    let func = ctx
        .di
        .extern_fns
        .get(callee)
        .ok_or_else(|| {
            err(
                where_at,
                format!(
                    "未定義の関数です: {callee}（extern で宣言し import してください）"
                ),
            )
        })?;
    if !func.is_extern {
        return Err(err(where_at, format!("内部エラー: {callee} は extern ではありません")));
    }
    if args.len() != func.params.len() {
        return Err(err(
            where_at,
            format!(
                "引数の個数が合いません: {callee} は {} 個（いま: {}）",
                func.params.len(),
                args.len()
            ),
        ));
    }
    let param_tys = extern_param_types(ctx.di, func)?;
    for (arg, p) in args.iter().zip(&func.params) {
        let at = infer_expr(ctx, arg, where_at)?;
        let expected = param_tys
            .get(&p.name)
            .cloned()
            .ok_or_else(|| Diagnostic::new("内部エラー: 仮引数型がありません".to_string()))?;
        if at != expected {
            return Err(err(
                where_at,
                format!(
                    "引数 `{}` の型が合いません（期待 {expected:?}、いま {at:?}）",
                    p.name
                ),
            ));
        }
    }
    extern_return_type(ctx.di, func)
}

fn field_type<'a>(class: &'a ClassDecl, field: &str) -> Option<&'a str> {
    class
        .ctor_params
        .iter()
        .find(|p| p.name == field)
        .map(|p| p.type_name.as_str())
}

fn err(where_at: &str, message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(format!("{}: {}", where_at, message.into()))
}

fn span_diag(span: &Option<crate::ast::SourceSpan>, message: impl Into<String>) -> Diagnostic {
    let mut d = Diagnostic::new(message);
    if let Some(s) = span {
        d = d.at(*s);
    }
    d
}