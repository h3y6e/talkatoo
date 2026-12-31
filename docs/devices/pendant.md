---
type: Device
title: "Limitless Pendant"
description: "本体の容量、ボタン操作と録音が消える操作、録音モードと待機モード、サービス終了後の状態、ハードウェア"
tags: [hardware]
x-klevar-synonyms: ["Pendant"]
generated: { by: claude-code/claude-opus-5-6, at: 2026-12-31T07:16:27Z }
sources:
  - id: 9to5mac
    resource: https://9to5mac.com/2025/12/05/rewind-limitless-meta-acquisition/
    title: "9to5Mac: Rewind と Limitless の買収"
    x-klevar-accessed: 2026-12-30
  - id: limitful-readme
    resource: https://github.com/andreibondarev/limitful/blob/f61fe98e65d4b3b7a393b7abb07ed31378fa018a/README.md
    title: "limitful README"
    x-klevar-accessed: 2026-12-30
  - id: device
    resource: "実機の測定（1台、firmware 1.1.20）"
    title: "実機の測定（1台、firmware 1.1.20）"
    x-klevar-accessed: 2026-12-30
  - id: rependant-hardware
    resource: https://github.com/COREkunas/RePendant/blob/9a711e8af90ea7853f9b873b203c323262b66a14/docs/HARDWARE.md
    title: "RePendant HARDWARE.md"
    x-klevar-accessed: 2026-12-30
  - id: fcc
    resource: https://fccid.io/2BL99-LSPT01
    title: "FCC ID 2BL99-LSPT01"
    x-klevar-accessed: 2026-12-30
  - id: limitful-pendant
    resource: https://github.com/andreibondarev/limitful/blob/f61fe98e65d4b3b7a393b7abb07ed31378fa018a/docs/pendant.md
    title: "limitful docs/pendant.md"
    x-klevar-accessed: 2026-12-30
  - id: pendant-cli-readme
    resource: https://github.com/MAkcanca/pendant-cli/blob/5e0eace94042096a74944861cc4d60060cd3aa8f/README.md
    title: "pendant-cli README"
    x-klevar-accessed: 2026-12-30
  - id: wordfob-readme
    resource: https://github.com/upnorthmedia/wordfob/blob/5c05d4a6e0cf965597b9678f7dd887462e045df0/README.md
    title: "wordfob README"
    x-klevar-accessed: 2026-12-30
  - id: lesslimitless-hardware
    resource: https://github.com/Shadester/lesslimitless/blob/de981d6a3127b295e52db4deef143c3bc2ec462c/docs/PENDANT_HARDWARE.md
    title: "lesslimitless PENDANT_HARDWARE.md"
    x-klevar-accessed: 2026-12-30
  - id: omi-faq
    resource: https://help.omi.me/en/articles/13068083-faq-using-your-limitless-pendant-with-omi
    title: "Omi FAQ: Using your Limitless Pendant with Omi"
    x-klevar-accessed: 2026-12-30
  - id: nbramia-protocol
    resource: https://github.com/nbramia/pendant/blob/94633d24df8bd6c74504398392354dac03854a1c/docs/protocol.md
    title: "nbramia/pendant docs/protocol.md"
    x-klevar-accessed: 2026-12-30
  - id: firmware
    resource: https://github.com/COREkunas/RePendant/releases/tag/factory-app-v1.1.20-research
    title: "純正 firmware 1.1.20 のイメージ（静的解析）"
    x-klevar-accessed: 2026-12-30
  - id: earshot-protocol
    resource: https://github.com/nickpending/earshot/blob/f0681f33c628406fe114373e291ff3330038c97b/docs/protocol.md
    title: "earshot protocol.md"
    x-klevar-accessed: 2026-12-30
---

# Limitless Pendant

Limitless（旧 Rewind AI）が販売した、身につけて使う録音機である。単体で本体のフラッシュに録音し、Bluetooth か USB で取り出す。

## サービス終了後の状態

Limitless は2025年12月5日に Meta による買収を発表し、同じ日に Pendant の販売を終えた。既存の利用者には「少なくともあと1年」の対応を約束し、ブラジル、中国、EU、イスラエル、韓国、トルコ、英国では発表と同時にサービスを終えた。[^9to5mac]

2026年12月1日にサービスが終わり、保存されていたデータも削除されたと limitful は書いている。[^limitful-readme] ただし、終了日を示す公式の告知は見つかっていない。買収時の約束から分かるのは「少なくとも1年」だけである。

本体の録音と取り出しはクラウドを必要としない。実機では、サービス終了後も録音し、USB で読み取って再生できた。[^device]

