# ファイル一覧付きテキストメモ

Apple Silicon Mac と Metal に対応する macOS 開発 SDK の bin を PATH に追加し、このディレクトリで実行します。

```sh
naxus build
naxus run
```

Release は `naxus build --release` と `naxus run --release` を使います。起動時の作業ディレクトリにある documents 直下から通常の .txt ファイルを表示します。保存すると実際に内容が変わります。例を残す場合は「別名で保存…」を選びます。

一覧から UTF-8 の文書を開き、「分離」で編集欄を別窓へ移します。「左に戻す」「右に戻す」で一覧と再結合できます。編集中の文書を切り替えるときや終了するときは、保存、キャンセル、破棄を選べます。変換中は先に確定または取り消します。

[main.nx](main.nx) が文書操作を制御します。開発版の @naxus/desktop/document が提供する文書ウィンドウを一つ使います。ウィンドウや入力を実装する追加ソースは不要です。
