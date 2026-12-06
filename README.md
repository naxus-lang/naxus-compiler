# naxus

LLVM 上で動くプログラミング言語（Kaleidoscope 風）のコンパイラです。

**naxus 本体（Rust）は LLVM にリンクしません。** `.nx` からテキストの LLVM IR（`.ll`）を出し、実行は mise 入りの `lli` / `clang` などに任せます（JIT もコンパイラに組み込まない）。

## 前提

- [mise](https://mise.jdx.dev/) がインストール済みであること
- 開発環境: **macOS Apple Silicon**（LLVM バイナリはこのプラットフォーム向けに pin）

## ツールチェーン（バージョン固定）

| ツール | バージョン | 用途 |
|--------|------------|------|
| Rust | 1.88.0 | naxus コンパイラのビルド |
| LLVM | 20.1.8 | `lli` / `clang` で `.ll` を実行・リンク（将来） |

[`mise.toml`](mise.toml) と [`mise.lock`](mise.lock) で固定しています。

## セットアップ

```sh
mise trust    # 初回のみ
mise install
mise run doctor
```

## コンパイラのビルド（速い）

```sh
mise run check          # 構文クレートのみ（秒未満）
mise run check-all      # コンパイラ全体（LLVM リンクなし）
mise run build          # naxus 実行ファイル
```

`cargo build` が 1〜2 分かかっていたのは **inkwell / 静的 LLVM リンク** の名残です。いまは **通常は数秒以内** です。`cargo clean` は滅多に不要です。

## `.nx` をコンパイルする

| 場所 | 役割 |
|------|------|
| [`examples/`](examples/) | サンプルなどの `.nx` ソース |
| `out/` | コンパイル結果の `.ll`（`-o` 未指定時は入力パスをミラー。git 無視） |

[`examples/main.nx`](examples/main.nx) の例:

```nx
def add(x y) x+y
def main() add(1 2)
```

```sh
mise run nx
# → out/examples/main.ll を生成（生成物は out/ 以下のみ）

mise run lli    # 任意: LLVM の lli で実行
```

手動:

```sh
mise exec -- cargo run -- compile examples/main.nx
mise exec -- lli out/examples/main.ll
```

## 言語（現状）

[Kaleidoscope](https://llvm.org/docs/tutorial/MyFirstLanguageFrontend/LangImpl01.html) 第2〜3章相当:

- `def` / `extern`、四則演算、括弧、関数呼び出し
- 仮引数・呼び出しは `add(1 2)` または `add(1, 2)` のように空白/カンマ区切り

## 便利なタスク

| タスク | 説明 |
|--------|------|
| `mise run doctor` | Rust / LLVM の確認 |
| `mise run build` | `cargo build` |
| `mise run nx` | `examples/main.nx` → `out/examples/main.ll` |
| `mise run lli` | `out/examples/main.ll` を `lli` で実行 |
| `mise run test-nx` | コンパイルのスモークテスト |

## 次のステップ

- `clang` でネイティブ実行ファイルへ（`main` の呼び出し規約など）
- `if` / `for` / 組み込み関数
- 将来必要なら inkwell / JIT を **別クレート** で

## `.gitignore`

[gitignore.io](https://www.toptal.com/developers/gitignore?templates=windows,macos,linux,visualstudiocode,rust) のテンプレートから生成しています。