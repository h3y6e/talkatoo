---
type: Interface
title: "USB シェル"
description: "USB での接続方法、読み取りに使うコマンド、読み取りでマイクが止まる問題、録音中かどうかの見分け方、読み取りの検査、録音を消すコマンド"
tags: [usb]
x-klevar-synonyms: ["Zephyr シェル", "storage status", "ftl read_sector"]
generated: { by: claude-code/claude-opus-5-6, at: 2026-12-31T07:47:17Z }
sources:
  - id: device
    resource: "実機の測定（1台、firmware 1.1.20）"
    title: "実機の測定（1台、firmware 1.1.20）"
    x-klevar-accessed: 2026-12-30
  - id: nbramia-protocol
    resource: https://github.com/nbramia/pendant/blob/94633d24df8bd6c74504398392354dac03854a1c/docs/protocol.md
    title: "nbramia/pendant docs/protocol.md"
    x-klevar-accessed: 2026-12-30
  - id: limitful-usb
    resource: https://github.com/andreibondarev/limitful/blob/f61fe98e65d4b3b7a393b7abb07ed31378fa018a/src/limitful/usb.py
    title: "limitful usb.py"
    x-klevar-accessed: 2026-12-30
  - id: nbramia-shell
    resource: https://github.com/nbramia/pendant/blob/94633d24df8bd6c74504398392354dac03854a1c/pendant_direct/usb/shell.py
    title: "nbramia/pendant shell.py"
    x-klevar-accessed: 2026-12-30
  - id: firmware
    resource: https://github.com/COREkunas/RePendant/releases/tag/factory-app-v1.1.20-research
    title: "純正 firmware 1.1.20 のイメージ（静的解析）"
    x-klevar-accessed: 2026-12-30
  - id: limitful-pendant
    resource: https://github.com/andreibondarev/limitful/blob/f61fe98e65d4b3b7a393b7abb07ed31378fa018a/docs/pendant.md
    title: "limitful docs/pendant.md"
    x-klevar-accessed: 2026-12-30
---

# USB シェル

USB でつなぐと、Pendant はシリアルポートとして現れ、Zephyr のシェルを開く。ペアリングなしで録音を読める。

## 接続

| 項目 | 値 |
| --- | --- |
| 識別番号 | VID `2fe3`、PID `0110`[^device][^nbramia-protocol] |
| macOS でのポート | `/dev/cu.usbmodem…`。挿し直すと名前が変わることがある[^device] |
| 速度 | 115200 bps[^device]。設定しても実際の速さは変わらない[^nbramia-protocol] |
| プロンプト | `uart:~$`[^device] |

ポートを開くと、ためられていた起動ログが流れる。limitful は出力が静まるのを待ってから、最初のコマンドを送る。[^limitful-usb] 出力には ANSI エスケープが混ざる。[^device]

