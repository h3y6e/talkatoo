# talkatoo

Limitless Pendant の録音を USB で Mac に取り込み、`.ogg` ファイルにする非公式のツールです。ファームウェア 1.1.20 の Pendant 1 台で動作を確かめています。

## 使い方

```sh
cargo build --release
target/release/talkatoo sync    # Pendant から新しい録音を取り込む
target/release/talkatoo status  # 空き容量と、まだ取り込んでいない量を表示する
```

Pendant を USB でつないで実行します。途中で止めても、次の `sync` が続きから取り込みます。Pendant の録音は消しません。

> [!NOTE]
> Pendant の録音中は読み取れないため、`sync` は話し声が 1 分間途切れるまで待ちます。取り込みには録音より長い時間がかかります。

## 関連

- [wiki](https://h3y6e.github.io/talkatoo/) — Limitless Pendant について分かっていること
- [nbramia/pendant](https://github.com/nbramia/pendant)、[justintormey/limitless-pendant-extractor](https://github.com/justintormey/limitless-pendant-extractor) — USB で読む方法の参考にした
