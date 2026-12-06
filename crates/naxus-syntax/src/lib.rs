//! 字句・構文・AST（LLVM 非依存。`cargo check -p naxus-syntax` が速い）。
//!
//! ## LSP / コンパイラ共有の入口
//!
//! - `parse_source_file`, `load_program`, `resolve`, `check`
//! - 診断は `Diagnostic`（段階的に file / line / column を埋める）

pub mod ast;
pub mod check;
pub mod di;
pub mod diagnostic;
pub mod layout;
pub mod lexer;
pub mod load;
pub mod naming;
pub mod parser;

pub use ast::Program;
pub use check::check;
pub use di::resolve;
pub use diagnostic::Diagnostic;
pub use layout::{format_di_graph, storage_report};
pub use load::load_program;
pub use parser::parse_source_file;