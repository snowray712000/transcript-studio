# 逐字稿格式普查與設計決定

2026-10-26（10-25 深夜開始討論）· 原專案 sermon-proof（Go）· 調查，未寫程式 · 原編號 `1026a`（原文附於下方）

## User request
想要一個本機工具：邊聽音檔邊校對講道逐字稿（`.md`），直接改回原檔。動手前先看真實檔案，讓解析器和 round-trip 保證符合實際資料。

## 當時看到的資料（唯讀普查 43 個 `.md`）
- **換行**：每檔不同（約 35 個 CRLF、8 個 LF），同一檔沒有混用；仍要求工具照各檔原樣保留。沒看到 BOM，但照樣處理。
- **段首兩種寫法**：`**[mm:ss.mmm]**`（25 檔）與 `[mm:ss.mmm]`（17 檔）。一段一行、段間空行，在「## 一、逐字稿」下。
- 時間是 `mm:ss.mmm`（分可超過 59；也接受 `h:mm:ss.mmm`）。
- 存疑標記 `[疑似：詞，mm:ss.mmm]` 在行內；詞本身可能含全形逗號（例：`[疑似：那麼，這樣，00:12.000]`），所以 regex 靠結尾時間定位。
- 檔尾「## 二、待人工確認清單」表格和行內標記重複，且改字後**不會更新** → 工具不碰它，清單自己從行內標記建。
- 檔頭格式不一；`???`（聽不出）與 `...`（停頓）是一般文字。
- 有的 `.md` 不是逐字稿（零段落），要能整檔當原文載入。
- 音檔是 48 kbps 單聲道 mp3、沒有 Xing/Info 標頭（後來引出 `261026c`）。

## Decisions & rationale（維護者回覆「照建議」）
1. 只用 Go 標準庫 + 原生 HTML/JS/CSS，嵌成單一執行檔；只綁 `127.0.0.1`；選檔用 osascript。
2. **Round-trip 靠結構保證**：文件 = 原文區塊與段落的序列；沒改的段落直接輸出原始位元組。
3. 檢視時標亮存疑處，點段落才換成 `<textarea>`（輸入法安全、看得到原始標記）。否決：contenteditable。
4. 編輯框 Enter 不換行（段落維持一段）；切段／併段會動到時間戳，不做。
5. 「已校對」「已確認」記在旁邊的 `X.review.json`，不寫進 `.md`，**永遠不自動勾**。
6. 「解除」只在使用者按下時把標記換成詞。
7. 快捷鍵分瀏覽／編輯兩模式，避開瀏覽器與 macOS 保留鍵。
8. 跳轉預設提前 0.5 秒（可選 0/0.5/1/2）：段落時間是自動對齊、沒校準過。
9. 不自動存檔；未存修改以草稿放 localStorage（key 含路徑與檔案 hash）。
10. 隨機 port、自動開瀏覽器、Ctrl+C 結束。
11. 備份 `X.orig.md` 放同資料夾；開檔時拒絕 `.orig.md`，配對音檔時略過。

## 改寫到 Rust 之後
- 第 1 點：改為 Rust + axum，可引入 crate；前端改 TypeScript + Vite（仍不用框架）。可監聽非 loopback（自動 HTTPS + 登入），預設仍只有本機。
- 第 10 點：固定 port 10021（開發 10020），草稿與播放位置重啟後還在；隨機 token 拿掉。
- 2–9、11 原樣保留。行尾與 round-trip 的要求現在寫在本專案 `CLAUDE.md`。

## Not done / not verified
普查當時只讀資料，沒有建置任何東西。

---

## 原始紀錄（全文）

以下是 sermon-proof 當時的紀錄全文（英文），只做了去識別。裡面的路徑、指令、套件是 Go 版的；現在的對應與差異看上面「改寫到 Rust 之後」、`261228i`（現行規格）。`<語料>` = 放 mp3 與逐字稿的資料夾。

### Transcript format survey and design decisions

- Date: 2026-10-26 (planning discussion started late 2026-10-25)
- Project: sermon-proof
- Type: investigation
- Related logs: 1026b_initial_implementation.md
- Cross-project: `../語音辨識/` (pipeline that produces the transcripts; its `AGENTS.md` defines the content rules)
- Commit: uncommitted

