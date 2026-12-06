//! 字句・構文・AST（LLVM 非依存。`cargo check -p naxus-syntax` が速い）。

pub mod ast;
pub mod di;
pub mod layout;
pub mod lexer;
pub mod load;
pub mod naming;
pub mod parser;

pub use ast::Program;
pub use di::resolve;
pub use layout::{format_di_graph, storage_report};
pub use load::load_program;
pub use parser::parse_source_file;