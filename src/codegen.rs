//! LLVM IR をテキストで生成（inkwell / ランタイム LLVM リンクなし）。

use std::collections::HashMap;

use naxus_syntax::ast::{Expr, FunctionAst, Prototype};

pub fn emit_module(functions: &[FunctionAst]) -> Result<String, &'static str> {
    let mut out = String::from("; ModuleID = 'naxus'\nsource_filename = \"naxus\"\n\n");

    let mut decls = Vec::new();
    let mut defs = Vec::new();
    for f in functions {
        if f.body.is_none() {
            decls.push(emit_declare(&f.proto)?);
        } else {
            defs.push(emit_define(f)?);
        }
    }

    let need_gap = !decls.is_empty() && !defs.is_empty();
    for d in &decls {
        out.push_str(d);
        out.push('\n');
    }
    if need_gap {
        out.push('\n');
    }
    for d in &defs {
        out.push_str(d);
        out.push('\n');
    }
    Ok(out)
}

fn param_types_llvm(argc: usize) -> String {
    std::iter::repeat_n("double", argc)
        .collect::<Vec<_>>()
        .join(", ")
}

fn param_names_llvm(args: &[String]) -> String {
    args.iter()
        .map(|name| format!("double %{name}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn emit_declare(proto: &Prototype) -> Result<String, &'static str> {
    Ok(format!(
        "declare double @{}({})",
        proto.name,
        param_types_llvm(proto.args.len())
    ))
}

fn emit_define(func: &FunctionAst) -> Result<String, &'static str> {
    let proto = &func.proto;
    let body = func.body.as_ref().ok_or("関数本体がありません")?;
    let mut ctx = FnEmit::new(&proto.args);
    let ret = ctx.emit_expr(body)?;
    let mut s = format!(
        "define double @{}({}) {{\nentry:\n",
        proto.name,
        param_names_llvm(&proto.args)
    );
    s.push_str(&ctx.lines.join("\n"));
    if !ctx.lines.is_empty() {
        s.push('\n');
    }
    s.push_str(&format!("  ret double {ret}\n}}\n"));
    Ok(s)
}

struct FnEmit<'a> {
    param_names: HashMap<String, ()>,
    tmp: usize,
    lines: Vec<String>,
    _args: &'a [String],
}

impl<'a> FnEmit<'a> {
    fn new(args: &'a [String]) -> Self {
        let param_names = args.iter().map(|a| (a.clone(), ())).collect();
        Self {
            param_names,
            tmp: 0,
            lines: Vec::new(),
            _args: args,
        }
    }

    fn fresh(&mut self) -> String {
        let n = self.tmp;
        self.tmp += 1;
        format!("%tmp{n}")
    }

    fn emit_expr(&mut self, expr: &Expr) -> Result<String, &'static str> {
        match expr {
            Expr::Number(n) => Ok(format_float(*n)),
            Expr::Variable(name) => {
                if self.param_names.contains_key(name) {
                    Ok(format!("%{name}"))
                } else {
                    Err("未定義の変数です")
                }
            }
            Expr::Binary { op, left, right } => {
                let lhs = self.emit_expr(left)?;
                let rhs = self.emit_expr(right)?;
                let inst = match op {
                    '+' => "fadd",
                    '-' => "fsub",
                    '*' => "fmul",
                    '/' => "fdiv",
                    _ => return Err("未対応の二項演算子です"),
                };
                let tmp = self.fresh();
                self.lines
                    .push(format!("  {tmp} = {inst} double {lhs}, {rhs}"));
                Ok(tmp)
            }
            Expr::Call { callee, args } => {
                let mut arg_vals = Vec::with_capacity(args.len());
                for arg in args {
                    arg_vals.push(self.emit_expr(arg)?);
                }
                let tmp = self.fresh();
                let list = arg_vals
                    .iter()
                    .map(|v| format!("double {v}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                self.lines
                    .push(format!("  {tmp} = call double @{callee}({list})"));
                Ok(tmp)
            }
        }
    }
}

fn format_float(n: f64) -> String {
    if !n.is_finite() {
        return "0.000000e+00".to_string();
    }
    let s = format!("{:.6e}", n);
    let (mant, exp) = s.split_once('e').unwrap_or((&s, "0"));
    let exp = exp.trim_start_matches('+');
    format!("{mant}e+{exp}")
}