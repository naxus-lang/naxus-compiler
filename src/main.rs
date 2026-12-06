//! naxus: `.nx` → LLVM IR（`.ll`）。JIT は使わない。

mod codegen;

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::codegen::emit_module;
use naxus_syntax::ast::FunctionAst;
use naxus_syntax::parser::Parser;

fn parse_source(script: &str) -> Result<Vec<FunctionAst>, (usize, &'static str)> {
    let mut functions = Vec::new();
    for (i, line) in script.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        match Parser::new(line).parse_top_level() {
            Ok(f) => functions.push(f),
            Err(err) => return Err((i + 1, err)),
        }
    }
    if functions.is_empty() {
        Err((0, "有効な文がありません"))
    } else {
        Ok(functions)
    }
}

/// 既定: 入力パスを `out/` 以下にミラーした `.ll`（リポジトリ直下に出力しない）
fn default_output_path(input: &Path) -> PathBuf {
    PathBuf::from("out").join(input.with_extension("ll"))
}

fn compile_to_ll(input: &Path, output: &Path) -> Result<(), &'static str> {
    let script = fs::read_to_string(input).map_err(|_| "入力ファイルを読めません")?;
    let functions = match parse_source(&script) {
        Ok(f) => f,
        Err((line, err)) => {
            if line == 0 {
                eprintln!("!> {}: {err}", input.display());
            } else {
                eprintln!("!> {}:{line}: {err}", input.display());
            }
            return Err("パースに失敗しました");
        }
    };

    let ir = emit_module(&functions)?;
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
        match parse_source(trimmed) {
            Ok(fns) => match emit_module(&fns) {
                Ok(ir) => print!("{ir}"),
                Err(err) => eprintln!("!> {err}"),
            },
            Err((_, err)) => eprintln!("!> {err}"),
        }
    }
}

fn print_usage() {
    eprintln!(
        "\
naxus — `.nx` から LLVM IR を出力（コンパイラ本体は LLVM にリンクしない）

使い方:
  naxus compile <input.nx> [-o <output.ll>]
  naxus compile examples/main.nx # → out/examples/main.ll（-o 省略時）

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