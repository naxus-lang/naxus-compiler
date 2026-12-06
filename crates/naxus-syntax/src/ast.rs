//! Kaleidoscope 風 AST。

#[derive(Debug, Clone)]
pub enum Expr {
    Binary {
        op: char,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Call {
        callee: String,
        args: Vec<Expr>,
    },
    Number(f64),
    Variable(String),
}

#[derive(Debug, Clone)]
pub struct Prototype {
    pub name: String,
    pub args: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct FunctionAst {
    pub proto: Prototype,
    pub body: Option<Expr>,
    pub is_anon: bool,
}

pub const ANON_FN_NAME: &str = "anonymous";