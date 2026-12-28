# 編輯器直接開／改／存 `.vtt`

2026-11-02 · sermon-proof 1.3.1 → 1.4.0 · 原編號 `1102c`（原文附於下方）

## User request
`.vtt` 也要有同樣的校對體驗：逐位元組 round-trip、同樣的存檔保護；`.md` 照舊。之後純網頁（沒有後端）和 AI 也要用，所以格式邏輯集中一處、新前端邏輯不依賴 `/api/*`。

## Decisions & rationale
- **一個 `Document`、兩個解析器**（否決另立 vtt 型別）：只有「改過的 cue」的輸出分支不同；沒改的輸出原始位元組。
- 第一行（可帶 BOM）必須是 `WEBVTT`。NOTE、STYLE、REGION、格式錯的時間行、payload 含 `-->` 的區塊 → 全當原文保留。cue id 不假設是數字；只有空白的行不算空行。
- payload 有原始標籤或未跳脫字元（`<v Bob>`、`&nbsp;`）時，重新跳脫會弄壞 → **唯讀**（顯示、不給改）。
- 改後內文含空行會讓 cue 被切開 → 存檔拒絕並指出是哪個時間。
- `review.json` 會撞名（`X.md` 和 `X.vtt`），且兩檔可能分岔 → `.vtt` 用 `X.vtt.review.json`。
- 不改 NOTE、status、時間。
- 前端純函式抽到 `vttview.js`（時間解析、二分搜尋、meta、疑似標記），靜態頁可直接載入。

## Results（原版）
testdata + 4000 組隨機混合 + 69 `.md`／68 `.vtt` 真實檔 round-trip 全同；瀏覽器實測改 cue、存檔、解除、409。

## 踩雷
`.orig.vtt` 開檔時拒絕；語料裡的 `X.orig.vtt` 是機器初稿，所以第一次存 `X.vtt` 不會另做備份（和 `.md` 一樣）。

## 後續
同日維護者決定 `.md` 才是唯一來源（`261102e`）；本功能保留但不宣傳。

## 改寫到 Rust 之後
`src/transcript/vttdoc.rs`（`parse_vtt_doc`）、`parse_by_name`。`vttview.js` 變成 TS 模組 `web/src/vttview.ts`：仍是純函式，但**靜態頁不能再直接 `<script>` 載入**，要先建置。

## Not done / not verified
貼上多行文字要到存檔才擋；沒有 JS 自動測試。

---

## 原始紀錄（全文）

以下是 sermon-proof 當時的紀錄全文（英文），只做了去識別。裡面的路徑、指令、套件是 Go 版的；現在的對應與差異看上面「改寫到 Rust 之後」、`261228i`（現行規格）。`<語料>` = 放 mp3 與逐字稿的資料夾。

### Open, proofread and safely save WebVTT (.vtt) transcripts in sermon-proof

- Date: 2026-11-02
- Project: sermon-proof
- Type: feature
- Related logs: 1102b_webvtt_intermediate_format_and_converter.md, 1102a_unify_n59_file_naming.md, 1026b_initial_implementation.md
- Cross-project: data folder `<語料>/N59_雅各書/` (read only here; two files copied into `testdata/`)
- Commit: uncommitted
- Version: 1.3.1 -> 1.4.0

#### Goal / why
After 1102b the 34 N59 sermons exist as `X-ver1.vtt` (proofread) and `X-ver1.orig.vtt` (machine draft). The maintainer wants the same proofreading experience for `.vtt`, with byte-exact round-trip and the existing save safety, while `.md` keeps working. The `.vtt` will later also be used by a plain-web page (`<audio>` + TextTrack, no Go backend) and as AI context, so format logic must live in one place (`internal/transcript`) and new front-end logic must not depend on `/api/*`.

#### Starting state
`transcript.ParseVTT`/`VTT` (vtt.go) is lossy (drops CRLF, BOM, STYLE/REGION/other NOTE, cue settings) and stays only for `tools/mdtovtt`. Session/server/dialogs/pairing were `.md`-only (`OpenMD`).

