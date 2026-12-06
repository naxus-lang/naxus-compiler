//! naxus: `.nx` → LLVM IR（`.ll`）。JIT は使わない。

mod codegen;

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::codegen::emit_module;
use naxus_syntax::load_program;
use naxus_syntax::parser::parse_source_file;
use naxus_syntax::Program;

/// 既定: 入力パスを `out/` 以下にミラーした `.ll`（リポジトリ直下に出力しない）
fn default_output_path(input: &Path) -> PathBuf {
    PathBuf::from("out").join(input.with_extension("ll"))
}

fn compile_to_ll(input: &Path, output: &Path) -> Result<(), &'static str> {
    let program = match load_program(input) {
        Ok(p) => p,
        Err(err) => {
            eprintln!("!> {err}");
            return Err("読み込みに失敗しました");
        }
    };

    let ir = match emit_module(&program) {
        Ok(ir) => ir,
        Err(err) => {
            eprintln!("!> codegen: {err}");
            return Err("コード生成に失敗しました");
        }
    };
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent).map_err(|_| "出力ディレクトリを作れません")?;
    }
    fs::write(output, ir).map_err(|_| "出力ファイルを書けません")?;
    eprintln!("wrote {}", output.display());
    Ok(())
}

fn repl() {
    eprintln!("REPL は未実装です。`naxus compile examples/main.nx` を使ってください。");
    loop {
        print!("?> ");
        io::stdout().flush().expect("stdout");
        let mut line = String::new();
        if io::stdin().read_line(&mut line).is_err() {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if matches!(trimmed, "quit" | "exit") {
            break;
        }
        let wrapped = format!("class App {{ run() {{ return {trimmed}; }} }}");
        let prog = match parse_source_file(&wrapped) {
            Ok(f) => Program {
                items: vec![naxus_syntax::ast::TopLevel::Class(f.class)],
            },
            Err((_, err)) => {
                eprintln!("!> {err}");
                continue;
            }
        };
        match emit_module(&prog) {
            Ok(ir) => print!("{ir}"),
            Err(err) => eprintln!("!> {err}"),
        }
    }
}

fn print_usage() {
    eprintln!(
        "\
naxus — `.nx` から LLVM IR を出力（コンパイラ本体は LLVM にリンクしない）

使い方:
  naxus compile <main.nx> [-o <output.ll>]
  naxus compile examples/main.nx # エントリ固定・import で他 .nx を読む

実行は LLVM ツール側（例: `mise run lli`）。"
    );
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();

    if args.len() <= 1 || args.iter().any(|a| a == "-h" || a == "--help") {
        print_usage();
        return ExitCode::SUCCESS;
    }

    let command = args[1].as_str();
    if command == "compile" {
        let input = match args.get(2) {
            Some(p) => PathBuf::from(p),
            None => {
                eprintln!("!> 入力 .nx を指定してください");
                return ExitCode::FAILURE;
            }
        };
        let output = if let Some(pos) = args.iter().position(|a| a == "-o" || a == "--output") {
            args.get(pos + 1)
                .map(PathBuf::from)
                .unwrap_or_else(|| default_output_path(&input))
        } else {
            default_output_path(&input)
        };

        return if compile_to_ll(&input, &output).is_ok() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }

    if command.ends_with(".nx") || Path::new(command).extension().is_some_and(|e| e == "nx") {
        let input = PathBuf::from(command);
        let output = default_output_path(&input);
        return if compile_to_ll(&input, &output).is_ok() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }

    if command == "repl" {
        repl();
        return ExitCode::SUCCESS;
    }

    eprintln!("!> 未知のコマンドです。`naxus --help`");
    ExitCode::FAILURE
}