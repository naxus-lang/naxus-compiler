# DB（表層 .nx / 床 C）

Postgres MVP。**アプリ例に `naxus_pg_*` を書かない** — FFI は `stdlib/db` に閉じる。

| 型 | import | 役割 |
|----|--------|------|
| **`Pg`** | `stdlib/db/pg` | 接続 owner + `connect` / `disconnect` / `from` / `select` / `many`（MVP 戻り `double` や `List<Row>` 等） |
| **`PgSettings`** | アプリ側 | `conninfo()` など |
| **`PgAdapter`** | アプリ側 | Nest 風 lifecycle（`open` / `close` → `Pg` に委譲）。bootstrap が `open`/`close` |
| **`*Service`** | — | `constructor(private pg: Pg)` + [`@Transactional()`](transactional.nx) |

例: [`../../examples/pg/`](../../examples/pg/)（ローカル確認: `mise run pg-init` → `mise run aot-pg`）— 床: [`../../runtime/naxus_pg.c`](../../runtime/naxus_pg.c) ほか JSON/List