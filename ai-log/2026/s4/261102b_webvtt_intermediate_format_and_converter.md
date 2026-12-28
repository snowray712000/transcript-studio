# 以 WebVTT 作中間格式，並寫 md → vtt 轉換器

2026-11-02 · sermon-proof `internal/transcript/vtt.go`、`internal/audio/duration.go`、`tools/mdtovtt` · 原編號 `1102b`（原文附於下方）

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

---

## 原始紀錄（全文）

以下是 sermon-proof 當時的紀錄全文（英文），只做了去識別。裡面的路徑、指令、套件是 Go 版的；現在的對應與差異看上面「改寫到 Rust 之後」、`261228i`（現行規格）。`<語料>` = 放 mp3 與逐字稿的資料夾。

### WebVTT as the canonical sermon transcript format + md->vtt converter

- Date: 2026-11-02
- Project: sermon-proof
- Type: feature
- Related logs: 1102a_unify_n59_file_naming.md, 1026a_transcript_format_survey_and_design.md, 1026b_initial_implementation.md
- Cross-project: `<語料>/N59_雅各書/` (source data, read only in this step)
- Commit: uncommitted

#### Goal / why
The maintainer wants one common, subtitle-like intermediate format for finished transcripts so that a later web front end can show text next to the mp3, users can submit updates, and AI can read the transcript with background context. Decision (approved): **WebVTT, one `.vtt` per transcript**, produced 1:1 from the existing segments. The `.md` files stay as they are for now; the sermon-proof editor does not read `.vtt` yet.

#### Starting state
All 34 N59 sermons have `X-ver1.md` (proofread) and `X-ver1.orig.md` (machine draft) after 1102a. Segments carry only a start time; headers/tables are free-form and inconsistent.

#### What changed (behavior level)
- `internal/audio/duration.go`: `Duration(path)` sums MP3 frame samples (skips a leading Xing/Info frame).
- `internal/transcript/vtt.go`: `VTT{Meta []KV, Cues []Cue}`, `FromDocument`, `(*VTT).String()`, `ParseVTT`, `FormatVTTTime`.
- `tools/mdtovtt`: `go run ./tools/mdtovtt -out DIR FOLDER_OR_FILE...` converts every `N59_a_b_c_d-verN.md` and `-verN.orig.md`; never overwrites (O_EXCL, reports SKIP); parses each result back and compares start + text with the source segments before writing.
- Run on the 34 sermons into a scratch dir: 68 files, 0 failures, durations match the md headers (±1 ms).

#### Design and decisions
File layout (`\n` line endings, trailing newline):

```
WEBVTT

NOTE
book: 雅各書 (N59)
passage: 5:10–11
speaker: <講員>
audio: N59_5_10_5_11.mp3
duration: 08:34.324
version: ver1
status: proofread | machine-draft
draft: N59_5_10_5_11-ver1.orig.vtt      (final files only)
timing: 每段開始時間為自動對齊，未經人工校準；結束時間為下一段開始時間
notation: 「……」與「...」表示停頓、轉折或未完成句，不是刪節[；「???」表示未知]
converted-from: N59_5_10_5_11-ver1.md

s001
00:00.000 --> 00:09.680
text on one line (or several lines if the md segment had continuation lines)
```
- One cue per md segment; id `sNNN` (1-based, in order). End = next cue's start; last cue ends at audio duration; if that is not after the start, start+1000 ms.
- Times `mm:ss.mmm`, `hh:mm:ss.mmm` from one hour. `ParseTimeMs` is reused for reading.
- Cue text is the segment body, trimmed, CRLF -> LF. Payload escapes `&`, `<`, `>` as `&amp; &lt; &gt;` (so `-->` can never appear in a payload); the parser reverses it. Source data had none of these characters.
- Metadata is the first `NOTE` block, `key: value` lines (players ignore it). Derived: book code from filename `N59_a_b_c_d`; book name = parent folder `N59_雅各書`; speaker = grandparent folder; passage = `a:b`, `a:b–d` (same chapter) or `a:b–c:d`.
- `status: proofread` for `-verN.md` comes from the maintainer's explicit statement that all 34 are finished (flag `-status`); the tool never infers it, in keeping with "never auto-mark as human-confirmed". Machine drafts get `machine-draft`.
- Dropped on purpose (still in the `.md`/`.orig.md`): per-file method/model header, stale `## 二、待人工確認清單` table, old "尚未逐段人工聽校" disclaimer. Inline `[疑似：詞，t]` markers (only in machine drafts) are kept verbatim in cue text.
- Machine draft backup name by existing rule `OrigPath`: `X-ver1.orig.vtt` (works for any extension).

#### Key files / types / functions
`internal/transcript/vtt.go`, `vtt_test.go`; `internal/audio/duration.go` (+ `TestDuration` in `mp3_test.go`); `tools/mdtovtt/main.go`.

#### Contracts and algorithms
Round-trip guarantee for the conversion is semantic (start ms + trimmed text per segment), not byte-exact; the `.md` is not replaced. `ParseVTT(String(v)).String()` is stable (tested on `testdata/*.md`).

#### Gotchas
- The Write tool turned a `"﻿"` Go literal into a raw BOM and broke compilation; use `"\xef\xbb\xbf"`.
- `4_7`, `4_11`, `4_13` `-ver1.md` still mention `[疑似` in the stale table only; their cues have none.
- Last cue end depends on the mp3 being next to the md; without it the duration/audio fields are omitted and the last cue gets start+1000 ms.

#### Verification
`go vet ./...`, `go test ./...` pass (new: `TestVTTFromTestdata`, `TestVTTEscapeAndMultiline`, `TestFormatVTTTime`, `TestParseVTTRejectsNonVTT`, `TestDuration`). Converter run on all 34 sermons -> 68 `.vtt` in the session scratchpad (not yet in the data folder); 0 final files contain `疑似`.

#### Open issues / next steps
- Decide whether to write the `.vtt` files into the sermon folder (not done; that folder is the maintainer's data).
- Teach sermon-proof to open/save `.vtt` (cue = segment; keep "only change text" and `.orig` backup; review sidecar keyed by cue id).
- Remaining md inconsistencies are moot for the vtt but still exist in the `.md` files.
- Front end: `<audio>` + `TextTrack` (`mode = "hidden"`, `cuechange`) for highlight/seek.

#### Addendum (2026-11-02, same day)
The maintainer approved writing the output into the data folder. `go run ./tools/mdtovtt -out <N59_雅各書> <N59_雅各書>` created 68 new `.vtt` files there (nothing pre-existing, no overwrites); they are byte-identical to the scratch run. The folder now holds, per sermon: `.mp3`, `-ver1.md`, `-ver1.orig.md`, `-ver1.vtt`, `-ver1.orig.vtt`. The `.md` files were kept.
