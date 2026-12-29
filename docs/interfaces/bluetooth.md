---
type: Interface
title: "Bluetooth のプロトコル"
description: "Bluetooth LE での転送、ペアリング、削除の意味、転送の開始位置。加える価値の判断を含む"
tags: [bluetooth]
x-klevar-synonyms: ["BLE"]
generated: { by: claude-code/claude-opus-5-6, at: 2026-12-29T20:13:29Z }
sources:
  - id: device
    resource: "実機の測定（1台、firmware 1.1.20）"
    title: "実機の測定（1台、firmware 1.1.20）"
    x-klevar-accessed: 2026-12-30
  - id: aldrin-readme
    resource: https://github.com/aldrinjenson/pendant-sync/blob/2addaba6cf433818760f70d8c31069e258886010/README.md
    title: "aldrinjenson/pendant-sync README"
    x-klevar-accessed: 2026-12-30
  - id: extractor-readme
    resource: https://github.com/justintormey/limitless-pendant-extractor/blob/aeb223f92a4a5f3d22aee26a8964abe1d4f05578/README.md
    title: "limitless-pendant-extractor README"
    x-klevar-accessed: 2026-12-30
  - id: nbramia-protocol
    resource: https://github.com/nbramia/pendant/blob/94633d24df8bd6c74504398392354dac03854a1c/docs/protocol.md
    title: "nbramia/pendant docs/protocol.md"
    x-klevar-accessed: 2026-12-30
  - id: server-proto
    resource: https://github.com/MAkcanca/pendant-cli/blob/5e0eace94042096a74944861cc4d60060cd3aa8f/proto/server.proto
    title: "pendant-cli server.proto"
    x-klevar-accessed: 2026-12-30
  - id: limitful-pendant
    resource: https://github.com/andreibondarev/limitful/blob/f61fe98e65d4b3b7a393b7abb07ed31378fa018a/docs/pendant.md
    title: "limitful docs/pendant.md"
    x-klevar-accessed: 2026-12-30
  - id: firmware
    resource: https://github.com/COREkunas/RePendant/releases/tag/factory-app-v1.1.20-research
    title: "純正 firmware 1.1.20 のイメージ（静的解析）"
    x-klevar-accessed: 2026-12-30
  - id: omi-drain
    resource: https://github.com/BasedHardware/omi/blob/cf8f14385039b576744ecbe8ece8bf4f68683bb5/app/android/app/src/main/kotlin/com/friend/ios/limitless/LimitlessFlashDrainEngine.kt
    title: "Omi LimitlessFlashDrainEngine.kt"
    x-klevar-accessed: 2026-12-30
  - id: omi-drain-swift
    resource: https://github.com/BasedHardware/omi/blob/cf8f14385039b576744ecbe8ece8bf4f68683bb5/app/ios/Runner/Limitless/LimitlessFlashDrainEngine.swift
    title: "Omi LimitlessFlashDrainEngine.swift"
    x-klevar-accessed: 2026-12-30
  - id: unwind-main
    resource: https://github.com/nikivanoff/unwind/blob/e5da39bf1b0cca1a32298e82cd4418f951ec399b/worker/main.py
    title: "unwind main.py"
    x-klevar-accessed: 2026-12-30
  - id: wordfob-readme
    resource: https://github.com/upnorthmedia/wordfob/blob/5c05d4a6e0cf965597b9678f7dd887462e045df0/README.md
    title: "wordfob README"
    x-klevar-accessed: 2026-12-30
  - id: pendant-cli-readme
    resource: https://github.com/MAkcanca/pendant-cli/blob/5e0eace94042096a74944861cc4d60060cd3aa8f/README.md
    title: "pendant-cli README"
    x-klevar-accessed: 2026-12-30
---

# Bluetooth のプロトコル

Pendant は Bluetooth LE で録音を送る。プロトコルは公開されておらず、ここに書くのは、公式アプリから復元された定義、第三者のコード、firmware 1.1.20 の静的解析から分かったことである。この wiki の実機では、Bluetooth での読み取りを試していない。

## 追加する価値

USB で読めるなら、Bluetooth は必須ではない。加える価値があるのは、たまった録音を速く取り出したいときと、ケーブルなしで同期したいときである。

