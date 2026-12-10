# I/O

床は組み込み + `runtime/*.c`。Postgres は **[`stdlib/db/`](../db/README.md)**。

| 層 | 役割 |
|----|------|
| **`PgAdapter`（例）** | bootstrap が `open` / `close`（[ADR 0024](https://github.com/naxus-lang/naxus-docs/blob/main/adr/compiler/0024-pg-datasource-lifecycle.md)） |
| **`Pg`（`stdlib/db/pg`）** | 業務注入 + txn owner（`@Transactional`） |
| **`*Service`** | `this.pg.select(...)` |

import は `stdlib/db/pg` 形式（リポジトリの `stdlib/` ルートから解決）。