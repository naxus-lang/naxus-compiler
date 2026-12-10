//! 意味解析（プリミティブ: `double` / `int` / `boolean` / `string`）。

use std::collections::{HashMap, HashSet};

use crate::ast::{Block, ClassDecl, Expr, MethodDecl, Stmt};
use crate::di::ResolvedDi;
use crate::diagnostic::Diagnostic;
use crate::sem::builtin::{LIST_BUILTIN, MAP_BUILTIN, PG_CONNECTION_BUILTIN};
use crate::sem::ownership::{check_expr_uses_locals, check_return_ownership, OwnershipCtx};
use crate::sem::types::{
    entry_run_return_type, infer_expr, infer_method_return, is_primitive_type,
    list_element_type_name, map_value_type_name, method_param_types, struct_field_val_type,
    MethodTypes, ValType,
};

const ALLOWED_BINOPS: &[&str] = &["+", "-", "*", "/", "<", ">", "<=", ">=", "==", "!="];

pub fn check(di: &ResolvedDi) -> Result<(), Diagnostic> {
    for class in di.classes.values() {
        if class.name == MAP_BUILTIN
            || class.name == LIST_BUILTIN
            || class.name == PG_CONNECTION_BUILTIN
        {
            continue;
        }
        for method in &class.methods {
            let where_at = format!("class {}.{}()", class.name, method.name);
            let param_types = method_param_types(di, method)?;
            let mut ctx = MethodCheck {
                class,
                di,
                params: method_param_set(method),
                param_types,
                locals: HashSet::new(),
                local_types: HashMap::new(),
                moved_locals: HashSet::new(),
            };
            check_block(&mut ctx, &method.body, &where_at)?;
            infer_method_return(di, class, method)?;
        }
    }
    entry_run_return_type(di)?;
    Ok(())
}

struct MethodCheck<'a> {
    class: &'a ClassDecl,
    di: &'a ResolvedDi,
    params: HashSet<String>,
    param_types: HashMap<String, ValType>,
    locals: HashSet<String>,
    local_types: HashMap<String, ValType>,
    moved_locals: HashSet<String>,
}

impl<'a> MethodCheck<'a> {
    fn ownership_ctx(&self) -> OwnershipCtx<'_> {
        OwnershipCtx {
            class: self.class,
            di: self.di,
            params: &self.params,
            locals: &self.locals,
            local_types: &self.local_types,
            param_types: &self.param_types,
        }
    }
}

fn method_param_set(method: &MethodDecl) -> HashSet<String> {
    let mut s = HashSet::new();
    s.insert("this".to_string());
    for p in &method.params {
        s.insert(p.name.clone());
    }
    s
}

fn method_arity(classes: &HashMap<String, ClassDecl>, class_name: &str, method: &str) -> Option<usize> {
    let class = classes.get(class_name)?;
    class
        .methods
        .iter()
        .find(|m| m.name == method)
        .map(|m| m.params.len())
}

fn check_block(ctx: &mut MethodCheck<'_>, block: &Block, where_at: &str) -> Result<(), Diagnostic> {
    for stmt in &block.stmts {
        check_stmt(ctx, stmt, where_at)?;
    }
    Ok(())
}

impl MethodCheck<'_> {
    fn types_ctx(&self) -> MethodTypes<'_> {
        MethodTypes {
            class: self.class,
            di: self.di,
            params: self.param_types.clone(),
            locals: self.local_types.clone(),
        }
    }
}

fn check_stmt(ctx: &mut MethodCheck<'_>, stmt: &Stmt, where_at: &str) -> Result<(), Diagnostic> {
    match stmt {
        Stmt::Let { name, init } => {
            if name == "this" {
                return Err(err(where_at, "this は let で宣言できません"));
            }
            if ctx.params.contains(name) || ctx.locals.contains(name) {
                return Err(err(where_at, format!("変数 {name} はすでに宣言されています")));
            }
            if let Some(init) = init {
                check_expr_uses_locals(
                    &ctx.ownership_ctx(),
                    init,
                    where_at,
                    &ctx.moved_locals,
                )?;
                check_expr(ctx, init, where_at)?;
            }
            let ty = if let Some(init) = init {
                infer_expr(&ctx.types_ctx(), init, where_at)?
            } else {
                ValType::Double
            };
            ctx.locals.insert(name.clone());
            ctx.local_types.insert(name.clone(), ty);
            ctx.moved_locals.remove(name);
        }
        Stmt::Return(expr) => {
            check_expr_uses_locals(
                &ctx.ownership_ctx(),
                expr,
                where_at,
                &ctx.moved_locals,
            )?;
            {
                let oc = OwnershipCtx {
                    class: ctx.class,
                    di: ctx.di,
                    params: &ctx.params,
                    locals: &ctx.locals,
                    local_types: &ctx.local_types,
                    param_types: &ctx.param_types,
                };
                check_return_ownership(&oc, expr, where_at, &mut ctx.moved_locals)?;
            }
            check_expr(ctx, expr, where_at)?;
        }
        Stmt::Expr(expr) => {
            check_expr_uses_locals(
                &ctx.ownership_ctx(),
                expr,
                where_at,
                &ctx.moved_locals,
            )?;
            check_expr(ctx, expr, where_at)?;
        }
        Stmt::If {
            cond,
            then_branch,
            else_branch,
        } => {
            infer_expr(&ctx.types_ctx(), cond, where_at)?;
            check_block(ctx, then_branch, where_at)?;
            if let Some(eb) = else_branch {
                check_block(ctx, eb, where_at)?;
            }
        }
        Stmt::For {
            init,
            cond,
            step,
            body,
        } => {
            if let Some(init) = init {
                check_stmt(ctx, init, where_at)?;
            }
            if let Some(c) = cond {
                infer_expr(&ctx.types_ctx(), c, where_at)?;
            }
            check_block(ctx, body, where_at)?;
            if let Some(s) = step {
                infer_expr(&ctx.types_ctx(), s, where_at)?;
            }
        }
        Stmt::Block(b) => check_block(ctx, b, where_at)?,
    }
    Ok(())
}