| | USB | Bluetooth |
| --- | --- | --- |
| 速さ | 録音の長さより遅い（実測[^device]） | 約10 KB/s（1.1.20[^aldrin-readme]）、約100 KB/s（版の記載なし[^extractor-readme]） |
| ペアリング | 不要 | 必要。相手は1台だけ |
| 読み取りの単位 | 任意のページ | 古い順の連続送信 |
| 空きを増やす方法 | 全消去など | ページ番号までの削除 |

約10 KB/s でも、USB の約4倍にあたる（1ページ4 KB を約1.6秒で読む場合との比較）。危険も増える。ペアリングのボタン操作は録音を消し、受信の確認がそのまま削除になる。加えるなら、削除を送らない読み取り専用から始めるのがよい。

## サービスと外枠

| 項目 | UUID |
| --- | --- |
| サービス | `632de001-604c-446b-a80f-7963e950f3fb` |
| 書き込み | `632de002-604c-446b-a80f-7963e950f3fb` |
| 通知 | `632de003-604c-446b-a80f-7963e950f3fb` |

どの書き込みと通知も、`{1: メッセージ番号, 2: 断片の番号, 3: 断片の数, 4: 中身}` という外枠を持つ。[^nbramia-protocol] メッセージ番号ごとに断片を集め、全部がそろってから読む。proto3 は0を省くので、番号の項目がなければ0とみなす。[^nbramia-protocol]

## コマンド

番号は、本体に送るメッセージの項目番号である。[^server-proto]

| 番号 | 内容 | 影響 |
| ---: | --- | --- |
| 6 | 時刻の設定 | 時計を変える |
| 7 | 指定した番号までのページの削除 | **録音を消す** |
| 8 | 送信の方法の切り替え | 録音は消さない |
| 10 | 工場出荷状態への初期化 | **すべて消す** |
| 11 | 再起動 | 接続が切れる |
| 14、21 | 機器の情報と状態の取得 | なし |
| 15 | ペアリングの解除 | 引数によって動作が変わる |
| 25 | 録音の全消去 | **録音を消す** |
| 27 | 出荷モード | 使わない |
| 28 | 公開鍵の設定 | [暗号化](../formats/encryption.md)を有効にする |
| 29、31 | ファームウェアの更新 | 使わない |

コマンド8は `{1: まとめて送る, 2: リアルタイム}` を取る。`{1,0}` が保存済みページの送信、`{0,1}` がリアルタイム送信、`{0,0}` が本体への録音だけである。[^nbramia-protocol]

## ペアリング

