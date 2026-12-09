//! 組み込みクラス・ランタイム（import 不要）。

use crate::ast::{Block, ClassDecl, MethodDecl, MethodParam, Stmt};

pub const MAP_BUILTIN: &str = "Map";

pub fn synthetic_map_class() -> ClassDecl {
    let stub = |name: &str, params: Vec<(&str, &str)>, ret_stmt: Stmt| MethodDecl {
        name: name.to_string(),
        decorators: vec![],
        params: params
            .into_iter()
            .map(|(n, ty)| MethodParam {
                name: n.to_string(),
                type_name: ty.to_string(),
            })
            .collect(),
        body: Block {
            stmts: vec![ret_stmt],
        },
    };
    ClassDecl {
        name: MAP_BUILTIN.to_string(),
        decorators: vec![],
        ctor_params: vec![],
        methods: vec![
            stub(
                "setString",
                vec![("key", "string"), ("v", "string")],
                Stmt::Return(crate::ast::Expr::Number(0.0)),
            ),
            stub(
                "getString",
                vec![("key", "string")],
                Stmt::Return(crate::ast::Expr::String(String::new())),
            ),
            stub(
                "setPoint",
                vec![("key", "string"), ("p", "Point")],
                Stmt::Return(crate::ast::Expr::Number(0.0)),
            ),
            stub(
                "getPointInto",
                vec![("key", "string"), ("dest", "Point")],
                Stmt::Return(crate::ast::Expr::Number(0.0)),
            ),
        ],
    }
}
