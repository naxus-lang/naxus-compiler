# HTTP（表層 .nx / 床 C）

- **表層**: このディレクトリの `HttpRequest` / `HttpResponse`、`HttpMatch` / `HttpResponses`、アプリの **Controller（エンドポイント別メソッド）** + **`AppRouter.handle` で振り分け**（`class` + DI）。
- **入口（MVP）**: 組み込み **`Http.serve(port, this.controller)`** — `import` 不要。のち std パッケージへ移す場合も、形は同じ。
- **実装**: [`../../runtime/naxus_http.c`](../../runtime/naxus_http.c)（AOT でリンク）。Controller の **`handle(req: HttpRequest) -> HttpResponse`** を C が呼ぶ。

例: [`../../examples/http/`](../../examples/http/)