## ハードウェア

| 項目 | 内容 |
| --- | --- |
| SoC | nRF5340[^rependant-hardware] |
| フラッシュ | Micron の NAND、4 Gbit（512 MiB）[^rependant-hardware] |
| 無線 | Bluetooth と、2.4 GHz / 5 GHz 帯の Wi-Fi で認証を取得（FCC ID `2BL99-LSPT01`）[^fcc] |
| センサー | モーションセンサー（LSM6DSM）、電池残量計（BQ27427）[^limitful-pendant] |
| ファームウェアの土台 | Zephyr、nRF Connect SDK、MCUboot[^limitful-pendant] |

認証では Wi-Fi が対象になっているが、firmware 1.1.20 の個体の `device list` に Wi-Fi の機器は現れない。[^limitful-pendant] pendant-cli も、1.1.20 に Wi-Fi での同期はないとする。[^pendant-cli-readme] 取り出しの手段は Bluetooth と USB の2つと考えてよい。

起動ログでは、4つあるフラッシュの位置のうち2つが `FAILED` になる。実機でも[^device]、limitful が調べた個体でも[^limitful-pendant]同じだった。これだけでは故障と判断できない。

## 容量

録音に使えるのは95,232ページである。実機でも同じ値だった。[^device] 時間に直した値は、資料によって違う。

| 値 | 根拠 |
| --- | --- |
| 約35時間 | wordfob の README[^wordfob-readme] |
| 約38時間 | 1ページを約1.45秒とした limitful の計算[^limitful-pendant] |
| 約41時間 | 実機の測定からの計算。録音の途中のページは平均で約1.55秒だった[^device] |

差は1ページに入る音声の長さの見積もりから生じる。無音の間は録音が止まり[^limitful-pendant]、状態だけを記録するページも容量を使うので、実際に録音できる時間はこの範囲から動く。

