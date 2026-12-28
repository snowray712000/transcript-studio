# 瀏覽器跳轉偏移：送音檔時補一個標頭 frame

2026-10-26 · sermon-proof `internal/audio/mp3.go` · 原編號 `1026c`（原文附於下方）

## User request
逐字稿時間是真實音訊時間（辨識流程用 ffmpeg 解碼），`audio.currentTime` 必須一致，否則每次跳段都跳錯位置。

## 調查
樣本檔：ID3v2 後 39955 個 MPEG1 Layer III frame，44.1 kHz 單聲道，標稱 48 kbps，**每個 frame 156 bytes、無 padding**，無 Xing/Info/VBRI。真實長度 1043.722 秒，瀏覽器回報 1038.85：它用「檔案大小 ÷ 標稱位元率」，實際位元率是 47.77 kbps，短了 0.47%。
量法：Chromium 裡從 T 播放，擷取輸出和整檔解碼的 PCM 做互相關。偏移隨時間線性增加：30 秒 0.03、300 秒 1.3、1030 秒 4.75。

## Decisions & rationale
- 磁碟檔不動；送出時在音訊 frame 前補一個合成標頭 frame（丟掉 ID3v2 與尾端雜訊），依路徑+mtime+大小快取。
- 不是 MP3、ID3 後 4 KB 找不到同步、少於 100 frame、或本來就有標頭 → 原樣送。
- 固定位元率：只放 frames + bytes，**不放 TOC**。否決「Xing + TOC」：第一版這樣做，長度對了但跳轉亂跳（−0.6～−3.8 秒），因為 TOC 刻度是檔案的 1/256（約 4 秒）。
- 變動位元率：`Xing` + 由真實 frame 位移算的 TOC。
- 否決：請維護者重新編碼、或轉成 WAV（要外部工具、檔案大）。

## Results（原版）
修後各點偏移固定在 −0.09～−0.06 秒（輸出延遲），長度 1043.722。

## 改寫到 Rust 之後（`src/audio/`）
- Range 自己實作（原本靠 `http.ServeContent`）。移植當下與 Go 版逐位元組相同（`261228b`）。
- **後來發現原版只量了 Chromium**：WebKit 看到 `Info` 標記仍用標稱位元率（1030 秒偏 4.86 秒）。現在固定位元率也用 `Xing` 標記；另有 4 個檔案只有一個 frame 位元率不同，原本走 TOC 分支偏到 1.8 秒，現在 99% 以上相同就算固定。詳見 `261228g`。
- 「不放 TOC」這個當時的結論不變，重測再次證實 TOC 版很不準。

## Not done / not verified
原版未測桌面 Safari／Chrome。原 log 提醒：若某瀏覽器仍偏，改標頭前先用同一套互相關量（`261228g` 照做了）。

---

## 原始紀錄（全文）

以下是 sermon-proof 當時的紀錄全文（英文），只做了去識別。裡面的路徑、指令、套件是 Go 版的；現在的對應與差異看上面「改寫到 Rust 之後」、`261228i`（現行規格）。`<語料>` = 放 mp3 與逐字稿的資料夾。

### Browser seeking drifted up to ~5 s on the pipeline's mp3 files; fixed by serving a synthesized Info frame

- Date: 2026-10-26
- Project: sermon-proof
- Type: fix
- Related logs: 1026b_initial_implementation.md
- Cross-project: `../語音辨識/` (these mp3 files and their timestamps come from there)
- Commit: uncommitted

#### Goal / why
Transcript timestamps are true audio times (the pipeline decodes with ffmpeg; the header of `N59_1_12_1_13-ver1.md` says 17:23.722). The tool must make `audio.currentTime` equal true time, otherwise every "jump to segment/suspect" lands in the wrong place.

#### Starting state / investigation
`N59_1_12_1_13.mp3`: ID3v2 tag (5888 bytes), then 39955 MPEG1 Layer III frames, 44.1 kHz mono, header bitrate 48 kbps, **every frame 156 bytes with no padding**, no Xing/Info/VBRI tag. True duration = 39955 × 1152 / 44100 = 1043.722 s (matches WebAudio `decodeAudioData`). The browser reported `audio.duration` = 1038.85 s (also what macOS `afinfo` "estimated duration" says): it divides file size by the *nominal* bitrate; real bytes/s is 47.77 kbps, so it is 0.47% short.
Measured in the in-app Chromium: play from `currentTime = T`, capture the output through `MediaElementSource` + `ScriptProcessor`, cross-correlate a block against the fully decoded PCM. Offset (true position − `currentTime`) grew linearly: 0.03 s at T=30, 1.3 at 300, 2.7 at 600, 4.1 at 900, 4.75 at 1030.

#### What changed
`GET /api/audio` no longer serves the file verbatim for such files. `internal/audio` builds a "plan": a synthetic first frame followed by the file's audio frames (ID3v2 and trailing junk dropped). The file on disk is never modified.

#### Design and decisions
- Plan is built once per file (cached by path+mtime+size), scanning all frame headers (~40k, instant). Pass-through (serve file as is) when: not MP3 Layer III, no frame sync within 4 KB after the ID3 tag, fewer than 100 frames, or the first frame already carries `Xing`/`Info`/`VBRI`.
- **CBR stream** (all frames same bitrate index): tag `Info`, flags = frames|bytes (0x03), **no TOC**. FFmpeg-based decoders (Chromium) then seek linearly from frames/bytes, which is exact for constant frame size.
- **Non-CBR stream**: tag `Xing`, flags frames|bytes|TOC (0x07) with a TOC computed from real frame offsets.
- Rejected: Xing + TOC for the CBR case. First attempt did that and fixed the duration but seeking became noisy (−0.6…−3.8 s random offsets) because TOC entries are bytes/256 (≈4 s resolution for this file).
- Rejected: asking the maintainer to re-encode, or transcoding to WAV (needs external tools, large).
- Tag frame: same MPEG header as the first frame (CRC bit set to "no CRC", padding cleared); if the first frame is too small to hold the tag its (irrelevant) bitrate index is raised. Layout: 4-byte header, zero side info (17 bytes MPEG1 mono / 32 stereo / 9 or 17 MPEG2), tag at offset `4+sideinfo`, then flags, frames (audio frames only), bytes (audio bytes + tag frame length), TOC (100 bytes, Xing only).
- `Source` is an `io.ReadSeeker` over `Head ++ file[Off:Off+N]` so `http.ServeContent` Range requests work.

#### Key files
`internal/audio/mp3.go` (`BuildPlan`, `xingFrame`, `Plan`, `Source`, `Cache`), `internal/audio/mp3_test.go`, `internal/server/server.go` (`handleAudio`).

#### Verification
After the fix, same measurement at T = 30, 300, 600, 900, 1030: offset constant at −0.09…−0.06 s (output latency) and `audio.duration` = 1043.722449. Unit tests: synthetic CBR (Info, no TOC, audio bytes identical, seeks/ranges), VBR (Xing + monotonic TOC), pass-through cases; `SERMON_PROOF_MP3=<file> go test ./internal/audio -run RealFile -v` prints frames/duration (39955 / 1043.722 s). **Not verified**: Safari/Chrome desktop behaviour with the synthesized tag (only the in-app Chromium pane was measured).

#### Open issues / next steps
If a user-facing browser still drifts, check the offset with the same cross-correlation method before changing the tag format.
