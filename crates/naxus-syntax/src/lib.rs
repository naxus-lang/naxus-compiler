//! 字句・構文・AST（LLVM 非依存。`cargo check -p naxus-syntax` が速い）。

pub mod ast;
pub mod di;
pub mod lexer;
pub mod load;
pub mod naming;
pub mod parser;

pub use ast::Program;
pub use load::load_program;