#### What changed (behavior level)
- `sermon-proof X.vtt` / "開啟" dialog (md + vtt filter) / drag-drop open `.md` or `.vtt`. `.orig.md` and `.orig.vtt` are refused. A `.vtt` without a `WEBVTT` first line is refused ("not a WebVTT file").
- Same editing UX; title bar shows `book passage · speaker` from the NOTE block (tooltip = all NOTE lines), read only. The tool never edits NOTE / `status` / timings.
- Save: first save copies `X.orig.vtt` (never overwritten), temp file + rename, 409 when the disk hash differs — all by the existing `transcript.Save`.
- Version 1.4.0.

#### Design and decisions
**One `Document`, two parsers** (chosen over a separate vtt type): `Document` gained `Format` ("md" | "vtt"; `Parse` sets "md"), `Meta []KV`; `Block` gained `EndMs`, `ReadOnly`. `ParseVTTDoc` (new `internal/transcript/vttdoc.go`) builds Raw blocks + one segment per cue; `Render`, `Apply`, `Clone`, session and API are shared. `Render` branches on `Format` for an *edited* cue only; untouched cues emit `Raw`, which is what guarantees byte-exact round-trip. `ParseByName(name, text)` picks the parser by extension.

**vtt parsing rules** (`ParseVTTDoc`): lines via `splitLines` (CRLF/LF per line; lone CR is not a terminator, so such text stays inside a line and still round-trips). First line, after an optional BOM, must be `WEBVTT` or start with `WEBVTT ` / `WEBVTT\t`, else `ErrNotVTT`. The header block (up to the first empty line) is Raw. Then blocks are runs of non-empty lines separated by empty lines (a line of only spaces is *not* blank, as in the spec). A block is:
- NOTE (`NOTE`, `NOTE `, `NOTE\t` first line): Raw; the first one before any cue supplies `Meta` (`key: value` lines cut at `": "`, order kept).
- A cue if line 0 matches the timing regexp `^((?:\d{2,}:)?\d{2}:\d{2}\.\d{3})[ \t]+-->[ \t]+(same)(?:[ \t].*)?$`, or line 0 has no `-->` and line 1 matches (line 0 = cue id, any text: not assumed numeric). Payload = following lines. If any payload line contains `-->` the whole block stays Raw (a player would split it).
- Anything else (STYLE, REGION, malformed timing, stray text): Raw. Raw runs merge, including blank lines.
A cue segment: `Prefix` = id line + timing line with their EOLs (cue settings stay inside it, untouched), `Time` = start text as in file, `StartMs`/`EndMs` from the timing line, `Body` = payload lines joined with their original inner EOLs, with `&amp; &lt; &gt;` undone, `EOL` = last payload line's terminator (the timing line's if the payload is empty), `Raw` = exact original bytes.

**Escaping**: display/edit text is unescaped; on save of an edited cue `vttEscape` (`& < >` -> entities) is applied. Cue payload from `tools/mdtovtt` always satisfies `escape(unescape(x)) == x`. A payload that does not (raw `<v Bob>`/`<b>` tags, a bare `&nbsp;`) would be corrupted by re-escaping, so such cues get `ReadOnly = true`: `Apply` rejects edits to them, the UI shows them but refuses to edit (toast). They still round-trip untouched.

**Edit rendering** (`renderVTTCue`): `Prefix` + escaped body + `EOL`. Body emptied -> only `Prefix` (no stray blank line). Payload-less cue whose timing line is the unterminated end of file -> a `d.EOL` is inserted before the new text. `Apply` (via `checkVTTEdit`) refuses a body with an empty line (`"a\n\nb"`, leading/trailing `\n`): in WebVTT an empty line ends the cue, so it would silently split it. Enter in the editor is still blocked, but pasting multi-line text can produce this; the save then fails with a message naming the cue time and all edits stay in the browser. Multi-line cues are preserved exactly (CRLF kept; `normalize` uses the dominant EOL for new line breaks).