接続は途中で切れることがある。nbramia/pendant は、本体がときどきリセットされるとして、ポートを開き直す。[^nbramia-shell] 実機でも、ボタンの長押しで再起動したときと、[録音中に読み続けたとき](#録音中の再起動)に切れた。[^device]

## 読み取りに使うコマンド

録音の読み取りに要るのは、次の2つだけである。どちらも保存済みの録音を消さず、ページ番号も進めない。ただし `ftl read_sector` は、[マイクを止めたり、本体を再起動させたりする](#録音モードのまま読まない)。1.1.20 の静的解析では、2つの処理に保存領域への書き込みは見つからなかった。[^firmware]

### `storage status`

`@START` から `@END` までの間に、`@名前 値` の行を返す。[^firmware]

| 項目 | 意味 |
| --- | --- |
| `@DEVICE_ID`、`@DEVICE_HEX_ID` | 個体の識別子。ログや公開資料に残さない |
| `@TIME` | 本体の時計（Unix 時刻の秒） |
| `@STORAGE_VERSION` | 保存形式の版 |
| `@STORAGE_INSTANCE` | 保存領域を初期化するたびに作り直す64ビットの乱数 |
| `@STORAGE_RUN` | 保存状態を読み込むたび、つまり起動のたびに増える番号 |
| `@STORAGE_SESSION` | 保存セッションが始まるたびに増える番号。録音の開始と終了のどちらでも増える |
| `@OLDEST` | 残っている最も古いページの番号 |
| `@NEWEST` | 書き終えた最も新しいページの番号。このページも読む範囲に含む |
| `@FREE_PAGES` | 空きページ数 |
| `@TOTAL_PAGES` | 総ページ数（95,232） |

表の意味は 1.1.20 の静的解析で読んだもので[^firmware]、実機の出力はページ数の関係 `@TOTAL_PAGES - @FREE_PAGES = @NEWEST - @OLDEST + 1` を満たした。[^device]

空のときは `@OLDEST` が0、`@NEWEST` が `4294967295` になる。後者は「次の番号 − 1」を符号なしで表示した値である。[^firmware] すべてのページを削除した後は、`@NEWEST` が `@OLDEST` より1小さくなる。

`@NEWEST` のページが完成しているかどうかは、資料が分かれる。nbramia/pendant は、Bluetooth の転送について「最新のページはまだ書きかけ」とする。[^nbramia-protocol] 1.1.20 の静的解析では、番号はフラッシュに書き込むときに付き、書きかけのページは番号のないまま RAM にある。[^firmware] 実機でも、`@NEWEST` のページを読み、番号が2つ進んだ後に読み直すと、内容は同じだった。[^device] USB では `@NEWEST` まで読んでよい。

### `ftl read_sector`

`ftl read_sector <768 + i % 95232>` が、ページ `i` の4096バイトを256行の16進数で返す。[^device] 番号の付き方と中身は[ストレージとページ番号](../formats/flash-storage.md)に書く。

- 1ページに約1.6秒かかる。430回の中央値は1.64秒で、1.60〜1.70秒に収まった。[^device] nbramia/pendant の値は約1.8秒である。[^nbramia-protocol]
- 録音の途中のページは音声を平均約1.55秒含むので、録音1時間の読み取りに約65分かかる。短い録音や状態だけのページが多いと延び、実機の429ページでは1時間あたり約95分の割合になった。[^device]
- 満杯の95,232ページを読むには、約1.8日かかる計算になる。

続けて430回読んだ約12分間に、切断、読み直し、CRC の不一致は一度もなく（録音への影響は別で、[下](#録音モードのまま読まない)に書く）、16進数の行の間に割り込んだログもなかった。[^device] ページには本体のログも保存されるので、行の右端の文字の欄に `<inf>` などが現れることがある。これは割り込みではない。

連続する32ページを8回ずつ読んだ別の測定（計256回）でも、割り込みも CRC の不一致もなかった。本体のログは31回、16進数の出力が終わった直後に現れた。再起動はなく、届いたページもすべて正しかったが、[この測定の間にマイクが止まっていた](#マイクの停止)。[^device]

## 録音モードのまま読まない

> [!CAUTION]
> `ftl read_sector` は、録音していないときに始めても安全ではない。読んでいる間に録音が始まると、マイクが止まり、再起動するまで何も録音されないことがある。録音中に続けると、本体が再起動を繰り返す。

USB につないだままでも、[録音モード](../devices/pendant.md#録音モードと待機モード)の本体は話し声を検出して録音する。起動ログには `allow_recording_on_usb: 0` と出るが、録音は止まらなかった。[^device] 1.1.20 の静的解析でも、この値で録音を止める処理は見つからない。[^firmware]

| 条件 | 時間 | 再起動 | マイク |
| --- | --- | ---: | --- |
| 録音中に読み続けた（127回） | 約5分 | 7回 | エラーのログなし |
| 録音中、ページを読まずに `storage status` だけを十数回送った | 約10分 | 0回 | エラーのログなし |
| 録音していないときに読み始めた（430回） | 約12分 | 0回 | エラーのログなし |
| 録音中かどうかを見ずに読んだ（256回） | 約7分 | 0回 | **止まった** |
| 録音していないときに読み始めた（12回） | 約20秒 | 0回 | **止まった** |
| マイクが止まった後に読み続けた（1,440回） | 約48分 | 0回 | 始める前から停止 |

どれも実機の結果である。[^device] 最後の行は、録音が始まりえない状態で測ったので、読み取りが安全だという根拠にはならない。

### マイクの停止

実機のログに2回残っていた。どちらも、ページを読んでいる間に録音が始まったときである。[^device]

- 録音の開始と同時に、`omni_mic` と `pdm_mic` がバッファを確保できず（`-12`）、`audio` がマイクの読み取りに失敗した（`-61`）。音声は約0.1秒分だけ入り、その後は入らなかった。
- 自動では戻らなかった。1回目は約12分後、2回目は数時間後の再起動まで、録音がない。
- ランプは録音中の点滅のままだった。`@STORAGE_RUN` は変わらず、`storage status` のほかの項目にも異常は出ない。ページは約1分おきに増え続けた。
- 保存済みのログには録音の開始が184回あり、マイクのエラーはこの2回だけだった。ほかの開始のうち、読み取りと重なったものが何回あるかは分からない。

理由は、排他ロックの待ちが連なることだと推定できる。

- 静的解析: `-12` を返すのはマイク専用のメモリで、20ミリ秒のフレームが6個、約120ミリ秒分しかない。`ftl read_sector` は、このメモリを使わない。[^firmware]
- 静的解析: `ftl read_sector` は、16進数を出力し終えるまでフラッシュ用のロックを離さない。[^firmware] 1ページの約1.6秒[^device]の大部分にあたる。
- 静的解析: 録音の開始は、別のロックを持ったまま、保存用のスレッドの完了を待つ。音声用のスレッドも、ページを保存するときに同じロックを取る。[^firmware]
- 推定: 16進数の出力、保存用のスレッド、録音の開始、音声用のスレッドの順に待ちが連なり、マイクのフレームが返らずに尽きる。実機のログで、音声用のスレッドの再開と録音セッションの開始が約1ミリ秒しか離れていないこと[^device]と合う。

再起動がなく、ページがすべて正しく届いても、録音が続いているとは言えない。シリアルに `omni_mic`、`pdm_mic`、`audio` の `<err>` が出たら、読むのをやめて本体を再起動する。

[待機モード](../devices/pendant.md#録音モードと待機モード)ではマイクを使わないので、読み取りと重ならないと推定できる。実機では、待機モードで8回以上読んだ後に録音へ戻すと、音声が入り、マイクのエラーはなかった。[^device] 1回だけの結果で、読んでいる間に録音モードへ戻った場合は確かめていない。

### 録音中の再起動

録音中の読み取りでは、次のことが起きた。[^device]

- 平均で約18回の読み取りに1回、再起動して USB が切れた。最初の再起動は、読み始めてから約50秒後だった。
- 再起動していない間にも、続いている録音の途中で4.0秒の音声が抜けた。読まずに録音した118ページでは、録音の途中の間隔はどれも約20ミリ秒で、抜けはなかった。
- 書き込む前のページが失われた。`0x0A` の通し番号は、この間に5つ余分に進んだ。
- 再起動のたびに時計が前の時刻へ戻り、終了後は約3分20秒遅れていた（試験前のずれは測っていない）。[以後のページの時刻もずれる](../formats/flash-page.md#再起動の直後)。
- 受け取れたページはすべて CRC と番号が合っていた。ページの検査では、録音への影響に気付けない。

再起動の理由は、1回だけページのログに `CPU_LOCKUP` と残っていた。[^device] 録音の書き込みも、`ftl read_sector` と同じフラッシュ用のロックを使う。[^firmware] 書き込みが待たされて異常に至ったと推定できるが、途中の処理は特定していない。

## 録音中かどうかの見分け方

`storage status` に「録音中」を示す項目はない。番号の変化で見分ける。見分けられるのは今の状態だけで、[読んでいる間に始まる録音は防げない](#マイクの停止)。録音モードと待機モードの区別も、マイクの停止も分からない。

| 項目 | 録音中 | 録音の開始と終了 | 録音していないとき |
| --- | --- | --- | --- |
| `@NEWEST` | 1〜2秒ごとに1増える[^device] | それぞれ1増える[^device] | 5〜6分ごとに1増える。マイクが止まった後は約1分おき[^device] |
| `@STORAGE_SESSION` | 変わらない[^device] | それぞれ1増える[^device] | 変わらない[^device] |
| `@STORAGE_RUN` | 変わらない | 変わらない | 変わらない。再起動すると1増える[^device] |

`@STORAGE_SESSION` は、セッションを始める関数が RAM 上の値をその場で増やし、`storage status` は同じ値を読む。[^firmware] ページの書き込みを待たずに変わるが、録音の開始がいつも最初に現れるわけではない。`storage status` を送り続けて開始を3回見たところ、1回は `@NEWEST` と同じ応答で変わり、2回は `@NEWEST` より後の応答で変わった。遅れは、約0.07秒おきに送ったときが約0.08秒、1秒おきに送ったときが約1秒だった。[^device] 値は録音の終了でも増えるので、1回の値だけでは録音中かどうか分からない。

### 録音の兆候

`storage status` を1秒ごとに送り、次のどれかがあれば録音の兆候とみなす。

- `@STORAGE_SESSION` か `@STORAGE_RUN` が変わった。録音が始まったか終わった、または本体が再起動した。
- `@NEWEST` が一度に2以上増えた。
- `@NEWEST` が1増えた後、10秒以内にまた増えた。

`@NEWEST` が1増えただけなら、録音の始まりか、[待機中のページ](../formats/flash-storage.md#待機中のページ)かはまだ分からない。ページを読まずに10秒見て、ほかの変化がなければ待機中のページと判断する。10秒は、次の実測に余裕を持たせた値である。

- 録音中のページの間隔は、読んでいないときの実測で最長2秒だった（時刻は秒単位）。1ページに入った音声は最長1.64秒である。[^device]
- 録音の開始では、3回とも、遅くとも約1秒後の応答で `@STORAGE_SESSION` が変わった。[^device]
- 待機中のページの間隔は、最短でも約60秒だった。[^device]

保存済みの1,473ページの書き込み時刻（秒単位）にこの条件を当てはめると、兆候が60秒以上ない状態から始まった録音は39件あり、すべて兆候として見つかった。29件は最初のページでセッションか起動の番号が変わり、10件は10秒以内に次のページが続いた。待機中のページと判断したもののうち、音声が入っていたのは2件だけだった。どちらも録音の最後に残った約0.1秒の音声で、直前の兆候から36〜39秒後なので、60秒の確認の間に収まる。[^device]

### 読み始める前と、読んでいる間

次の手順は、録音と重なる読み取りを減らすだけで、マイクの停止を防げない。

- 読み始める前に、録音の兆候が60秒ないことを確かめる。60秒は話の切れ目を避けるための長さで、待機中のページ1つで数え直す必要はない。
- ページを1つ読む前に、毎回 `storage status` を送る。1回は約15ミリ秒で、1ページの約1.6秒に比べて短い。[^device]
- 兆候があったら、すぐに読むのをやめ、60秒の確認からやり直す。

`@NEWEST` の増加をすべて録音とみなすと、待機中のページが約1分おきに増える間は、1回の確認ごとに4〜5ページしか読めない。[^device] 1ページだけの増加を10秒見て続ける方法では、1,440ページを、60秒の確認に戻ることなく約48分で読めた。この間に `@NEWEST` は43回増え、どれも1ずつで、`@STORAGE_SESSION` と `@STORAGE_RUN` は変わらなかった。[^device] ただし、このときはマイクが止まっていた。

### 確かさと限界

- 録音がすでに続いていれば、10秒以内に兆候として見つかる。例外は、満杯で書き込みを捨てているときで、`@NEWEST` は増えない。
- 確認の直後や、1ページを読んでいる約1.6秒の間に始まった録音は防げない。気付くのは次の `storage status` で、読み取りが少なくとも1回は録音の開始と重なり、マイクが止まるおそれがある。
- 話の切れ目では録音が止まる。約4分半の話し声では、切れ目は17回、長さは0.6〜38秒で、4回は10秒を超えた。[^device] 60秒の確認なら、この試験の切れ目はすべて避けられるが、もっと長い切れ目は避けられない。
- 録音モードのままでは、どの方法でも録音の開始と読み取りが重なりうる。静かな場所で読んでも、物音などで録音が始まる可能性は残る。
- `storage status` は RAM の値を表示するだけで、フラッシュのロックを取らない。[^firmware] 録音中に送っても再起動しなかったが、試したのは約40秒おきに送った場合と、約20秒の間に続いた2回の録音の間に約0.07秒おきに送った場合だけである。[^device]
- 録音の開始で読むのをやめる動作は、1回だけ試した。60秒の確認の後に読み始め、12ページを読んだところで話し声による録音が始まった。最後のページの約0.03秒後の応答で `@NEWEST` だけが変わっており、読むのを止めて確認に戻った。その約1秒後に `@STORAGE_SESSION` も変わったので終えた。最初の変化の後に `ftl read_sector` は送っていない。[^device]
- それでも、このとき[マイクが止まった](#マイクの停止)。その後の3分間、`@STORAGE_RUN` は変わらず、試験中は故障に気付かなかった。後から保存済みのログで分かった。[^device]
- 話し声が始まってから番号が変わるまでの秒数は測っていない。

## 読み取った内容の検査

読み取りの失敗を見逃すと、欠けたページに気付けない。既存の USB ツールは2つとも、途中で切れた出力を成功として扱う（[既存のツール](../tools/existing-tools.md#usb-で読むツール)）。次の条件をすべて満たしたときだけ、ページを読めたと見なす。

1. プロンプトが戻った。
2. `00000000` から `00000FF0` までの行が1つずつある。
3. 末尾の CRC-32 が一致する。
4. セクタの `0x12` にある番号が、要求したページ番号と一致する。

この4つでも見つからない[古い内容](../formats/flash-storage.md#古い内容を読む場合)があるので、前後のページとも比べる。

3 と 4 が使えることは、実機の429ページで確かめた。[^device]

## 危険なコマンド

`help` で一覧が出る。[^limitful-pendant] 次のものは録音か設定を変える。表にないコマンドも、安全とは限らない。

| コマンド | 結果 |
| --- | --- |
| `storage clear` | ページ番号を0に戻し、録音を管理の対象から外す。[内容は上書きまで残る](../formats/flash-storage.md#古い内容を読む場合)ので、譲渡前の消去には使えない[^firmware] |
| `storage erase` | 指定した番号まで古いページを捨てる[^firmware] |
| `storage full-wipe` | フラッシュの管理情報ごと初期化する[^firmware] |
| `ftl clear`、`ftl write_sector`、`ftl erase_sector`、`flash erase` | フラッシュを直接書き換える、または消す[^firmware] |
| `crypto gen_keys` | 録音の[暗号化](../formats/encryption.md)を有効にする[^firmware] |
| `date set` | 本体の時計を変える。以後のページの時刻に影響する[^limitful-pendant] |
| `config set`、`config reset`、`settings write`、`settings delete`、`ble set_name`、`imu enable`、`imu disable` | 設定やペアリングを変える[^limitful-pendant][^nbramia-protocol] |
| `button push`、`dev shipping_mode`、`dev reset`、`kernel reboot cold` | ボタン操作や電源の状態を変える[^limitful-pendant][^nbramia-protocol] |
| `mcuboot erase`、`mcuboot request_upgrade` | ファームウェアの領域を変える[^limitful-pendant] |

`crypto get_keys`、`settings list`、`config list` は読み取りだが、鍵、Bluetooth アドレス、トークンを表示しうる。出力を公開しない。

### `ble unpair`

ペアリングの記録をすべて消す。firmware 1.1.20 の個体で、保存済みの約1,400ページを残したまま相手を替えられたと limitful が報告している。[^limitful-pendant] この wiki の実機では試していない。

## 未解決

| 問い | 読み取りだけの確かめ方 |
| --- | --- |
| 待機モードなら、ページを続けて読んでもマイクは止まらないか | 読み取りだけでは確かめられない。ボタンで待機モードにし、読んだ後に録音へ戻して、マイクのエラーのログと音声を調べる |
| 数時間続けて読んでも接続が切れないか。約48分では切れなかった | 数千セクタを続けて読み、切断の回数と経過時間を記録する |
| 録音が始まってから、何秒で `@STORAGE_SESSION` が変わるか | 静かな状態で `storage status` を短い間隔で送り続け、話し声を流し始めた時刻と比べる |
| 録音中の読み取りで、なぜ再起動するか | 読み取りだけでは決まらない。ファームウェアで、書き込みが待たされたときの処理をたどる |

[^device]: 実機の測定（1台、firmware 1.1.20）
[^nbramia-protocol]: [nbramia/pendant docs/protocol.md](https://github.com/nbramia/pendant/blob/94633d24df8bd6c74504398392354dac03854a1c/docs/protocol.md)
[^limitful-usb]: [limitful usb.py](https://github.com/andreibondarev/limitful/blob/f61fe98e65d4b3b7a393b7abb07ed31378fa018a/src/limitful/usb.py)
[^nbramia-shell]: [nbramia/pendant shell.py](https://github.com/nbramia/pendant/blob/94633d24df8bd6c74504398392354dac03854a1c/pendant_direct/usb/shell.py)
[^firmware]: [純正 firmware 1.1.20 のイメージ（静的解析）](https://github.com/COREkunas/RePendant/releases/tag/factory-app-v1.1.20-research)
[^limitful-pendant]: [limitful docs/pendant.md](https://github.com/andreibondarev/limitful/blob/f61fe98e65d4b3b7a393b7abb07ed31378fa018a/docs/pendant.md)
