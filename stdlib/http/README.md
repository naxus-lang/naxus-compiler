# HTTP（表層 .nx / 床 C）

- **表層**: このディレクトリの `HttpRequest` / `HttpResponse`、デコレータ定義 **`Get` / `Controller`**（`@decorator()` 付き class、`get.nx` / `controller.nx`）、任意で `HttpMatch` / `HttpResponses`（手書きルータ用）。
- **ルーティング（推奨）**: アプリ class のメソッドに `@Get("/path")` 等。compile-time handler が `handle(req)` を合成。
- **入口（MVP）**: 組み込み **`Http.serve(port, this.controller)`** — `import` 不要。のち std パッケージへ移す場合も、形は同じ。
- **実装**: [`../../runtime/naxus_http.c`](../../runtime/naxus_http.c)（AOT でリンク）。Controller の **`handle(req: HttpRequest) -> HttpResponse`** を C が呼ぶ。

例: [`../../examples/http/`](../../examples/http/)