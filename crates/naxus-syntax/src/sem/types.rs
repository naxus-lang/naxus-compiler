//! 式・メソッドの値型（MVP: `double` と `string`）。

use std::collections::HashMap;

use crate::ast::{Block, ClassDecl, Expr, MethodDecl, Stmt};
use crate::di::ResolvedDi;
use crate::diagnostic::Diagnostic;

pub const PRIMITIVE_DOUBLE: &str = "double";
pub const PRIMITIVE_STRING: &str = "string";

pub const HTTP_SERVE_METHOD: &str = "serve";
pub const HTTP_HANDLE_METHOD: &str = "handle";

const KV_BUILTIN: &str = "Kv";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValType {
    Double,
    String,
}

pub fn is_primitive_type(name: &str) -> bool {
    matches!(name, PRIMITIVE_DOUBLE | PRIMITIVE_STRING)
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
        params: method_param_set(method),
        locals: HashMap::new(),
    };
    let mut found: Option<ValType> = None;
    for stmt in &method.body.stmts {
        if let Some(ty) = return_type_from_stmt(&mut ctx, stmt, &where_at)? {
            match found {
                None => found = Some(ty),
                Some(prev) if prev == ty => {}
                Some(prev) => {
                    return Err(Diagnostic::new(format!(
                        "{where_at}: return の型が一致しません（{prev:?} と {ty:?}）"
                    )));
                }
            }
        }
    }
    found.ok_or_else(|| {
        Diagnostic::new(format!(
            "{where_at}: return がないか、return の型を決定できません"
        ))
    })
}

pub(crate) struct MethodTypes<'a> {
    pub(crate) class: &'a ClassDecl,
    pub(crate) di: &'a ResolvedDi,
    pub(crate) params: HashMap<String, ValType>,
    pub(crate) locals: HashMap<String, ValType>,
}

fn method_param_set(method: &MethodDecl) -> HashMap<String, ValType> {
    let mut m = HashMap::new();
    for p in &method.params {
        m.insert(p.clone(), ValType::Double);
    }
    m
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
                        Some(prev) if prev == ty => {}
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
                Some(prev) if prev == ty => {}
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
        Expr::This => Err(err(where_at, "this 単体は式として使えません")),
        Expr::Variable { name, span } => {
            if let Some(ty) = ctx.params.get(name) {
                return Ok(*ty);
            }
            if let Some(ty) = ctx.locals.get(name) {
                return Ok(*ty);
            }
            Err(span_diag(
                span,
                format!("未定義の変数です: {name}（{where_at}）"),
            ))
        }
        Expr::Binary { op, left, right } => {
            let lt = infer_expr(ctx, left, where_at)?;
            let rt = infer_expr(ctx, right, where_at)?;
            if lt != ValType::Double || rt != ValType::Double {
                return Err(err(
                    where_at,
                    format!("演算子 {op} は数値どうしでのみ使えます（MVP）"),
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
            if !matches!(object.as_ref(), Expr::This) {
                return Err(err(where_at, "this.x のみ対応しています"));
            }
            if !field_type(ctx.class, field).is_some() {
                return Err(err(where_at, format!("未知のフィールドです: {field}")));
            }
            Err(err(
                where_at,
                format!("this.{field} は値として使えません（メソッド呼び出しを使ってください）"),
            ))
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
                return Err(err(where_at, format!("未定義の変数です: {name}")));
            }
            for arg in args {
                let at = infer_expr(ctx, arg, where_at)?;
                if at != ValType::Double {
                    return Err(span_diag(
                        span,
                        "メソッド引数は MVP では double のみです",
                    ));
                }
            }
            let (field_name, recv_class) = match receiver.as_ref() {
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
                        "メソッド呼び出しのレシーバが不正です（this.フィールド.method() を想定）",
                    ));
                }
            };
            method_return_type(ctx.di, &recv_class, method).map_err(|e| {
                if e.message.contains("メソッド") {
                    span_diag(
                        span,
                        format!(
                            "class {recv_class} にメソッド {method} がありません（this.{field_name}.{method}）"
                        ),
                    )
                } else {
                    e
                }
            })
        }
        Expr::Call { callee, .. } => Err(err(
            where_at,
            format!("トップレベル関数の呼び出し {callee}(...) は未対応です"),
        )),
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
    match method_return_type(ctx.di, &handler_class, HTTP_HANDLE_METHOD) {
        Ok(ValType::String) => Ok(()),
        Ok(_) => Err(span_diag(
            span,
            format!("{handler_class}.handle() の戻りは string である必要があります"),
        )),
        Err(_) => Err(span_diag(
            span,
            format!("class {handler_class} に string を返す handle() が必要です"),
        )),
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