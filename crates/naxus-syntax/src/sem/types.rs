//! 式・メソッドの値型（MVP: `double` と `string`）。

use std::collections::HashMap;

use crate::ast::{Block, ClassDecl, Expr, MethodDecl, Stmt, StructDecl};
use crate::di::ResolvedDi;
use crate::diagnostic::Diagnostic;
use crate::sem::builtin::MAP_BUILTIN;

pub const PRIMITIVE_DOUBLE: &str = "double";
pub const PRIMITIVE_STRING: &str = "string";
/// FFI・`this` 受け渡し用の不透明ポインタ（LLVM `ptr`）。
pub const PRIMITIVE_NATIVE: &str = "native";

pub const HTTP_SERVE_METHOD: &str = "serve";
pub const HTTP_HANDLE_METHOD: &str = "handle";
pub const HTTP_REQUEST_STRUCT: &str = "HttpRequest";
pub const HTTP_RESPONSE_STRUCT: &str = "HttpResponse";

const KV_BUILTIN: &str = "Kv";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValType {
    Double,
    String,
    Native,
    Struct(String),
    /// 組み込み `Map<K,V>` instance（`new Map<K,V> { … }`）。
    MapInstance { key_type: String, value_type: String },
}

pub fn struct_field_val_type(
    structs: &HashMap<String, StructDecl>,
    struct_name: &str,
    field: &str,
) -> Result<ValType, Diagnostic> {
    let st = structs.get(struct_name).ok_or_else(|| {
        Diagnostic::new(format!("struct が見つかりません: {struct_name}"))
    })?;
    let f = st
        .fields
        .iter()
        .find(|f| f.name == field)
        .ok_or_else(|| Diagnostic::new(format!("struct {struct_name} にフィールド {field} がありません")))?;
    primitive_name_to_val(&f.type_name).ok_or_else(|| {
        Diagnostic::new(format!("未知のフィールド型です: {}", f.type_name))
    })
}

fn primitive_name_to_val(name: &str) -> Option<ValType> {
    match name {
        PRIMITIVE_DOUBLE => Some(ValType::Double),
        PRIMITIVE_STRING => Some(ValType::String),
        PRIMITIVE_NATIVE => Some(ValType::Native),
        _ => None,
    }
}

pub fn is_primitive_type(name: &str) -> bool {
    matches!(name, PRIMITIVE_DOUBLE | PRIMITIVE_STRING)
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
    infer_method_return(di, class, m)
}

pub fn entry_run_return_type(di: &ResolvedDi) -> Result<ValType, Diagnostic> {
    method_return_type(di, &di.entry_class, &di.entry_method)
}