**Names/paths** (`internal/transcript/pair.go`, `save.go`): `IsOrigName` knows `.orig.md` and `.orig.vtt`; `IsVTTName`, `IsTranscriptName` added; `PairAudio` strips `.md` or `.vtt` then the usual `.orig` / `-manual` / `-verN` suffix loop (`X-ver1.vtt` -> `X.mp3`). `OrigPath` unchanged: `X-ver1.vtt` -> `X-ver1.orig.vtt`. **`ReviewPath` would have collided** (`X-ver1.md` and `X-ver1.vtt` both -> `X-ver1.review.json`; keys are start ms so they would silently share ticks of two files that may diverge). For `.vtt` it is now `X-ver1.vtt.review.json`; the `.md` name is unchanged. Ticks made on the `.md` are therefore not carried over to the `.vtt` (the data folder has no `.review.json` files anyway).

**Session/API**: `Session.OpenMD` renamed `Open` (callers: main.go, server.go, tests); also parses before touching session state, so a failed open keeps the old file. `Session.Save` now parses the rendered output before writing to disk. `/api/*` routes and shapes unchanged; `State` adds `format` ("md"|"vtt") and `meta` (`[{Key,Value}]`, null for md); `Seg` adds `endMs` and `readOnly` (both `omitempty`; md has neither). `mdPath`/`mdName`/`/api/pick-md` names kept for compatibility (they now mean "transcript"). `filedlg` kind `"md"` now offers `md` + `vtt`. Drop: `dropKind(".vtt")` = transcript. main.go accepts a `.vtt` argument.

**Front end** (no rewrite of app.js): new `web/vttview.js` (classic script, global `VTTView`, also `module.exports`; embedded and routed `GET /vttview.js`; loaded before app.js) with pure functions `parseTimeMs`, `formatTime(ms)` (`mm:ss.mmm`/`hh:mm:ss.mmm`), `cueIndexAt(cues, ms)` (last cue with `startMs <= ms`, -1 if none; only start times are used so odd `endMs` in foreign files never matter), `metaGet`, `metaSummary`, `metaText`, `findSuspects` (the `[疑似：詞，mm:ss.mmm]` regex moved here, built fresh per call), `splitSuspects`. app.js uses them (`parseMs`, `suspectsOf`, `segAt`, title-bar `#meta`), plus `.orig.<format>` label, `TRANSCRIPT_EXT` for drops, and `readOnly` guards (click, Enter, ⌘↑/↓ via `startEdit`, 解除 via `removeSuspect`). No cue-count/id/single-line assumptions were added, so `<audio>` + `TextTrack` (`mode="hidden"`, `cuechange`) can drive it later.

#### Key files / types / functions
`internal/transcript/vttdoc.go` (`ParseVTTDoc`, `addVTTBlock`, `checkVTTEdit`, `renderVTTCue`, `ParseByName`), `doc.go` (`Format`, `Meta`, `EndMs`, `ReadOnly`, `dominantEOL`), `pair.go`, `save.go`, `internal/server/session.go` (`Open`, `State`), `server.go`, `internal/filedlg/filedlg.go`, `main.go`, `web/vttview.js`, `web/app.js`, `web/index.html` (`#meta`), `web/embed.go`.

#### Contracts and algorithms
- `ParseVTTDoc(s).Render() == s` for every `s` that starts with `WEBVTT` (tested: edge cases, 4000 random mixes of CRLF/BOM/NOTE/STYLE/REGION/tags/`-->`, both testdata files, all 34 real sermons).
- Editing cue *k* changes only cue *k*'s payload bytes; `Apply` ignores a text equal to the current body.
- `.md` behavior unchanged (`TestRoundTrip*`, `TestSessionSaveFlow` untouched except the rename).

