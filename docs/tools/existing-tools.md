---
type: Tool
title: "既存のツールの比較"
description: "Pendant から録音を読む第三者のツールの、読み方、録音を消す時点、録音を失う欠陥"
tags: [comparison]
generated: { by: claude-code/claude-opus-5-6, at: 2026-12-31T07:16:27Z }
sources:
  - id: nbramia-protocol
    resource: https://github.com/nbramia/pendant/blob/94633d24df8bd6c74504398392354dac03854a1c/docs/protocol.md
    title: "nbramia/pendant docs/protocol.md"
    x-klevar-accessed: 2026-12-30
  - id: nbramia-drain
    resource: https://github.com/nbramia/pendant/blob/94633d24df8bd6c74504398392354dac03854a1c/pendant_direct/usb/drain.py
    title: "nbramia/pendant drain.py"
    x-klevar-accessed: 2026-12-30
  - id: extractor-ogg
    resource: https://github.com/justintormey/limitless-pendant-extractor/blob/aeb223f92a4a5f3d22aee26a8964abe1d4f05578/tools/extractor.py
    title: "limitless-pendant-extractor extractor.py"
    x-klevar-accessed: 2026-12-30
  - id: limitful-usb
    resource: https://github.com/andreibondarev/limitful/blob/f61fe98e65d4b3b7a393b7abb07ed31378fa018a/src/limitful/usb.py
    title: "limitful usb.py"
    x-klevar-accessed: 2026-12-30
  - id: omi-drain-swift
    resource: https://github.com/BasedHardware/omi/blob/cf8f14385039b576744ecbe8ece8bf4f68683bb5/app/ios/Runner/Limitless/LimitlessFlashDrainEngine.swift
    title: "Omi LimitlessFlashDrainEngine.swift"
    x-klevar-accessed: 2026-12-30
  - id: pendant-cli-session
    resource: https://github.com/MAkcanca/pendant-cli/blob/5e0eace94042096a74944861cc4d60060cd3aa8f/src/pendant_client/session.py
    title: "pendant-cli session.py"
    x-klevar-accessed: 2026-12-30
  - id: pendant-cli-cli
    resource: https://github.com/MAkcanca/pendant-cli/blob/5e0eace94042096a74944861cc4d60060cd3aa8f/src/pendant_client/cli.py
    title: "pendant-cli cli.py"
    x-klevar-accessed: 2026-12-30
  - id: aldrin-readme
    resource: https://github.com/aldrinjenson/pendant-sync/blob/2addaba6cf433818760f70d8c31069e258886010/README.md
    title: "aldrinjenson/pendant-sync README"
    x-klevar-accessed: 2026-12-30
  - id: aldrin-sync
    resource: https://github.com/aldrinjenson/pendant-sync/blob/2addaba6cf433818760f70d8c31069e258886010/pendant_sync.py
    title: "aldrinjenson/pendant-sync pendant_sync.py"
    x-klevar-accessed: 2026-12-30
  - id: limitful-cli
    resource: https://github.com/andreibondarev/limitful/blob/f61fe98e65d4b3b7a393b7abb07ed31378fa018a/src/limitful/cli.py
    title: "limitful cli.py"
    x-klevar-accessed: 2026-12-30
  - id: wordfob-readme
    resource: https://github.com/upnorthmedia/wordfob/blob/5c05d4a6e0cf965597b9678f7dd887462e045df0/README.md
    title: "wordfob README"
    x-klevar-accessed: 2026-12-30
  - id: unwind-protocol
    resource: https://github.com/nikivanoff/unwind/blob/e5da39bf1b0cca1a32298e82cd4418f951ec399b/docs/PROTOCOL.md
    title: "unwind PROTOCOL.md"
    x-klevar-accessed: 2026-12-30
  - id: flash-page-proto
    resource: https://github.com/MAkcanca/pendant-cli/blob/5e0eace94042096a74944861cc4d60060cd3aa8f/proto/flash_page.proto
    title: "pendant-cli flash_page.proto"
    x-klevar-accessed: 2026-12-30
