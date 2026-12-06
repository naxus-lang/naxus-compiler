//! 字句・構文・AST（LLVM 非依存。`cargo check -p naxus-syntax` が速い）。

pub mod ast;
pub mod lexer;
pub mod parser;