満杯になると録音は止まり、古い録音は上書きされない。詳しくは[ストレージとページ番号](../formats/flash-storage.md#満杯になったとき)に書く。

## ボタン操作

ボタンは側面に1つだけある。公式ヘルプはもう読めないため、内容は第三者が書き写したものによる。

| 操作 | 結果 | 録音 |
| --- | --- | --- |
| 短く1回押す | その時点に印を付ける[^limitful-pendant] | 残る |
| 2秒押し続ける | 電源を切り替えるとされるが[^limitful-pendant]、1.1.20 では[録音モードと待機モード](#録音モードと待機モード)を切り替える[^firmware] | 残る |
| 押して離し、すぐに押し続ける | 工場出荷状態に戻り、ペアリング待ちになる[^limitful-pendant][^lesslimitless-hardware] | **同期していない録音が消える** |
| 赤の点灯中に10秒以上押し続ける | リカバリーモードを抜ける[^lesslimitless-hardware] | 資料に記載なし |

> [!CAUTION]
> 「ペアリングのための操作」は初期化の操作と同じである。録音を残したまま相手を替えるには、[USB シェル](../interfaces/usb-shell.md)の `ble unpair` を使う。

実機では、ボタンを長く押しすぎると本体が再起動した（`Reset cause: PIN`）。録音は残ったが、USB の接続は切れた。[^device] 初期化の2回目の押下が遅れると、赤の点灯になる。[^omi-faq]

### 録音モードと待機モード

録音モードの本体は、話し声を待ち、検出すると録音する。待機モードの本体は、動いていてもマイクを使わず、録音しない。

- 静的解析: ボタンの2秒の長押し、Bluetooth の[録音停止のコマンド](../interfaces/bluetooth.md#コマンド)、シェルの `button push long` は、どれも同じイベントを出す。ログではどれも `BUTTON_LONG_PRESS` になる。ボタンとシェルは今のモードを反対に切り替え、Bluetooth のコマンドは録音モードのときだけ働く。[^firmware]
- 実機のログ: 待機モードからの長押しで `Waking up from idle mode after event BUTTON_LONG_PRESS` が出て、録音が始まった。待機モードへの切り替えは、スマートフォンからの停止の要求によるものを1回見ただけで、ボタンによるものは見ていない。[^device] earshot は、ボタンの長押しで待機モードに入ったログを報告している。[^earshot-protocol]

待機モードに入ったことは、本体のログの `Device mode set to IDLE_MODE` で分かる。

- 静的解析: この行は、音声用のスレッドを止めることに成功した後にだけ出る。止められなければ `Cannot stop audio recording` になる。[^firmware]
- 実機のログ: ログは本体にたまり、後からシリアルポートを開いても届いた。約35分後に開いて受け取ったことがある。一度読むと、次には届かない。[^device] たまる上限は分からない。
- `storage status` には、モードを示す項目がない。無言の録音モードと待機モードは、ページの増え方もほぼ同じである。[^device]

## ランプ

| 色 | 意味 |
| --- | --- |
| 青 | ペアリング待ち[^lesslimitless-hardware] |
| 紫 | 初期化の途中[^lesslimitless-hardware] |
| 赤の点灯 | リカバリーモード[^lesslimitless-hardware] |
| 赤の3回点滅の繰り返し | 時刻合わせが必要[^lesslimitless-hardware] |
| 赤の点滅、ゆっくりした明滅 | エラー[^limitful-pendant] |
| 白、橙、緑 | 録音と充電の状態[^limitful-pendant] |

赤の点滅は、lesslimitless では時刻合わせ、limitful ではエラーと説明されている。どちらも公式ヘルプの要約で、limitful は点滅の回数を区別していない。

lesslimitless は、公式の表からは白、橙、緑の対応を読み取れなかったと書いている。[^lesslimitless-hardware]

## 充電

USB-C で充電する。Power Delivery の充電器は使わない。[^limitful-pendant]

## ファームウェアの版

| 版 | 分かっていること |
| --- | --- |
| 1.1.4 / 1.1.11 | nbramia/pendant が動作を確かめた版。Bluetooth のリアルタイム送信が動く[^nbramia-protocol] |
| 1.1.20 | この wiki の実機[^device]と、多くのツールが対象にする版。リアルタイム送信は[動かないという報告がある](../interfaces/bluetooth.md#リアルタイム送信) |

公式の更新履歴は見つかっていない。

## 未解決

| 問い | 確かめ方 |
| --- | --- |
| サービス終了日の公式な告知はあるか | 公式ヘルプの保存版を Internet Archive で読む。2026年12月30日は応答の制限（HTTP 429）で読めなかった |
| 公式アプリはまだ起動するか | 本体では確かめられない。アプリを入れた端末が要る |
| 容量が空いた後、録音は自動で再開するか | 読み取りだけでは確かめられない。満杯の本体が要る |
| `FAILED` になる2つの位置に、フラッシュは実装されているか | `storage status` と `ftl read_sector` では分からない。基板の写真で確かめる |

[^9to5mac]: [9to5Mac: Rewind と Limitless の買収](https://9to5mac.com/2025/12/05/rewind-limitless-meta-acquisition/)
[^limitful-readme]: [limitful README](https://github.com/andreibondarev/limitful/blob/f61fe98e65d4b3b7a393b7abb07ed31378fa018a/README.md)
[^device]: 実機の測定（1台、firmware 1.1.20）
[^rependant-hardware]: [RePendant HARDWARE.md](https://github.com/COREkunas/RePendant/blob/9a711e8af90ea7853f9b873b203c323262b66a14/docs/HARDWARE.md)
[^fcc]: [FCC ID 2BL99-LSPT01](https://fccid.io/2BL99-LSPT01)
[^limitful-pendant]: [limitful docs/pendant.md](https://github.com/andreibondarev/limitful/blob/f61fe98e65d4b3b7a393b7abb07ed31378fa018a/docs/pendant.md)
[^pendant-cli-readme]: [pendant-cli README](https://github.com/MAkcanca/pendant-cli/blob/5e0eace94042096a74944861cc4d60060cd3aa8f/README.md)
[^wordfob-readme]: [wordfob README](https://github.com/upnorthmedia/wordfob/blob/5c05d4a6e0cf965597b9678f7dd887462e045df0/README.md)
[^lesslimitless-hardware]: [lesslimitless PENDANT_HARDWARE.md](https://github.com/Shadester/lesslimitless/blob/de981d6a3127b295e52db4deef143c3bc2ec462c/docs/PENDANT_HARDWARE.md)
[^omi-faq]: [Omi FAQ: Using your Limitless Pendant with Omi](https://help.omi.me/en/articles/13068083-faq-using-your-limitless-pendant-with-omi)
[^nbramia-protocol]: [nbramia/pendant docs/protocol.md](https://github.com/nbramia/pendant/blob/94633d24df8bd6c74504398392354dac03854a1c/docs/protocol.md)
[^firmware]: [純正 firmware 1.1.20 のイメージ（静的解析）](https://github.com/COREkunas/RePendant/releases/tag/factory-app-v1.1.20-research)
[^earshot-protocol]: [earshot protocol.md](https://github.com/nickpending/earshot/blob/f0681f33c628406fe114373e291ff3330038c97b/docs/protocol.md)
