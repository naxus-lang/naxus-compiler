//! 意味解析（`double` 一本足・現行言語仕様）。

use std::collections::{HashMap, HashSet};

use crate::ast::{Block, ClassDecl, Expr, MethodDecl, Stmt};
use crate::di::ResolvedDi;
use crate::diagnostic::Diagnostic;

const ALLOWED_BINOPS: &[&str] = &["+", "-", "*", "/", "<", ">", "<=", ">=", "==", "!="];

pub fn check(di: &ResolvedDi) -> Result<(), Diagnostic> {
    for class in di.classes.values() {
        for method in &class.methods {
            let ctx = MethodCheck {
                class,
                di,
                params: method_param_set(method),
                locals: HashSet::new(),
            };
            check_block(&ctx, &method.body, &format!("class {}.{}()", class.name, method.name))?;
        }
    }
    Ok(())
}

struct MethodCheck<'a> {
    class: &'a ClassDecl,
    di: &'a ResolvedDi,
    params: HashSet<String>,
    locals: HashSet<String>,
}

impl MethodCheck<'_> {
    fn fields(&self) -> HashMap<&str, &str> {
        self.class
            .ctor_params
            .iter()
            .map(|p| (p.name.as_str(), p.type_name.as_str()))
            .collect()
    }
}

fn method_param_set(method: &MethodDecl) -> HashSet<String> {
    let mut s = HashSet::new();
    s.insert("this".to_string());
    for p in &method.params {
        s.insert(p.clone());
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

fn check_block(ctx: &MethodCheck<'_>, block: &Block, where_at: &str) -> Result<(), Diagnostic> {
    let mut ctx = ctx.clone_scope();
    for stmt in &block.stmts {
        check_stmt(&mut ctx, stmt, where_at)?;
    }
    Ok(())
}

impl MethodCheck<'_> {
    fn clone_scope(&self) -> Self {
        Self {
            class: self.class,
            di: self.di,
            params: self.params.clone(),
            locals: self.locals.clone(),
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
                check_expr(ctx, init, where_at)?;
            }
            ctx.locals.insert(name.clone());
        }
        Stmt::Return(expr) => check_expr(ctx, expr, where_at)?,
        Stmt::Expr(expr) => {
            check_expr(ctx, expr, where_at)?;
        }
        Stmt::If {
            cond,
            then_branch,
            else_branch,
        } => {
            check_expr(ctx, cond, where_at)?;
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
                check_expr(ctx, c, where_at)?;
            }
            check_block(ctx, body, where_at)?;
            if let Some(s) = step {
                check_expr(ctx, s, where_at)?;
            }
        }
        Stmt::Block(b) => check_block(ctx, b, where_at)?,
    }
    Ok(())
}

fn check_expr(ctx: &MethodCheck<'_>, expr: &Expr, where_at: &str) -> Result<(), Diagnostic> {
    match expr {
        Expr::Number(_) | Expr::This => Ok(()),
        Expr::Variable { name, span } => {
            if ctx.params.contains(name) || ctx.locals.contains(name) {
                return Ok(());
            }
            Err(span_diag(
                span,
                format!("未定義の変数です: {name}（{where_at}）"),
            ))
        }
        Expr::Binary { op, left, right } => {
            if !ALLOWED_BINOPS.contains(&op.as_str()) {
                return Err(err(where_at, "未対応の二項演算子です"));
            }
            check_expr(ctx, left, where_at)?;
            check_expr(ctx, right, where_at)
        }
        Expr::Ternary { cond, then_expr, else_expr } => {
            check_expr(ctx, cond, where_at)?;
            check_expr(ctx, then_expr, where_at)?;
            check_expr(ctx, else_expr, where_at)
        }
        Expr::Field { object, field } => {
            if !matches!(object.as_ref(), Expr::This) {
                return Err(err(where_at, "this.x のみ対応しています"));
            }
            if !ctx.fields().contains_key(field.as_str()) {
                return Err(err(where_at, format!("未知のフィールドです: {field}")));
            }
            Ok(())
        }
        Expr::MethodCall {
            receiver,
            method,
            args,
            span,
        } => {
            for arg in args {
                check_expr(ctx, arg, where_at)?;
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
                    return Ok(());
                }
                return Err(err(
                    where_at,
                    format!("未定義の変数です: {name}"),
                ));
            }
            let (field_name, recv_class) = match receiver.as_ref() {
                Expr::Field { object, field } => {
                    if !matches!(object.as_ref(), Expr::This) {
                        return Err(err(where_at, "メソッド呼び出しは this.フィールド.method() を想定しています"));
                    }
                    let fields = ctx.fields();
                    let ty = *fields
                        .get(field.as_str())
                        .ok_or_else(|| err(where_at, format!("未知のフィールドです: {field}")))?;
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
                    format!("class {recv_class} にメソッド {method} がありません（this.{field_name}.{method}）"),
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
            Ok(())
        }
        Expr::Call { callee, args } => {
            for arg in args {
                check_expr(ctx, arg, where_at)?;
            }
            Err(err(
                where_at,
                format!("トップレベル関数の呼び出し {callee}(...) は未対応です"),
            ))
        }
        Expr::Assign { name, value } => {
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
            check_expr(ctx, value, where_at)
        }
    }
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
