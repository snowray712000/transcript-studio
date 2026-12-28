# 以 WebVTT 作中間格式，並寫 md → vtt 轉換器

2026-11-02 · sermon-proof `internal/transcript/vtt.go`、`internal/audio/duration.go`、`tools/mdtovtt` · 改寫自原 log `1102b`

## User request
要一種像字幕的共同格式：之後的網頁可對著 mp3 顯示、使用者可回報修改、AI 能帶背景讀。

## Decisions & rationale
- 一篇一個 `.vtt`，一段一個 cue（`sNNN`）；結束時間 = 下一段開始，最後一段到音檔長度（不大於開始就 +1000 ms）。
- 開頭 `NOTE` 區塊放 `key: value` 中繼資料（播放器會忽略）：book、passage、speaker（取自檔名與上層資料夾）、audio、duration、version、status、draft、timing、notation。
- `status: proofread` 是因為維護者**明說**全部校完（參數 `-status`）；工具不自己判斷。初稿標 `machine-draft`。
- payload 跳脫 `& < >`，所以不會出現 `-->`。
- 刻意丟掉（原檔仍在）：方法／模型檔頭、過時表格、舊聲明。初稿的行內疑似標記保留。
- 不覆蓋既有檔；寫出前解析回來逐段比對開始時間與文字（語意 round-trip，不是逐位元組）。

## Results
34 篇 → 68 個 `.vtt`、0 失敗，長度與檔頭差 ±1 ms；維護者同意後寫進語料資料夾（原本沒有同名檔）。

## 改寫到 Rust 之後
`src/transcript/vtt.rs`、`src/audio/duration.rs`、子命令 `export-vtt`（`src/vttexport.rs`）。格式不變；190 個檔的副本與 Go 版輸出、訊息完全相同（`261228b`）。`Vtt` 仍是**有損**讀寫器，不可拿來存使用者的檔案。

## Not done / not verified
用 `<audio>` + `TextTrack` 的純網頁前端還沒做。
