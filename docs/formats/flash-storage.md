---
type: Format
title: "ストレージとページ番号"
description: "セクタの構造と CRC、ページ番号の付き方、満杯や消去のときの動作"
tags: [storage]
x-klevar-synonyms: ["STORAGE_INSTANCE", "セクタ"]
generated: { by: claude-code/claude-opus-5-6, at: 2026-12-31T07:16:27Z }
sources:
  - id: device
    resource: "実機の測定（1台、firmware 1.1.20）"
    title: "実機の測定（1台、firmware 1.1.20）"
    x-klevar-accessed: 2026-12-30
  - id: nbramia-protocol
    resource: https://github.com/nbramia/pendant/blob/94633d24df8bd6c74504398392354dac03854a1c/docs/protocol.md
    title: "nbramia/pendant docs/protocol.md"
    x-klevar-accessed: 2026-12-30
  - id: firmware
    resource: https://github.com/COREkunas/RePendant/releases/tag/factory-app-v1.1.20-research
    title: "純正 firmware 1.1.20 のイメージ（静的解析）"
    x-klevar-accessed: 2026-12-30
  - id: nbramia-drain
    resource: https://github.com/nbramia/pendant/blob/94633d24df8bd6c74504398392354dac03854a1c/pendant_direct/usb/drain.py
    title: "nbramia/pendant drain.py"
    x-klevar-accessed: 2026-12-30
  - id: extractor-plan
    resource: https://github.com/justintormey/limitless-pendant-extractor/blob/aeb223f92a4a5f3d22aee26a8964abe1d4f05578/research/standalone-app-plan-v1.0.0.md
    title: "limitless-pendant-extractor の設計資料"
    x-klevar-accessed: 2026-12-30
---

# ストレージとページ番号

Pendant は録音と状態を、4096バイトのページ単位でフラッシュに書く。ページには増え続ける番号が付き、読み出す位置はその番号から決まる。

## 番号と位置の対応

ページ `i` は、論理セクタ `768 + i % 95232` にある。[^device][^nbramia-protocol] 番号そのものは95,232で折り返さず、32ビットの範囲で増え続ける。[^firmware]

1.1.20 の静的解析による、セクタの割り当ては次のとおり。[^firmware]

| セクタ | 用途 |
| --- | --- |
| 0〜15 | 保存状態（番号、起動回数など） |
| 512〜767 | 用途を特定できていない領域 |
| 768〜95999 | 録音 |

