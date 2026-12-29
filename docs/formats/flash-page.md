---
type: Format
title: "FlashPage"
description: "1ページ分の音声と状態を入れた Protocol Buffers の形式、時刻の求め方、Ogg への変換"
tags: [audio]
x-klevar-synonyms: ["flash_page"]
generated: { by: claude-code/claude-opus-5-6, at: 2026-12-29T20:58:40Z }
sources:
  - id: flash-page-proto
    resource: https://github.com/MAkcanca/pendant-cli/blob/5e0eace94042096a74944861cc4d60060cd3aa8f/proto/flash_page.proto
    title: "pendant-cli flash_page.proto"
    x-klevar-accessed: 2026-12-30
  - id: device
    resource: "実機の測定（1台、firmware 1.1.20）"
    title: "実機の測定（1台、firmware 1.1.20）"
    x-klevar-accessed: 2026-12-30
  - id: nbramia-protocol
    resource: https://github.com/nbramia/pendant/blob/94633d24df8bd6c74504398392354dac03854a1c/docs/protocol.md
    title: "nbramia/pendant docs/protocol.md"
    x-klevar-accessed: 2026-12-30
  - id: protobuf-encoding
    resource: https://protobuf.dev/programming-guides/encoding/
    title: "Protocol Buffers: Encoding"
    x-klevar-accessed: 2026-12-30
  - id: server-proto
    resource: https://github.com/MAkcanca/pendant-cli/blob/5e0eace94042096a74944861cc4d60060cd3aa8f/proto/server.proto
    title: "pendant-cli server.proto"
    x-klevar-accessed: 2026-12-30
  - id: rfc6716
    resource: https://www.rfc-editor.org/rfc/rfc6716
    title: "RFC 6716: Definition of the Opus Audio Codec"
    x-klevar-accessed: 2026-12-30
  - id: sdelcore-protocol
    resource: https://github.com/sdelcore/pendant-cli/blob/1c7165976d1113707f5b73550510ee5ddfd6a89b/PROTOCOL.md
    title: "sdelcore/pendant-cli PROTOCOL.md"
    x-klevar-accessed: 2026-12-30
  - id: limitful-protocol
    resource: https://github.com/andreibondarev/limitful/blob/f61fe98e65d4b3b7a393b7abb07ed31378fa018a/src/limitful/protocol.py
    title: "limitful protocol.py"
    x-klevar-accessed: 2026-12-30
  - id: omi-protocol
    resource: https://github.com/BasedHardware/omi/blob/cf8f14385039b576744ecbe8ece8bf4f68683bb5/app/ios/Runner/Limitless/LimitlessProtocol.swift
    title: "Omi LimitlessProtocol.swift"
    x-klevar-accessed: 2026-12-30
  - id: rfc7845
    resource: https://www.rfc-editor.org/rfc/rfc7845
    title: "RFC 7845: Ogg Encapsulation for the Opus Audio Codec"
    x-klevar-accessed: 2026-12-30
  - id: nbramia-ogg
    resource: https://github.com/nbramia/pendant/blob/94633d24df8bd6c74504398392354dac03854a1c/pendant_direct/oggopus.py
    title: "nbramia/pendant oggopus.py"
    x-klevar-accessed: 2026-12-30
  - id: extractor-ogg
    resource: https://github.com/justintormey/limitless-pendant-extractor/blob/aeb223f92a4a5f3d22aee26a8964abe1d4f05578/tools/extractor.py
    title: "limitless-pendant-extractor extractor.py"
    x-klevar-accessed: 2026-12-30
---

# FlashPage