---

# 既存のツールの比較

純正ファームウェアの Pendant と通信するコードを持つプロジェクトは、GitHub で31件見つかった（2026年12月30日、サービスの UUID のコード検索と `limitless pendant` のリポジトリ検索）。このうち、USB で録音を読むのは2件だけである。どれも実行しておらず、内容はコードと資料から読んだ。

## USB で読むツール

| | nbramia/pendant | limitless-pendant-extractor |
| --- | --- | --- |
| 環境 | Linux、Python | macOS、Python |
| 確かめた版 | 1.1.4、1.1.11[^nbramia-protocol] | 記載なし |
| 録音の消去 | **既定で `storage clear` を送る**[^nbramia-drain] | しない[^extractor-ogg] |
| ページの解釈 | 長さの項目と Protocol Buffers[^nbramia-drain] | バイト列の並びを探す[^extractor-ogg] |
| 読む範囲 | `OLDEST` から `NEWEST` まで[^nbramia-drain] | 既定ではセクタ70016〜95999の固定。手前の録音は読まない[^extractor-ogg] |
| 途中で切れた出力 | 検出せず、そのページを飛ばす[^nbramia-drain] | 1バイトでもあれば成功とする[^extractor-ogg] |
| ページ番号と CRC の照合 | しない[^nbramia-drain] | しない[^extractor-ogg] |

