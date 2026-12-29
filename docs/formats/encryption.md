---
type: Format
title: "録音の暗号化"
description: "暗号化の方式、鍵、録音が暗号化される条件"
tags: [encryption]
x-klevar-synonyms: ["AES-128-GCM"]
generated: { by: claude-code/claude-opus-5-6, at: 2026-12-29T20:13:29Z }
sources:
  - id: device
    resource: "実機の測定（1台、firmware 1.1.20）"
    title: "実機の測定（1台、firmware 1.1.20）"
    x-klevar-accessed: 2026-12-30
  - id: pendant-cli-crypto
    resource: https://github.com/MAkcanca/pendant-cli/blob/5e0eace94042096a74944861cc4d60060cd3aa8f/src/pendant_client/crypto.py
    title: "pendant-cli crypto.py"
    x-klevar-accessed: 2026-12-30
  - id: sdelcore-protocol
    resource: https://github.com/sdelcore/pendant-cli/blob/1c7165976d1113707f5b73550510ee5ddfd6a89b/PROTOCOL.md
    title: "sdelcore/pendant-cli PROTOCOL.md"
    x-klevar-accessed: 2026-12-30
  - id: firmware
    resource: https://github.com/COREkunas/RePendant/releases/tag/factory-app-v1.1.20-research
    title: "純正 firmware 1.1.20 のイメージ（静的解析）"
    x-klevar-accessed: 2026-12-30
  - id: pendant-cli-readme
    resource: https://github.com/MAkcanca/pendant-cli/blob/5e0eace94042096a74944861cc4d60060cd3aa8f/README.md
    title: "pendant-cli README"
    x-klevar-accessed: 2026-12-30
  - id: nbramia-protocol
    resource: https://github.com/nbramia/pendant/blob/94633d24df8bd6c74504398392354dac03854a1c/docs/protocol.md
    title: "nbramia/pendant docs/protocol.md"
    x-klevar-accessed: 2026-12-30
---

# 録音の暗号化

Pendant は、フラッシュに書く音声を暗号化する機能を持つ。実機に残っていた録音は、429ページすべてで平文だった。[^device] 暗号化されたページがあるかどうかは、[FlashPage](flash-page.md#項目) の音声の項目が 4（平文）か 13（暗号文）かで見分ける。

## 方式

firmware 1.1.20 の方式は、P-256 の ECDH、HKDF-SHA256、AES-128-GCM である。資料には2つの説があった。

| 説 | 資料 | 判定 |
| --- | --- | --- |
| P-256、HKDF-SHA256、AES-128-GCM | pendant-cli[^pendant-cli-crypto] | 1.1.20 と合う |
| X25519、ChaCha20-Poly1305「または同様の方式」 | sdelcore/pendant-cli[^sdelcore-protocol] | 1.1.20 と合わない |

1.1.20 の静的解析で、次の2点を確かめた。[^firmware]

- ECDH と HKDF-SHA256、GCM、128ビットの AES を指定する定数が、pendant-cli の示した位置にある。
- サーバーの公開鍵を65バイトの固定長で取り込む。非圧縮の P-256 の公開鍵と同じ長さで、X25519 の公開鍵（32バイト）は入らない。

暗号化されたページを復号して確かめた例は見つかっていない。

## 鍵

本体は自分の鍵の組を作り、サーバーの公開鍵を受け取って、AES の鍵を導く。[^pendant-cli-crypto] 復号には、サーバーの秘密鍵か、本体の秘密鍵が要る。本体の秘密鍵は書き出せない設定になっている。[^firmware]

Limitless の鍵で暗号化されたページは、Limitless の秘密鍵がないと復号できない。[^sdelcore-protocol] サービスが終わった今、読む手段は見つかっていない。

## 暗号化される条件

鍵が保存されていても、録音が暗号化されるとは限らない。実機の起動ログには `Server public key is set` と `Storage AES key is ready` が出たが、録音は平文だった。[^device]

理由は 1.1.20 の静的解析で説明できる。暗号化するかどうかは、RAM 上のフラグで決まる。フラグを立てる処理は、公開鍵を受け取ったときの1か所しか見つからず、起動時に保存済みの鍵を読む処理は立てない。[^firmware] そのため、公開鍵を受け取ってから次に再起動するまでの録音だけが暗号化される、と推定できる。

pendant-cli も、フラグは RAM にだけあり、再起動で消えるとする。[^pendant-cli-readme] nbramia/pendant は「リセットするまで」暗号化されると書いており[^nbramia-protocol]、再起動を指すなら矛盾しない。

アプリとペアリングした本体が平文で録音するかどうかも、資料が分かれる。nbramia/pendant は平文とし[^nbramia-protocol]、sdelcore/pendant-cli は既存の録音が Limitless の鍵で暗号化されている場合を想定する。[^sdelcore-protocol] 上の推定が正しければ、アプリがその起動中に公開鍵を送ったかどうかで両方が起こりうる。個体ごとに決めつけず、ページごとに見分ける。

> [!WARNING]
> `crypto gen_keys` と、Bluetooth の公開鍵を設定するコマンド（28）を送らない。録音が暗号化され、対応する秘密鍵がなければ読めなくなる。

## 未解決

| 問い | 読み取りだけの確かめ方 |
| --- | --- |
| 再起動で本当に平文へ戻るか | 読み取りだけでは確かめられない。項目13のページがある本体で、`0x06` の起動の番号が変わる前後の項目を比べれば、手がかりになる |

[^device]: 実機の測定（1台、firmware 1.1.20）
[^pendant-cli-crypto]: [pendant-cli crypto.py](https://github.com/MAkcanca/pendant-cli/blob/5e0eace94042096a74944861cc4d60060cd3aa8f/src/pendant_client/crypto.py)
[^sdelcore-protocol]: [sdelcore/pendant-cli PROTOCOL.md](https://github.com/sdelcore/pendant-cli/blob/1c7165976d1113707f5b73550510ee5ddfd6a89b/PROTOCOL.md)
[^firmware]: [純正 firmware 1.1.20 のイメージ（静的解析）](https://github.com/COREkunas/RePendant/releases/tag/factory-app-v1.1.20-research)
[^pendant-cli-readme]: [pendant-cli README](https://github.com/MAkcanca/pendant-cli/blob/5e0eace94042096a74944861cc4d60060cd3aa8f/README.md)
[^nbramia-protocol]: [nbramia/pendant docs/protocol.md](https://github.com/nbramia/pendant/blob/94633d24df8bd6c74504398392354dac03854a1c/docs/protocol.md)
