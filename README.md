# naxus

LLVM 上で動く小さな言語のコンパイラです。**表面構文は TypeScript / JavaScript に近い**ほうを目指しています（Kaleidoscope のチュートリアル実装をベースに IR を生成）。

**naxus 本体（Rust）は LLVM にリンクしません。** `.nx` からテキストの LLVM IR（`.ll`）を出し、実行は mise 入りの `lli` / `clang` などに任せます。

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

## `.nx` をコンパイルする

| 場所 | 役割 |
|------|------|
| [`examples/`](examples/) | サンプルなどの `.nx` ソース |
| `out/` | コンパイル結果の `.ll`（`-o` 未指定時は入力パスをミラー。git 無視） |

**規約**

- **エントリは常に `main.nx`**。中身は `class App` のみ（`run()` が起動点）。
- **1 ファイル 1 クラス**。ファイル名は kebab-case（例: `sum-service.nx`）、クラス名は PascalCase（`SumService`）。
- 依存は **`import { SumService } from './sum-service.nx';`**。コンパイラは import をたどって読み込む。
- **コンパイル時 DI**: `App` からコンストラクタ型をたどった閉包だけを new し、循環はコンパイルエラー。ランタイム DI コンテナはなし。
- **DI の配置（既定）**: 1 回の **`malloc` アリーナ**に載せ、`App.run()` 後に `free`。`naxus graph` でグラフとバイト見積もり・スタック候補を表示。候補のときだけ `compile --di-stack` で従来のスタック `alloca` も可。
- **`console.log(x)`** — TypeScript と同様の **組み込み**（`import` 不要）。いまは **`double` 1 引数**。実体は [`runtime/naxus_rt.c`](runtime/naxus_rt.c)（内部で `printf`）。**実行は `mise run aot`**（`lli` だけではランタイム未リンク）。

[`examples/main.nx`](examples/main.nx):

```ts
import { SumService } from './sum-service.nx';

class App {
  constructor(private sum: SumService) {}

  run() {
    return this.sum.compute();
  }
}
```

[`examples/sum-service.nx`](examples/sum-service.nx) に `class SumService` を定義。

```sh
mise run build   # コンパイラ（Rust）を変えたあと
mise run nx      # .nx → .ll（target/debug/naxus。無ければ build）
mise run graph   # DI グラフ・配置見積もり
mise run aot     # nx のあと clang → out/examples/main を実行（推奨）
mise run lli     # llvm-as 検証のみ
```

## 言語（現状）

- `import { Name } from './file.nx';` / `class` / `constructor(private x: Type)` / `this.field.method()`
- **`console.log(expr);`** — 組み込み（クラス用 `import` とは別）
- 文・式: `let` / `return` / `if` / C 風 `for`、`//` コメント
- 数値は **すべて `double`**（コンストラクタの型名は DI 用）

## 便利なタスク

| タスク | 説明 |
|--------|------|
| `mise run doctor` | Rust / LLVM の確認 |
| `mise run build` | `cargo build` |
| `mise run nx` | `examples/main.nx` → `out/examples/main.ll`（`cargo run` ではなくコンパイラ直叩き） |
| `mise run aot` | `nx` + `clang` + `runtime/naxus_rt.c` → `out/examples/main`（exit 6） |
| `mise run lli` | `llvm-as` + `lli`（console 未使用の IR 向け） |
| `mise run test-nx` | コンパイルのスモークテスト |

## 次のステップ

- ライブラリ用の事前コンパイル・manifest（`naxus.toml`）
- 型チェックの強化・`console.log` の複数引数

## `.gitignore`

[gitignore.io](https://www.toptal.com/developers/gitignore?templates=windows,macos,linux,visualstudiocode,rust) のテンプレートから生成しています。