どちらも `ftl read_sector` で読むので、録音モードのまま使うと[マイクが止まる](../interfaces/usb-shell.md#マイクの停止)おそれがある。

nbramia/pendant は位置の式と FlashPage の資料が最も詳しい。ただし、取り出しのコードには録音を失う経路がある。

- 読めなかったページを飛ばして先へ進み、最後に全消去する。[^nbramia-drain]
- 新しいページを読む途中で止まると、残りを読まないまま次の回へ進む。最新の番号を、読み終える前に保存するためである。[^nbramia-drain]
- 開始後に増えたページを読まずに全消去する。[^nbramia-drain]

limitful も USB を使うが、送るのは状態の確認と `ble unpair` だけで、送れるコマンドを一覧に限っている。[^limitful-usb]

## Bluetooth で読むツール

違いが出るのは、[録音を消す時点](../interfaces/bluetooth.md#削除と再送)である。

| ツール | 環境 | 消す時点 | 注意 |
| --- | --- | --- | --- |
| Omi | iOS、Android | 25ページごと、ディスクに書いた後 | 番号の連続を調べない[^omi-drain-swift] |
| pendant-cli | Python | 1ページごと、**ディスクに書く前**[^pendant-cli-session] | 受信分を最後にまとめて書く。中身を見るための `inspect` もページを消す[^pendant-cli-cli] |
| aldrinjenson/pendant-sync | macOS、pendant-cli を利用 | pendant-cli と同じ | 同期に失敗すると、受信分のフォルダを消す[^aldrin-sync] |
| limitful | macOS、スマートフォン | `sync` は指定したときだけ、`watch` は既定で消す[^limitful-cli] | |
| wordfob | iOS | 保存先から読み直して一致した、連続するページだけ[^wordfob-readme] | 削除の条件が最も厳しい部類 |
| unwind | Windows | 利用者が指示したときだけ[^unwind-protocol] | 照合が済んだ範囲に限る |

この調査で読んだ範囲では、Omi か pendant-cli を元にしたツールが多かった。たとえば nbramia/pendant は Omi を参照実装とし[^nbramia-protocol]、aldrinjenson/pendant-sync は pendant-cli を呼び出す。[^aldrin-readme] pendant-cli の `proto/` は公式 Android アプリから復元した定義で、項目の名前を知るのに最も役立つ。[^flash-page-proto]

## 書き換え用のファームウェア

[RePendant](https://github.com/COREkunas/RePendant) と [limitless-libre](https://github.com/shade-familiar/limitless-libre) は、純正の代わりに動かすファームウェアを目指す。録音を取り出すツールではない。

## 食い違いと判定

| 論点 | 判定 |
| --- | --- |
| [暗号化の方式](../formats/encryption.md#方式) | P-256 と AES-128-GCM。1.1.20 の静的解析による |
| [Bluetooth の転送の開始位置](../interfaces/bluetooth.md#転送の開始位置) | 1.1.20 では、要求のたびに最古へ戻る。静的解析による |
| [満杯のときの動作](../formats/flash-storage.md#満杯になったとき) | 録音が止まる |
| [ページの時刻の意味](../formats/flash-page.md#ページの時刻は開始の時刻) | 記録を始めた時刻。実機による |
| [Opus の1フレームの長さ](../formats/flash-page.md#opus) | 20ミリ秒。実機による |
| [1.1.20 のリアルタイム送信](../interfaces/bluetooth.md#リアルタイム送信) | 未解決 |
| [Ogg の pre-skip](../formats/flash-page.md#ogg-への変換) | 未解決 |

[^nbramia-protocol]: [nbramia/pendant docs/protocol.md](https://github.com/nbramia/pendant/blob/94633d24df8bd6c74504398392354dac03854a1c/docs/protocol.md)
[^nbramia-drain]: [nbramia/pendant drain.py](https://github.com/nbramia/pendant/blob/94633d24df8bd6c74504398392354dac03854a1c/pendant_direct/usb/drain.py)
[^extractor-ogg]: [limitless-pendant-extractor extractor.py](https://github.com/justintormey/limitless-pendant-extractor/blob/aeb223f92a4a5f3d22aee26a8964abe1d4f05578/tools/extractor.py)
[^limitful-usb]: [limitful usb.py](https://github.com/andreibondarev/limitful/blob/f61fe98e65d4b3b7a393b7abb07ed31378fa018a/src/limitful/usb.py)
[^omi-drain-swift]: [Omi LimitlessFlashDrainEngine.swift](https://github.com/BasedHardware/omi/blob/cf8f14385039b576744ecbe8ece8bf4f68683bb5/app/ios/Runner/Limitless/LimitlessFlashDrainEngine.swift)
[^pendant-cli-session]: [pendant-cli session.py](https://github.com/MAkcanca/pendant-cli/blob/5e0eace94042096a74944861cc4d60060cd3aa8f/src/pendant_client/session.py)
[^pendant-cli-cli]: [pendant-cli cli.py](https://github.com/MAkcanca/pendant-cli/blob/5e0eace94042096a74944861cc4d60060cd3aa8f/src/pendant_client/cli.py)
[^aldrin-readme]: [aldrinjenson/pendant-sync README](https://github.com/aldrinjenson/pendant-sync/blob/2addaba6cf433818760f70d8c31069e258886010/README.md)
[^aldrin-sync]: [aldrinjenson/pendant-sync pendant_sync.py](https://github.com/aldrinjenson/pendant-sync/blob/2addaba6cf433818760f70d8c31069e258886010/pendant_sync.py)
[^limitful-cli]: [limitful cli.py](https://github.com/andreibondarev/limitful/blob/f61fe98e65d4b3b7a393b7abb07ed31378fa018a/src/limitful/cli.py)
[^wordfob-readme]: [wordfob README](https://github.com/upnorthmedia/wordfob/blob/5c05d4a6e0cf965597b9678f7dd887462e045df0/README.md)
[^unwind-protocol]: [unwind PROTOCOL.md](https://github.com/nikivanoff/unwind/blob/e5da39bf1b0cca1a32298e82cd4418f951ec399b/docs/PROTOCOL.md)
[^flash-page-proto]: [pendant-cli flash_page.proto](https://github.com/MAkcanca/pendant-cli/blob/5e0eace94042096a74944861cc4d60060cd3aa8f/proto/flash_page.proto)