#### Goal / why
The maintainer wants a local tool to proofread sermon transcripts (`.md`) while listening to the matching audio, editing the `.md` in place. Before coding, the real files were surveyed so the parser and round-trip guarantee match reality, and the maintainer approved a set of design decisions.

#### Starting state
Empty project folder. Go 1.27.3 was already installed (`/opt/homebrew/bin/go`) although the maintainer believed it was not, so no brew install was needed. Samples: `<語料>/N59_雅各書/` (34 mp3, 34 `-ver1.md`, 8 `-ver1-manual.md`, plus a non-transcript `_prompt_period_using_mac_m1.md`). That folder is the maintainer's source data: read-only.

#### What was found (facts about the data)
- **Line endings are mixed per file**: ~35 files CRLF, 8 LF. No file mixes both, but the tool must preserve whatever each file uses. No BOM seen (handled anyway).
- **Two segment prefix styles**: `**[mm:ss.mmm]**` (bold, 25 files) and plain `[mm:ss.mmm]` (17 files, including `-manual`). Always one segment per line, blank line between segments, inside `## 一、逐字稿`.
- Time format is always `mm:ss.mmm` (minutes may exceed 59 in principle; the parser also accepts `h:mm:ss.mmm`).
- Suspect marker `[疑似：詞，mm:ss.mmm]` appears inline; the word itself may contain full-width commas (`那麼，這樣`), so the regex anchors on the trailing time. Some files (e.g. the manual ones) have none.
- Files end with `## 二、待人工確認清單`, a markdown table (`| 回聽時間（自動） | 疑似內容／範圍 | 不確定之處 |`). It duplicates the inline markers but is NOT updated when text is edited; the tool leaves it untouched and builds its own suspect list from the inline markers.
- Header blocks differ (bullet lists vs `>` quote). Manual files may contain `???` (unknown) and `...` (pause) which are plain text.
- Two `.md` in the folder are not transcripts (zero segments): they must load as all-Raw.
- Audio is 48 kbps mono 44.1 kHz mp3 without a Xing/Info header (see `1026c_mp3_seek_drift_fix.md`).

#### Design and decisions (approved by the maintainer: "all as recommended")
1. Go standard library only; front end is vanilla HTML/JS/CSS embedded with `go:embed`; server binds `127.0.0.1` only; macOS file dialog via `osascript`.
2. Round-trip by construction: document = ordered blocks of Raw text and Segments; unchanged segments are emitted from their original bytes.
3. Edit UI: view mode shows highlighted suspects; click a segment to edit in a `<textarea>` (IME-safe, shows the raw markers). Rejected: contenteditable.
4. Enter does not insert a newline in the editor (segments stay single-paragraph); split/merge segments is out of scope for v1 (timestamps).
5. "Reviewed" checkboxes (per segment and per suspect) live in a sidecar `X.review.json`, never in the `.md`, and are never set automatically.
6. A "解除" button turns `[疑似：詞，t]` into `詞` on explicit user action only.
7. Keyboard: browse mode (Space, arrows, R, `[` `]`, Enter, N, C) vs edit mode (Esc = play/pause, ⌘Enter, ⌘↑/↓, ⌘[ ⌘], ⌘S). Browser-reserved and macOS-reserved combos avoided.
8. Jumps start 0.5 s early by default (selectable 0/0.5/1/2) because segment times are auto-aligned and uncalibrated.
9. No autosave to the file; unsaved edits are kept as a draft in `localStorage` keyed by path and file hash.
10. Random port, browser opened automatically (`-no-open`, `-port` flags), stops on Ctrl+C. `git init` done; commits only on request.
11. Backup is `X.orig.md` in the same folder; `.orig.md` files are refused by the opener and skipped in audio pairing.

#### Key files
See `1026b_initial_implementation.md`.

#### Gotchas
- Do not assume LF. Do not assume `**` around timestamps.
- Do not trust the table at the end of the file to reflect current text.

#### Verification
Surveyed with grep/awk over all 43 `.md` files (read-only). Nothing built in this step.

#### Open issues / next steps
Read `../語音辨識/AGENTS.md` rules when changing anything about how `...`, `???`, or `疑似` are treated.