pub fn infer_method_return(
    di: &ResolvedDi,
    class: &ClassDecl,
    method: &MethodDecl,
) -> Result<ValType, Diagnostic> {
    let where_at = format!("class {}.{}()", class.name, method.name);
    let mut ctx = MethodTypes {
        class,
        di,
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
    if matches!(&ty, ValType::Struct(name) if name != HTTP_RESPONSE_STRUCT) {
        return Err(Diagnostic::new(format!(
            "{where_at}: メソッドの戻りに struct は使えません（MVP: `HttpResponse` のみ `handle()` で可）"
        )));
    }
    if matches!(ty, ValType::MapInstance { .. }) {
        return Err(Diagnostic::new(format!(
            "{where_at}: メソッドの戻りに Map は使えません（非コピー型は return 時に所有権が移動します）"
        )));
    }
    Ok(ty)
}

pub(crate) struct MethodTypes<'a> {
    pub(crate) class: &'a ClassDecl,
    pub(crate) di: &'a ResolvedDi,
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
    if type_name == PRIMITIVE_DOUBLE {
        return Ok(ValType::Double);
    }
    if type_name == PRIMITIVE_STRING {
        return Ok(ValType::String);
    }
    if di.structs.contains_key(type_name) {
        return Ok(ValType::Struct(type_name.to_string()));
    }
    if di.classes.contains_key(type_name) {
        return Err(Diagnostic::new(format!(
            "メソッド仮引数にクラス型 `{type_name}` は使えません（struct または暗黙 double のみ）"
        )));
    }
    Err(Diagnostic::new(format!(
        "メソッド仮引数の未知の型です: {type_name}"
    )))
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
    ctx: &MethodTypes<'_>,
    expr: &Expr,
    where_at: &str,
) -> Result<ValType, Diagnostic> {
    match expr {
        Expr::Number(_) => Ok(ValType::Double),
        Expr::String(_) => Ok(ValType::String),
        Expr::This => Ok(ValType::Native),
        Expr::Variable { name, span } => {
            if let Some(ty) = ctx.params.get(name) {
                return Ok(ty.clone());
            }
            if let Some(ty) = ctx.locals.get(name) {
                return Ok(ty.clone());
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
            let lt = infer_expr(ctx, left, where_at)?;
            let rt = infer_expr(ctx, right, where_at)?;
            if matches!(op.as_str(), "==" | "!=") && lt == ValType::String && rt == ValType::String {
                return Ok(ValType::Double);
            }
            if lt != ValType::Double || rt != ValType::Double {
                return Err(err(
                    where_at,
                    format!("演算子 {op} は数値どうし（または string の == / !=）でのみ使えます（MVP）"),
                ));
            }
            Ok(ValType::Double)
        }
        Expr::Ternary { cond, then_expr, else_expr } => {
            let ct = infer_expr(ctx, cond, where_at)?;
            if ct != ValType::Double {
                return Err(err(where_at, "条件式は数値である必要があります（MVP）"));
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
            let ValType::Struct(struct_name) = ot else {
                return Err(err(where_at, "フィールドアクセスは struct 変数に対してのみできます（MVP）"));
            };
            struct_field_val_type(&ctx.di.structs, &struct_name, field)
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
        Expr::MethodCall {
            receiver,
            method,
            args,
            span,
        } => {
            if let Expr::Variable { name, .. } = receiver.as_ref() {
                if name == KV_BUILTIN {
                    return infer_kv_builtin(ctx, method, args, span, where_at);
                }
                if name == "Http" {
                    if method != HTTP_SERVE_METHOD {
                        return Err(span_diag(
                            span,
                            format!(
                                "Http.{method} は未対応です。組み込みは Http.serve(port, this.フィールド) のみです（import 不要）"
                            ),
                        ));
                    }
                    check_http_serve(ctx, args, span, where_at)?;
                    return Ok(ValType::Double);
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
                if let Some(ValType::MapInstance { .. }) = ctx.locals.get(name) {
                    return infer_map_instance_method(ctx, method, args, span, where_at);
                }
                return Err(err(where_at, format!("未定義の変数です: {name}")));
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
    ctx: &MethodTypes<'_>,
    type_name: &str,
    fields: &[(String, Expr)],
    where_at: &str,
) -> Result<(), Diagnostic> {
    let st = ctx.di.structs.get(type_name).ok_or_else(|| {
        Diagnostic::new(format!("{where_at}: 未知の struct です: {type_name}"))
    })?;
    if fields.len() != st.fields.len() {
        return Err(Diagnostic::new(format!(
            "{where_at}: struct {type_name} のリテラルはフィールド {} 個が必要です（いま: {}）",
            st.fields.len(),
            fields.len()
        )));
    }
    for decl in &st.fields {
        let Some((_, lit_expr)) = fields.iter().find(|(n, _)| n == &decl.name) else {
            return Err(Diagnostic::new(format!(
                "{where_at}: struct {type_name} のリテラルにフィールド `{}` がありません",
                decl.name
            )));
        };
        let expected = primitive_name_to_val(&decl.type_name).ok_or_else(|| {
            Diagnostic::new(format!("未知のフィールド型です: {}", decl.type_name))
        })?;
        let got = infer_expr(ctx, lit_expr, where_at)?;
        if got != expected {
            return Err(Diagnostic::new(format!(
                "{where_at}: struct {type_name}.{} の型が一致しません（期待 {expected:?}、いま {got:?}）",
                decl.name
            )));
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
    ctx: &MethodTypes<'_>,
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
    ctx: &MethodTypes<'_>,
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
    ctx: &MethodTypes<'_>,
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

fn infer_map_instance_method(
    ctx: &MethodTypes<'_>,
    method: &str,
    args: &[Expr],
    span: &Option<crate::ast::SourceSpan>,
    where_at: &str,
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
                    "Map にメソッド {method} がありません（setString / getString / setPoint / getPointInto）"
                ),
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
    method_return_type(ctx.di, MAP_BUILTIN, method)
}

fn infer_kv_builtin(
    ctx: &MethodTypes<'_>,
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

pub(crate) fn check_http_serve(
    ctx: &MethodTypes<'_>,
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
    ctx: &MethodTypes<'_>,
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
    ctx: &MethodTypes<'_>,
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