- コマンドを受け付けるのは、暗号化された接続だけである。ペアリングしていないと `Insufficient Encryption` で拒否される。[^limitful-pendant]
- 覚えられる相手は1台である。[^nbramia-protocol] 1.1.20 のイメージにも、古い相手を先に解除するよう求めて新しいペアリングを断る文言がある。[^firmware]
- 相手を替えるには、[録音を消すボタン操作](../devices/pendant.md#ボタン操作)か、録音を残せる USB の [`ble unpair`](usb-shell.md#ble-unpair) を使う。
- ペアリング済みの相手は、起動直後に自動で接続し、録音を受け取って削除することがある。実機では、このとき録音も止められた。[^device] 別の方法で取り出す前に、接続を切っておく。

## 転送の開始位置

資料は、削除していないページが次にどこから届くかで分かれる。nbramia/pendant は、最古のページではなく本体側の位置から再開するとし[^nbramia-protocol]、Omi は、削除しなかったページが次の回に届き直すことを前提にしている。[^omi-drain]

1.1.20 の静的解析では、どちらも部分的に正しい。[^firmware]

- 本体は、送った分だけ進む位置を RAM に持つ。1回の転送の中では、受信を確認しなくても先へ進む。
- `{1,0}` を受け取るたびに、その位置を最古のページへ戻す。

したがって 1.1.20 では、`{1,0}` を送り直すと、削除していないページが最古から届く。nbramia/pendant が確かめたのは 1.1.4 と 1.1.11 であり[^nbramia-protocol]、版による違いの可能性が残る。受け取る側は、どちらでも困らないようにページ番号で重複を除く。

## 削除と再送

コマンド7は、指定した番号**以下**のページをすべて消す。その後の最古は、指定した番号の次になる。[^nbramia-protocol] 1ページごとの受信確認はなく、これが唯一の確認手段である。

- 欠けたページより後ろの番号で削除すると、受け取っていないページも消える。Omi は受け取った番号の最大値で削除し、番号の連続を調べない。[^omi-drain-swift]
- 本体が CRC エラーで読めなかったページは、エラーの情報だけを送って飛ばす。[^firmware] メッセージの項目7がエラーを表す。[^server-proto]
- unwind のコードの注釈によると、1.1.20 は1回の削除で約4,500ページまでしか消さずに再起動し、続きは削除を送り直す必要がある。[^unwind-main] この wiki では確かめていない。

安全な例は wordfob で、最古から連続し、保存先から読み直して一致したページだけを消し、新しい側の数ページは残す。[^wordfob-readme]

転送の終わりを知らせるメッセージは、復元された定義に見当たらない。[^server-proto] Omi は、開始時に得た最新の番号に達したことで終わりと判断する。[^omi-drain]

## リアルタイム送信

firmware 1.1.4 と 1.1.11 では動く。[^nbramia-protocol] 1.1.20 では、pendant-cli が機能しないと書いている。[^pendant-cli-readme] 一方で、1.1.20 のイメージにはリアルタイム用の位置を進めて送る処理が残っている。[^firmware] 動かない理由は分かっていない。

## 未解決

Bluetooth の確認は、接続とコマンド8だけでも本体の状態を変える。録音は消えないが、USB の読み取りと同じ意味での「読み取りだけ」ではない。

| 問い | 録音を消さない確かめ方 |
| --- | --- |
| 1.1.20 の実機で、`{1,0}` のたびに最古へ戻るか | `{1,0}` で数ページを受け取り、`{0,0}` の後に再び `{1,0}` を送って、最初の番号を比べる。コマンド7は送らない |
| 1.1.20 でリアルタイム送信は動くか | `{0,1}` を30秒続け、種別が1のメッセージを数えてから `{0,0}` に戻す |
| macOS での速さはどれくらいか | `{1,0}` で約200ページを受け取り、時間を測る |
| ペアリングの失敗で、既存の相手が消えるか | 消さずに確かめる方法はない。1.1.20 には、失敗時に解除を呼ぶとみられる処理がある[^firmware] |

[^device]: 実機の測定（1台、firmware 1.1.20）
[^aldrin-readme]: [aldrinjenson/pendant-sync README](https://github.com/aldrinjenson/pendant-sync/blob/2addaba6cf433818760f70d8c31069e258886010/README.md)
[^extractor-readme]: [limitless-pendant-extractor README](https://github.com/justintormey/limitless-pendant-extractor/blob/aeb223f92a4a5f3d22aee26a8964abe1d4f05578/README.md)
[^nbramia-protocol]: [nbramia/pendant docs/protocol.md](https://github.com/nbramia/pendant/blob/94633d24df8bd6c74504398392354dac03854a1c/docs/protocol.md)
[^server-proto]: [pendant-cli server.proto](https://github.com/MAkcanca/pendant-cli/blob/5e0eace94042096a74944861cc4d60060cd3aa8f/proto/server.proto)
[^limitful-pendant]: [limitful docs/pendant.md](https://github.com/andreibondarev/limitful/blob/f61fe98e65d4b3b7a393b7abb07ed31378fa018a/docs/pendant.md)
[^firmware]: [純正 firmware 1.1.20 のイメージ（静的解析）](https://github.com/COREkunas/RePendant/releases/tag/factory-app-v1.1.20-research)
[^omi-drain]: [Omi LimitlessFlashDrainEngine.kt](https://github.com/BasedHardware/omi/blob/cf8f14385039b576744ecbe8ece8bf4f68683bb5/app/android/app/src/main/kotlin/com/friend/ios/limitless/LimitlessFlashDrainEngine.kt)
[^omi-drain-swift]: [Omi LimitlessFlashDrainEngine.swift](https://github.com/BasedHardware/omi/blob/cf8f14385039b576744ecbe8ece8bf4f68683bb5/app/ios/Runner/Limitless/LimitlessFlashDrainEngine.swift)
[^unwind-main]: [unwind main.py](https://github.com/nikivanoff/unwind/blob/e5da39bf1b0cca1a32298e82cd4418f951ec399b/worker/main.py)
[^wordfob-readme]: [wordfob README](https://github.com/upnorthmedia/wordfob/blob/5c05d4a6e0cf965597b9678f7dd887462e045df0/README.md)
[^pendant-cli-readme]: [pendant-cli README](https://github.com/MAkcanca/pendant-cli/blob/5e0eace94042096a74944861cc4d60060cd3aa8f/README.md)
