//! naxus AST（TypeScript 風・1 ファイル 1 クラス）。

#[derive(Debug, Clone, Copy, Default)]
pub struct SourceSpan {
    pub line: u32,
    pub column: u32,
}

impl From<crate::lexer::Span> for SourceSpan {
    fn from(s: crate::lexer::Span) -> Self {
        Self {
            line: s.line as u32,
            column: s.col as u32,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Program {
    pub items: Vec<TopLevel>,
}

#[derive(Debug, Clone)]
pub struct SourceFile {
    pub imports: Vec<ImportDecl>,
    pub class: ClassDecl,
}

#[derive(Debug, Clone)]
pub struct ImportDecl {
    pub names: Vec<String>,
    pub path: String,
}

#[derive(Debug, Clone)]
pub enum TopLevel {
    Function(FunctionAst),
    Class(ClassDecl),
}

#[derive(Debug, Clone)]
pub struct ClassDecl {
    pub name: String,
    pub ctor_params: Vec<CtorParam>,
    pub methods: Vec<MethodDecl>,
}

#[derive(Debug, Clone)]
pub struct CtorParam {
    pub name: String,
    pub type_name: String,
}

#[derive(Debug, Clone)]
pub struct MethodDecl {
    pub name: String,
    pub params: Vec<String>,
    pub body: Block,
}

#[derive(Debug, Clone)]
pub struct FunctionAst {
    pub name: String,
    pub params: Vec<String>,
    pub body: Option<Block>,
    pub is_extern: bool,
}

#[derive(Debug, Clone)]
pub struct Block {
    pub stmts: Vec<Stmt>,
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Let {
        name: String,
        init: Option<Expr>,
    },
    Return(Expr),
    Expr(Expr),
    If {
        cond: Expr,
        then_branch: Block,
        else_branch: Option<Block>,
    },
    For {
        init: Option<Box<Stmt>>,
        cond: Option<Expr>,
        step: Option<Expr>,
        body: Block,
    },
    Block(Block),
}

#[derive(Debug, Clone)]
pub enum Expr {
    Binary {
        op: String,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Ternary {
        cond: Box<Expr>,
        then_expr: Box<Expr>,
        else_expr: Box<Expr>,
    },
    Call {
        callee: String,
        args: Vec<Expr>,
    },
    MethodCall {
        receiver: Box<Expr>,
        method: String,
        args: Vec<Expr>,
        span: Option<SourceSpan>,
    },
    Field {
        object: Box<Expr>,
        field: String,
    },
    Assign {
        name: String,
        value: Box<Expr>,
    },
    This,
    Number(f64),
    String(String),
    Variable {
        name: String,
        span: Option<SourceSpan>,
    },
}