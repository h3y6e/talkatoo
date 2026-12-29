# talkatoo

Limitless Pendant の録音を USB で Mac に取り込み、`.ogg` ファイルにする非公式のツールです。ファームウェア 1.1.20 の Pendant 1 台で動作を確かめています。

## 使い方

```sh
cargo build --release
target/release/talkatoo pull 1200-1231    # Pendant からページをコピーする
target/release/talkatoo export 1200-1231  # .ogg に変換する
```

Pendant の録音は消しません。

> [!WARNING]
> Pendant の録音中は読み取れません。`pull` は話し声が 1 分間ないことを確かめてから始め、録音が始まると止まります。もう一度実行すると続きから再開します。

## 関連

- [wiki](https://h3y6e.github.io/talkatoo/) — Limitless Pendant について分かっていること
- [nbramia/pendant](https://github.com/nbramia/pendant)、[justintormey/limitless-pendant-extractor](https://github.com/justintormey/limitless-pendant-extractor) — USB で読む方法の参考にした
