# 都市検索の macOS 版

Apple Silicon Mac で同じ版の開発 SDK の bin を PATH に追加し、このディレクトリで実行します。[Web 版](../store/README.md) と検索コンポーネントを共有します。

```sh
naxus build
NX_UI_PAINT_STAGE=4 naxus run
```

未指定または 0 で起動すると標準版になります。Release は `naxus build --release` と `NX_UI_PAINT_STAGE=4 naxus run --release` を使います。検索語と件数は端末にも出力されます。初期表示、京、大阪、札幌、クリアで 3、2、1、0、3 件となります。