#### Gotchas
- `.orig.vtt` is refused on open, but the completion check in the task prompt says to open `N59_1_12_1_13-ver1.orig.vtt` (the one with `[疑似`). Resolution: copy it under another name (I used `N59_1_12_1_13-ver1.vtt` in the scratchpad); the first save then created a pre-save backup `X-ver1.orig.vtt` identical to the copy. Left to the maintainer if opening `.orig.vtt` should be allowed after all.
- In the real data folder `X-ver1.orig.vtt` already exists as the *machine draft*, so the first save of `X-ver1.vtt` keeps it (O_EXCL) and makes no pre-save backup — same as `.md` today. The draft is the intended `.orig`.
- A `.vtt` timing line with a 1-digit hour/minute or `,` decimal separator is not recognised: that block stays Raw (not editable, preserved).
- Do not use `ParseVTT` for saving. Do not write a literal BOM in Go source (use `"\xef\xbb\xbf"`).

#### Verification
`gofmt -l .` empty; `go vet ./...`, `go test ./...` pass. New tests: `vttdoc_test.go` (testdata round-trip, lossy-parser agreement, edge cases, non-vtt rejection, random round-trip, cue parsing/unescape, single-cue edit, empty-payload cases, unwritable edits, byte-level "only one block changed", pair/orig/review names) and `session_test.go` (`TestSessionVTTSaveFlow`: no-op save, edit with `& < >`, backup identical and kept on 2nd save, stale-hash and external-change 409, refused bad edit leaves file alone, sidecar `X.vtt.review.json` without touching `X.review.json`, `.orig.vtt`/`.txt`/non-WEBVTT refused and failed open keeps session; `TestSessionMDStateUnchanged`; `TestDropKind`). `SERMON_PROOF_CORPUS=<N59 folder> go test ./internal/transcript -run Corpus -v`: 69 `.md` and 68 `.vtt` round-trip byte-exact (read only). `node` sanity check of `vttview.js`. Manual in the Browser pane on scratchpad copies: opened `N59_5_10_5_11-ver1.vtt` (21 cues, 08:34 duration, meta in title bar), played from 60 s and the active cue followed, edited a cue with ` & <…>` and saved with ⌘S: `.orig.vtt` created with the original SHA-256, `diff` shows one line changed and escaped; opened the machine draft copy (85 suspect markers listed), 解除 + ⌘S + `C` (sidecar `*.vtt.review.json`), externally modified file -> `/api/save` returned 409. A `.md` copy still loads (`format: md`, no meta). `.orig.vtt` on the command line exits 1.

#### Open issues / next steps
- **`.md` and `.vtt` can diverge**: the tool only edits the file you opened and never syncs the other (`X-ver1.md` vs `X-ver1.vtt`). Which one is the single source of truth is the maintainer's decision; not decided here. The `.review.json` sidecars are separate for the same reason.
- `tools/mdtovtt` + `ParseVTT` still exist; `mdtovtt` never overwrites existing `.vtt`.
- No automated JS tests (no npm/test runner by rule); `vttview.js` was checked with `node -e`. A web-only page can reuse `vttview.js` as is.
- Paste of multi-line text into a cue editor is only caught at save time (error names the cue time); could be sanitised in the textarea.
- Windows/Linux file dialog with the two-extension filter is untested on real machines.

#### Addendum (2026-11-02, later)
The maintainer decided `.md` stays the single source and `.vtt` is only a derived copy; this feature is kept but not advertised. See `1102e_md_is_source_export_vtt.md` (export button, shared `internal/vttexport`, `mdtovtt -force`). Open issue above about md/vtt divergence is therefore resolved by decision: `.md` wins.

---

## 附：當時給 AI 的任務需求書（`prompt-vtt-support.md`，含對純網頁版的預留要求）

### 任務：讓 sermon-proof 能開啟、校對、存檔 `.vtt`（WebVTT 逐字稿）