FlashPage は、1ページ分の音声と状態を入れた Protocol Buffers のメッセージである。USB で読んだ[セクタ](flash-storage.md#セクタの構造)と、[Bluetooth](../interfaces/bluetooth.md) の転送で、同じ形式を使う。

## 項目

項目の名前は、公式 Android アプリから復元された定義による。[^flash-page-proto]

| 階層 | 番号 | 内容 |
| --- | ---: | --- |
| ページ | 1 | 時刻（ミリ秒） |
| ページ | 2 | 起動してからの時間（ミリ秒） |
| ページ | 3 | chunk の繰り返し |
| chunk | 1 | ページの時刻からの差（ミリ秒、**符号付き**） |
| chunk | 2 | 音声 |
| chunk | 3〜11、13 | ボタン、電池、USB、モーションセンサー、録音状態、ログなど |
| chunk | 12 | 保存セッションの開始（1）と終了（2） |
| 音声 | 4 | 平文の Opus。定義の注釈は、複数のパケットが入りうるとする |
| 音声 | 8、9 | 録音の開始と停止 |
| 音声 | 13 | [暗号化](encryption.md)された Opus。複数のパケットの境目を `packet_offsets` で示す |

実機の429ページ（22,443パケット）では、音声はすべて項目4に平文で入り、1つの chunk に1パケットだった。[^device] 429ページのうち30ページに音声はなかった。[^device]

## 時刻

### ページの時刻は開始の時刻

ページの時刻は、そのページの記録が始まった時刻である。復元された定義の注釈[^flash-page-proto]と nbramia/pendant の資料[^nbramia-protocol]は「ページを閉じた時刻」とするが、実機の結果と合わない。連続する録音では、ページの時刻と最後のパケットの差を足した値の約20ミリ秒後が、次のページの時刻だった。[^device]

パケットの時刻は、ページの時刻に chunk の差を足して求める。

### 負の差

chunk の差は、ページの先頭で `-1` や `-2` になることがあった。[^device] 負の `int32` は10バイトの varint で書かれるので[^protobuf-encoding]、符号なしで読むと巨大な値になる。

### 再起動の直後

再起動の直後は、時計が戻る前に始まったページがあり、ページの時刻が起動後の時間と同じ小さな値になる。実機では該当するページが1つあり、次の2つの方法で時刻を求められた。[^device]

- 同じ起動の番号（セクタの `0x06`）を持つ別のページで、`ページの時刻 - 起動後の時間` を求め、起動後の時間に足す。この差は、同じ起動のページでは1ミリ秒も違わなかった。
- セクタの `0x16` を使う。時計が戻る前に始まったページでも、正しい Unix 時刻が入っていた。ただし、これは秒単位で、**ページを書き込む頃**の時刻である。ページの時刻として使うには、最後の chunk の差を引く。該当するページでは、引いた値と1つ目の方法の結果との差は1秒未満だった。

どちらの方法も、本体の時計が正しいことが前提になる。[録音中の読み取り](../interfaces/usb-shell.md#録音中は読まない)で異常終了したときは、再起動のたびに時計が前の時刻へ戻り、後に書かれたページの `0x16` が、前に書かれたページより小さくなった。[^device] 並べる順は時刻ではなくページ番号で決める。ずれの大きさは、`storage status` の `@TIME` を読み取る側の時計と比べれば分かる。

`0x16` は USB で読んだときだけ使える。Bluetooth のメッセージに、この時刻の項目はない。[^server-proto]

## 録音の区切り

保存セッションの印と録音の印は、別のものである。実機の32ページには、保存セッションの開始が6個、録音の開始が4個あった。[^device] pendant-cli は、音声の検出で始まった録音には録音の印が付かないと説明する。[^flash-page-proto]

実機では、録音していない間も1つの保存セッションになる。話し声を検出すると、そのセッションが終わり、録音のセッションが始まる。録音が終わると、また待機のセッションが始まる。[^device]

どちらの印も、そのままでは音声の切れ目にならない。実機では、録音の開始の直前にあたる1パケットだけが、前の保存セッションに入ることが2回あった。その1パケットと次のページの音声は、時刻では20ミリ秒間隔でつながっていた。[^device] 音声が続いているかどうかは、パケットの時刻の間隔で判断する。

## Opus

実機のパケットは、すべて先頭のバイトが `b8` で、長さは35〜56バイトだった。[^device] [RFC 6716](https://www.rfc-editor.org/rfc/rfc6716) の定義では、CELT、広帯域、20ミリ秒、モノラル、1フレームを表す。[^rfc6716]

sdelcore/pendant-cli の資料は、1フレームを60ミリ秒とし、フレームの長さは記録されないとする。[^sdelcore-protocol] 実機の `b8` は20ミリ秒を表し、長さは Protocol Buffers の項目の長さから分かるので、この説明は合わない。

limitful[^limitful-protocol] と Omi[^omi-protocol] は、先頭のバイトが6種類（`b8`、`78`、`f8`、`b0`、`70`、`f0`）のどれかで、長さが10〜200バイトのものだけを音声とみなす。 この方法は、一覧にない正しいパケットを捨てる。音声は値で探さず、項目の番号で取り出す。

## Ogg への変換

パケットを順に Ogg のページへ入れれば、再圧縮せずに再生できる。実機の録音から作った3つのファイルは、ffmpeg が警告なしで復号した。[^device]

[RFC 7845](https://www.rfc-editor.org/rfc/rfc7845) に従うと、次のようになる。[^rfc7845]

- 位置（granule position）は、入力が 16 kHz でも 48 kHz のサンプル数で数える。20ミリ秒のパケットなら960ずつ増やす。
- パケットの長さは先頭のバイトから求める。固定値にすると、別の長さのパケットが来たときに時間がずれる。
- 終わりの印は、最後の音声を入れたページに付ける。pendant-cli と、そのコードを使う nbramia/pendant は、長さ0のパケットを足して印を付ける。[^nbramia-ogg]
- 位置には隙間を作れない。録音の間に空白があるなら、ファイルを分けるか、無音のパケットで埋める。詰めて並べると、その後の時刻が空白の分だけ早くなる。

先頭の読み飛ばし（pre-skip）は、ツールによって0と312に分かれる。[^nbramia-ogg][^extractor-ogg] 312は 48 kHz で6.5ミリ秒にあたる。どちらも、Pendant のエンコーダーの遅延を測った値だとは書いていない。文字起こしには影響しない差と考えてよい。

## 未解決

| 問い | 読み取りだけの確かめ方 |
| --- | --- |
| pre-skip の正しい値はいくつか | 読み取りでは決まらない。エンコーダーの設定をファームウェアから探す |

[^flash-page-proto]: [pendant-cli flash_page.proto](https://github.com/MAkcanca/pendant-cli/blob/5e0eace94042096a74944861cc4d60060cd3aa8f/proto/flash_page.proto)
[^device]: 実機の測定（1台、firmware 1.1.20）
[^nbramia-protocol]: [nbramia/pendant docs/protocol.md](https://github.com/nbramia/pendant/blob/94633d24df8bd6c74504398392354dac03854a1c/docs/protocol.md)
[^protobuf-encoding]: [Protocol Buffers: Encoding](https://protobuf.dev/programming-guides/encoding/)
[^server-proto]: [pendant-cli server.proto](https://github.com/MAkcanca/pendant-cli/blob/5e0eace94042096a74944861cc4d60060cd3aa8f/proto/server.proto)
[^rfc6716]: [RFC 6716: Definition of the Opus Audio Codec](https://www.rfc-editor.org/rfc/rfc6716)
[^sdelcore-protocol]: [sdelcore/pendant-cli PROTOCOL.md](https://github.com/sdelcore/pendant-cli/blob/1c7165976d1113707f5b73550510ee5ddfd6a89b/PROTOCOL.md)
[^limitful-protocol]: [limitful protocol.py](https://github.com/andreibondarev/limitful/blob/f61fe98e65d4b3b7a393b7abb07ed31378fa018a/src/limitful/protocol.py)
[^omi-protocol]: [Omi LimitlessProtocol.swift](https://github.com/BasedHardware/omi/blob/cf8f14385039b576744ecbe8ece8bf4f68683bb5/app/ios/Runner/Limitless/LimitlessProtocol.swift)
[^rfc7845]: [RFC 7845: Ogg Encapsulation for the Opus Audio Codec](https://www.rfc-editor.org/rfc/rfc7845)
[^nbramia-ogg]: [nbramia/pendant oggopus.py](https://github.com/nbramia/pendant/blob/94633d24df8bd6c74504398392354dac03854a1c/pendant_direct/oggopus.py)
[^extractor-ogg]: [limitless-pendant-extractor extractor.py](https://github.com/justintormey/limitless-pendant-extractor/blob/aeb223f92a4a5f3d22aee26a8964abe1d4f05578/tools/extractor.py)