fn check_expr(ctx: &mut MethodCheck<'_>, expr: &Expr, where_at: &str) -> Result<(), Diagnostic> {
    if let Expr::Binary { op, .. } = expr {
        if !ALLOWED_BINOPS.contains(&op.as_str()) {
            return Err(err(where_at, "未対応の二項演算子です"));
        }
    }
    if let Expr::MethodCall {
        receiver,
        method,
        type_args: _,
        args,
        span,
    } = expr
    {
        if let Expr::Variable { name, .. } = receiver.as_ref() {
            if name == "console"
                || name == "Http"
                || name == "Kv"
                || name == "Json"
                || name == PG_CONNECTION_BUILTIN
            {
                infer_expr(&ctx.types_ctx(), expr, where_at)?;
                return Ok(());
            }
            if matches!(
                ctx.local_types.get(name),
                Some(ValType::MapInstance { .. } | ValType::ListInstance { .. })
            ) || matches!(
                ctx.local_types.get(name).or_else(|| ctx.param_types.get(name)),
                Some(ValType::PgConnectionInstance)
            ) {
                infer_expr(&ctx.types_ctx(), expr, where_at)?;
                return Ok(());
            }
        }
        if let Expr::Field { object, field } = receiver.as_ref() {
            if let Expr::Variable { name, .. } = object.as_ref() {
                let struct_ty = ctx
                    .local_types
                    .get(name)
                    .or_else(|| ctx.param_types.get(name));
                if let Some(ValType::Struct(struct_name)) = struct_ty {
                    if let Ok(fty) = struct_field_val_type(ctx.di, struct_name, field) {
                        if list_element_type_name(&fty).is_some()
                            || map_value_type_name(&fty).is_some()
                        {
                            infer_expr(&ctx.types_ctx(), expr, where_at)?;
                            return Ok(());
                        }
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
                let fields: HashMap<_, _> = ctx
                    .class
                    .ctor_params
                    .iter()
                    .map(|p| (p.name.as_str(), p.type_name.as_str()))
                    .collect();
                let ty = *fields
                    .get(field.as_str())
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
        let Some(expected) = method_arity(&ctx.di.classes, &recv_class, method) else {
            return Err(span_diag(
                span,
                format!(
                    "class {recv_class} にメソッド {method} がありません（this.{field_name}.{method}）"
                ),
            ));
        };
        if args.len() != expected {
            return Err(span_diag(
                span,
                format!(
                    "引数の個数が合いません: {recv_class}.{method} は {expected} 個、呼び出しは {} 個",
                    args.len()
                ),
            ));
        }
    }
    if let Expr::Assign { name, value } = expr {
        if name == "this" {
            return Err(err(where_at, "this への代入はできません"));
        }
        if ctx.params.contains(name) && !ctx.locals.contains(name) {
            return Err(err(where_at, "引数への代入はできません"));
        }
        if !ctx.locals.contains(name) {
            return Err(err(
                where_at,
                format!("代入先の変数がありません（先に let {name} = … で宣言してください）"),
            ));
        }
        let vt = infer_expr(&ctx.types_ctx(), value, where_at)?;
        if ctx.local_types.get(name) != Some(&vt) {
            return Err(err(
                where_at,
                format!("変数 {name} への代入の型が一致しません"),
            ));
        }
        ctx.moved_locals.remove(name);
        return Ok(());
    }
    if let Expr::Variable { name, span } = expr {
        if ctx.moved_locals.contains(name) {
            return Err(span_diag(
                span,
                format!(
                    "変数 `{name}` は所有権が移動済みのため参照できません（`return` で非コピー型を返した後など）"
                ),
            ));
        }
        if !ctx.params.contains(name) && !ctx.locals.contains(name) {
            return Err(span_diag(
                span,
                format!("未定義の変数です: {name}（{where_at}）"),
            ));
        }
    }
    infer_expr(&ctx.types_ctx(), expr, where_at)?;
    Ok(())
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