在 `<sermon-proof>` 執行。先讀 `CLAUDE.md`（原則與規則一律遵守）、`ai-log/index.md`，再讀這幾份 log：`1102a_unify_n59_file_naming`、`1102b_webvtt_intermediate_format_and_converter`、`1026b_initial_implementation`（API、存檔、快捷鍵、陷阱）。完成後依 `ai-log/README.md` 寫新的 log 並更新 index。

#### 背景

使用者已把 N59 雅各書 34 集校完，並決定以 **WebVTT** 當逐字稿的通用中繼格式（每集 `X-ver1.vtt`，機器原稿 `X-ver1.orig.vtt`，由 `tools/mdtovtt` 從 `.md` 轉出）。現在 sermon-proof 只能開 `.md`。目標：**同樣的校對體驗，也能開 `.vtt`**；`.md` 仍須照常運作。

範例檔：`<語料>/N59_雅各書/`（**唯讀，不要修改**）。要手動測試時，把檔案複製到 scratchpad 或 `testdata/`。

#### 已定案的格式（`tools/mdtovtt` 的輸出）

```
WEBVTT

NOTE
book: 雅各書 (N59)
passage: 5:10–11
speaker: <講員>
audio: N59_5_10_5_11.mp3
duration: 08:34.324
version: ver1
status: proofread            ← 機器原稿為 machine-draft
draft: N59_5_10_5_11-ver1.orig.vtt
timing: ...
notation: ...
converted-from: N59_5_10_5_11-ver1.md

s001
00:00.000 --> 00:09.680
一段文字（可能多行）

s002
00:09.680 --> 00:25.100
...
```

- 一個 cue = 一個校對段落。cue 結束時間 = 下一段開始時間（最後一段 = 音檔長度）；時間只有「開始」是自動對齊的線索。
- cue 文字中 `&` `<` `>` 以 `&amp; &lt; &gt;` 跳脫。編輯器要顯示／編輯**還原後**的文字，存檔時再跳脫。
- 開頭 `NOTE` 區塊是背景資料。**工具不得自動改它，尤其不得自動改 `status`**（不自動標記「已人工確認」）。唯讀顯示在頁面上即可（書卷／經文範圍／講員）。
- 目前 `internal/transcript/vtt.go` 的 `ParseVTT` 是**有損**的（會丟掉 CRLF、BOM、STYLE/REGION/其他 NOTE、cue settings），只適合轉換工具與驗證，**不能直接拿來存檔**。

#### 要做的事

1. **Round-trip 解析**：沿用 `doc.go` 的作法（Raw 區塊 + 可編輯的 segment，未改動的 cue 用原始位元組輸出），讓 `.vtt` 讀入再寫出**逐位元組相同**（含 CRLF／LF、BOM、結尾有無換行、STYLE/REGION/NOTE、cue id、cue settings、不認得的內容）。只改使用者改過的 cue 的文字。建議（不強制）直接擴充現有 `Document`：vtt 的 segment 以 `Prefix`＝「id 行＋時間行（含換行）」、`Body`＝還原後文字；跳脫與還原放在 vtt 這一層。請自行評估後決定，並在 log 說明。
2. **Session／API**：`OpenMD` 也接受 `.vtt`（可改名為更中性的名稱，但 `/api/*` 對前端的形狀盡量不變；`State` 加 `format: "md"|"vtt"` 與唯讀的 `meta`（NOTE 的 key/value）即可）。`segments` 仍是 `{id,startMs,time,body}`。若順手把 `endMs` 帶出去也可以（前端之後可能用到），但不要因此重寫前端。
3. **周邊要跟著支援 `.vtt`**：選檔對話框（`internal/filedlg`）的副檔名；拖曳開檔與 `internal/locate` 的副檔名判斷；`IsOrigName` 要認得 `.orig.vtt`（開啟時拒絕）；`PairAudio` 從 `X-ver1.vtt` 找到 `X.mp3`；`OrigPath`／`ReviewPath` 對 `.vtt` 的行為（`X-ver1.vtt` → `X-ver1.orig.vtt`、`X-ver1.review.json`——請確認不會與 `.md` 的 sidecar 撞名，若會，說明處理方式）。存檔安全規則完全沿用：首次存檔備份 `.orig`（絕不覆蓋）、同資料夾暫存檔 + `rename`、存檔前比對 hash（被外部改過回 409）。
4. **前端**：維持現有互動（點段落編輯、快捷鍵、`[疑似：…]` 標記與清單、校對勾選、播放跟隨）。段落內多行的處理與 `.md` 一致（Enter 不插入換行；原有的多行 cue 要能無損保存）。標題列顯示 NOTE 裡的書卷／經文範圍／講員（若有）。
5. **測試（必須）**：
   - 把幾個代表性 `.vtt`（含一個校正稿、一個含 `[疑似` 的機器原稿）複製進 `testdata/`，做 round-trip 測試；另做仿 `doc_test.go` 的隨機輸入 round-trip，以及 CRLF／BOM／cue settings／STYLE／NOTE／空 payload 的邊界案例。
   - 改一個 cue 後只有該 cue 變動、其他位元組不變；含 `&` `<` `>` 的文字存取正確。
   - Session／存檔層對 `.vtt` 的備份、hash 衝突、sidecar 測試（參考 `session_test.go`）。
   - 可用環境變數 `SERMON_PROOF_CORPUS=<資料夾>` 對真實 34 集（`.vtt` 與 `.md`）跑 round-trip（唯讀）。
