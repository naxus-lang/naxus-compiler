# naxus

LLVM 上で動くプログラミング言語を Rust + [inkwell](https://github.com/TheDan64/inkwell) で作るためのリポジトリです。

## 前提

- [mise](https://mise.jdx.dev/) がインストール済みであること
- 開発環境: **macOS Apple Silicon**（LLVM バイナリはこのプラットフォーム向けに pin しています）

mise が未導入の場合:

```sh
curl https://mise.run | sh
```

## ツールチェーン（バージョン固定）

| ツール | バージョン | 設定 |
|--------|------------|------|
| Rust | 1.88.0（inkwell 0.11 ビルドに必要） | [`mise.toml`](mise.toml) |
| LLVM | 20.1.8 (`llvmorg-20.1.8`) | [`mise.toml`](mise.toml) |
| inkwell | 0.11.0 + `llvm20-1` | [`Cargo.toml`](Cargo.toml) |

再現性のため [`mise.lock`](mise.lock) もリポジトリに含めています。バージョンを上げるときは `mise.toml` と `mise.lock` をセットで更新してください。

## セットアップ

プロジェクトルートで:

```sh
mise trust    # 初回のみ
mise install  # LLVM アーカイブは約 1.5GB のダウンロードがあります
mise run doctor
```

シェルで常にツールを使うには `mise activate` を有効にするか、コマンドごとに `mise exec -- …` を使います。

## ビルドと実行

```sh
mise run build
mise run run
```

（`mise exec -- cargo build` / `cargo run` でも可）

mise が設定する主な環境変数:

- `LLVM_SYS_201_PREFIX` — 事前ビルド LLVM のルート（`llvm-sys` 用）
- `LIBCLANG_PATH` — `${LLVM_ROOT}/lib`
- `DYLD_FALLBACK_LIBRARY_PATH` — macOS での `libLLVM` 実行時解決
- `RUSTFLAGS` — 静的 LLVM と同梱 `libc++` のリンク（`mise.toml` で設定）

## 便利なタスク

| タスク | 説明 |
|--------|------|
| `mise run doctor` | Rust / LLVM / `LLVM_SYS_201_PREFIX` の検証 |
| `mise run env-print` | `mise env` の表示 |
| `mise run build` | `cargo build` |
| `mise run run` | 定数式 `1.0 + 2.0` の LLVM IR 生成と JIT デモ |

## 次のステップ

- Kaleidoscope 風の字句・構文解析と `def` / 演算子の実装

## `.gitignore`

[gitignore.io](https://www.toptal.com/developers/gitignore?templates=windows,macos,linux,visualstudiocode,rust) のテンプレート（Windows / macOS / Linux / Visual Studio Code / Rust）から生成しています。