「論理」と付けるのは、フラッシュ変換層の [Dhara](https://github.com/dlbeer/dhara) が、論理セクタを物理ページに割り当て直すためである。[^firmware] `flash page read` で読む物理ページの番号は、論理セクタの番号と対応しない。

## セクタの構造

数値はリトルエンディアンである。

| 位置 | 長さ | 内容 | 根拠 |
| --- | ---: | --- | --- |
| `0x00` | 1 | 常に1 | 実機[^device] |
| `0x01` | 1 | 領域の番号。録音は2 | 実機[^device] |
| `0x02` | 4 | 保存セッションの番号 | 静的解析[^firmware]。値の増え方は実機と合う[^device] |
| `0x06` | 4 | 起動の番号 | 静的解析[^firmware]。再起動の前後で変わった[^device] |
| `0x0A` | 8 | ページを用意するたびに進む通し番号 | 静的解析[^firmware] |
| `0x12` | 4 | **ページ番号** | 実機[^device] |
| `0x16` | 8 | 書き込む直前の時刻（Unix 時刻の**秒**） | 実機[^device] |
| `0x1E` | 26 | 0 | 実機[^device] |
| `0x38` | 4 | 本体の長さ | 実機[^device] |
| `0x3C` | 可変 | [FlashPage](flash-page.md)。後ろは0で埋まる | 実機[^device] |
| `0xFFC` | 4 | `0x000`〜`0xFFB` の CRC-32（IEEE） | 実機[^device] |

`0x16` を除く「実機」の行は、実機の429ページすべてで成り立った。`0x16` は32ページで確かめた。[^device] 既存のツールが使っているのは `0x38` と `0x3C` だけである。nbramia/pendant は手前を「FTL のヘッダ」と呼ぶが[^nbramia-drain]、書いているのは Dhara ではなく、録音を保存する処理である。[^firmware]

消去済みのセクタでは、長さが `0xFFFFFFFF` になる。[^nbramia-protocol]

### `0x0A` と `0x12` の違い

実機の429ページでは、両者の値が同じだった。[^device] しかし、1.1.20 の静的解析では進む時点が違う。`0x0A` はページを用意したときに進み、`0x12` の番号は書き込むときに進む。書き込む前にページが失われると、`0x0A` だけが進む。[^firmware]

実機でも、[録音中の読み取り](../interfaces/usb-shell.md#録音中の再起動)で再起動を繰り返した後は、`0x0A` が `0x12` より5大きくなり、そのまま続いた。[^device] 満杯で書き込みを捨てた本体でもずれると推定できるが、この本体は満杯になったことがないので確かめていない。要求したページかどうかは `0x12` で確かめる。

## 古い内容を読む場合

論理セクタには、要求したページと違う内容が残ることがある。1.1.20 の静的解析では、次の2つの場合が見つかった。[^firmware]

- 書き込みに失敗しても、ページ番号は進む。その位置には前の内容が残る。
- `storage clear` は番号と `@STORAGE_INSTANCE` を作り直すだけで、録音の領域を消さない。上書きされるまで、以前の録音が正しい CRC を持ったまま残る。

前者は `0x12` の照合で見つかる。後者では番号まで一致することがあるので、`@OLDEST` から `@NEWEST` までの範囲だけを読む。

ただし、`storage clear` の後に2つが重なると、どちらの検査も通る。書き込みに失敗した位置に、消去前の同じ番号のページが残るためである。これを見つけるには、前後のページと比べる。番号の順に読んだとき、`0x06` の起動の番号、`0x0A` の通し番号は、前後のページの値の間に収まるはずである。収まらなければ、古いページと推定できる。`0x16` の時刻は、再起動で前へ戻ることがあるので[^device]、これだけでは判断しない。`storage clear` は起動の番号も0に戻すので[^firmware]、古いページの値は小さいとは限らない。

後者は、`storage clear` の後でも録音を読める可能性と、消したつもりの録音が残る危険を意味する。実機では確かめていない。

### `@OLDEST` より前のページ

実機で `@OLDEST` の1つ前のページを読むと、4096バイトすべてが `FF` だった。[^device] 解放されたページは消去済みと同じに見え、録音は読み出せないと推定できる。確かめたのは1ページだけで、フラッシュの物理ページに内容が残るかどうかは分からない。

## 番号が戻る場合

| 出来事 | ページ番号 | `@STORAGE_INSTANCE` | 以前の内容 |
| --- | --- | --- | --- |
| 95,232ページを超える | 増え続ける | 変わらない | 解放済みの位置から上書きされる |
| `storage clear`、Bluetooth の全消去 | 0に戻る | 変わる | 上書きまで残る |
| `storage full-wipe`、工場出荷状態への初期化 | 0に戻る | 変わる | 読めなくなる |
| 再起動 | 続きから進む | 変わらない | 残る |

表は 1.1.20 の静的解析による。[^firmware] 実機で見たのは再起動だけで、保存済みの録音は残り、番号は続いた。[^device] 録音中の異常による7回の再起動でも、番号が戻った様子はなかった。ただし、数ページ戻って上書きされた可能性までは除けない。

保存状態がフラッシュに書かれるのは約10秒ごとである。[^firmware] そのため、電源が急に落ちると番号が少し戻り、同じ番号が別の内容で使われるおそれがある。どこまで取り込んだかは、`@STORAGE_INSTANCE` とページ番号の組で管理する。

番号が前回より戻ったかどうかを見るだけでは足りない。戻った後に録音が進み、次の取り込みまでに前回の番号を超えることがあるためである。`@STORAGE_RUN` が前回から変わっていたら、取り込み済みの末尾のページを読み直して CRC を比べる。違っていれば、一致するページまでさかのぼって読み直す。

## 満杯になったとき

録音は止まり、古いページは上書きされない。空きページが0なら書き込みを捨てる処理が 1.1.20 にあり[^firmware]、nbramia/pendant も、満杯になると録音が止まると書いている。[^nbramia-protocol] limitless-pendant-extractor の設計資料は上書きを前提にしているが[^extractor-plan]、根拠となる観察を示していない。

空きを増やす方法は、Bluetooth の[削除コマンド](../interfaces/bluetooth.md#削除と再送)か、USB の `storage erase` と `storage clear` である。どれも録音を失う操作で、読み取りだけでは空きは増えない。

## 待機中のページ

USB につないだまま録音していないときも、状態とログだけのページが5〜6分ごとに増えた。間隔は、無言の録音モードと[待機モード](../devices/pendant.md#録音モードと待機モード)でほぼ同じだった。[^device]

約1分おきに増え続けたことが2回あり、どちらも[マイクが止まった](../interfaces/usb-shell.md#マイクの停止)後に始まった。間隔は60〜70秒で、`storage status` を1秒おきに送っても、4分間何も送らなくても同じだった。このときのページには、モーションセンサーの記録が約130個ずつ入っていた。[^device] 本体が録音中のつもりで記録を続け、ページが早く埋まると推定できる。約1分おきの増加は、マイクの停止を疑う手がかりになる。

ページ数の増加は、録音があったことを意味しない。このとき `@STORAGE_SESSION` は変わらないので、[録音と見分けられる](../interfaces/usb-shell.md#録音中かどうかの見分け方)。

## 未解決

| 問い | 読み取りだけの確かめ方 |
| --- | --- |
| 満杯を経験した本体で、`0x0A` と `0x12` はずれるか | 満杯になったことのある本体のページを読み、2つの値を比べる |
| `storage clear` の後、以前の録音を読めるか | 消去済みの本体で、`@NEWEST` より後ろのセクタを読み、CRC と起動の番号を見る |
| 折り返した後も、位置の式は成り立つか | `@NEWEST` が95,232を超えてから読み、`0x12` を照合する |
| 電源が落ちた後、番号は戻るか | 自然に電源が切れた後に `storage status` を読み、前回の `@NEWEST` と比べる |
| セクタ512〜767の用途は何か | セクタ512を読み、先頭の形を調べる。個人の情報を含みうるので、内容は公開しない |

[^device]: 実機の測定（1台、firmware 1.1.20）
[^nbramia-protocol]: [nbramia/pendant docs/protocol.md](https://github.com/nbramia/pendant/blob/94633d24df8bd6c74504398392354dac03854a1c/docs/protocol.md)
[^firmware]: [純正 firmware 1.1.20 のイメージ（静的解析）](https://github.com/COREkunas/RePendant/releases/tag/factory-app-v1.1.20-research)
[^nbramia-drain]: [nbramia/pendant drain.py](https://github.com/nbramia/pendant/blob/94633d24df8bd6c74504398392354dac03854a1c/pendant_direct/usb/drain.py)
[^extractor-plan]: [limitless-pendant-extractor の設計資料](https://github.com/justintormey/limitless-pendant-extractor/blob/aeb223f92a4a5f3d22aee26a8964abe1d4f05578/research/standalone-app-plan-v1.0.0.md)