6. 版本號在 `internal/version` 依先前作法升（新功能升 minor）；`go vet ./...`、`go test ./...` 全過；`gofmt -l` 無輸出；用瀏覽器實際開一個 `.vtt` 走一遍（開啟、播放、改字、存檔、再開、確認 `.orig.vtt` 與 hash）。

#### 設計要求：為「之後的純網頁版」預留

使用者之後會把音檔與 `.vtt` 放上網站，由純 HTML/JS 頁面（沒有 Go 後端）顯示逐字稿與播放，並可能讓 AI 讀同一份 `.vtt` 當背景。所以：

- **格式邏輯只放一處**：vtt 的解析／輸出放在 `internal/transcript`，**不依賴 server 或前端**；不要把格式細節寫進 `internal/server`。
- **前端的可重用部分不要綁死本機 API**：新寫的顯示／查找邏輯（時間格式化、依播放時間找目前 cue、NOTE 元資料顯示、`[疑似…]` 高亮）請寫成不呼叫 `/api/*` 的純函式，必要時拆成獨立檔（例如 `web/` 下新檔；注意 `server.go` 目前只明確 route `app.js` 與 `style.css`，新檔要補 route 與 embed）。不要為此大改現有 `app.js`，只要新增的部分遵守即可。
- 播放同步未來可用 `<audio>` + `TextTrack`（`mode="hidden"`，`cuechange`）；目前不必實作，但別做出與它衝突的假設（例如假設 cue 一定單行、或 id 一定是數字）。

#### 不要做

- 不要刪除、改寫或「同步」`.md`；工具只改使用者開啟的那個檔。`.md` 與 `.vtt` 可能分歧，這件事在 log 的 Open issues 說明即可，**不要自行決定誰是唯一來源**。
- 不要自動改 NOTE、`status`、時間；不要拆併 cue；不要自動改字。
- 不引入第三方套件；不用 npm；不 commit／push（使用者要求才做）；不要 stage 執行檔、`.DS_Store`、`.claude/`。
- 不要修改資料夾 `<語料>/N59_雅各書/`。

#### 完成標準

用 sermon-proof 開 `N59_5_10_5_11-ver1.vtt` 與 `N59_1_12_1_13-ver1.orig.vtt`（複製到 scratchpad），能播放跟隨、編輯、存檔，未改動時存回的檔與原檔逐位元組相同；`.md` 流程不受影響；測試全過；ai-log 已寫（英文，足以重現：格式、round-trip 作法、API 變動、陷阱）。
