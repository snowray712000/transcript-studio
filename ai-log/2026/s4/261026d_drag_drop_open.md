# 拖曳開檔：瀏覽器不給路徑，由伺服器找回來

2026-10-26 · sermon-proof `internal/locate`、`/api/open-dropped`、`web/` · 原編號 `1026d`（原文附於下方）

## User request
希望把檔案直接拖進視窗，不必走「開啟」「音檔」對話框。

## Decisions & rationale
- 網頁拿不到拖曳檔的路徑（只有名稱、大小、修改時間）。存檔必須寫回原位置，所以上傳內容不可行 → 瀏覽器送這三項，**伺服器自己找**。
- 依序嘗試，有結果就停：① `text/uri-list` 的 `file://`（Safari 有、Chrome 沒有）② Spotlight `mdfind`（5 秒逾時）③ 走訪目前開著的檔案的資料夾與上一層，深度 3。
- 大小相同且 mtime 差 ≤1 ms 才算；零個 → 請用按鈕；多個一模一樣 → 報「有多個」，什麼都不開。
- `.md` 先開（自動配音檔），拖入的音檔再蓋過；只拖音檔要先有逐字稿，且保留未存修改。
- 前端一定要 `preventDefault`，否則瀏覽器會直接打開或播放檔案、離開頁面。

## Results（原版）
locate 測試（大小+mtime 過濾、URI、多重）與 curl 手測通過。

## 改寫到 Rust 之後（`src/locate/`、`web/src/drop.ts`）
- 端點改為**僅本機**（找的是伺服器的磁碟）。
- Spotlight 改查 `kMDItemFSName`：`mdfind -name` 比對顯示名稱，有標題標籤的 mp3 找不到（原版同樣有此問題）。
- WebKit 的 `lastModified` 只到秒：回報整秒時只比到秒。
- 詳見 `261228e`。

## Not done / not verified
原版沒有在真實瀏覽器做拖曳手勢。

---

## 原始紀錄（全文）

以下是 sermon-proof 當時的紀錄全文（英文），只做了去識別。裡面的路徑、指令、套件是 Go 版的；現在的對應與差異看上面「改寫到 Rust 之後」、`261228i`（現行規格）。`<語料>` = 放 mp3 與逐字稿的資料夾。

### Drag-and-drop opening of transcripts and audio; the server identifies the file because browsers hide dropped paths

- Date: 2026-10-26
- Project: sermon-proof
- Type: feature
- Related logs: 1026b_initial_implementation.md
- Commit: uncommitted

#### Goal / why
User asked to be able to drag files into the window instead of using the osascript "開啟" / "音檔" dialogs.

#### Key constraint
A web page never gets the real path of a dropped file (`File` exposes only `name`, `size`, `lastModified`). The tool must write back to the original location, so uploading bytes is not an option (saving would land elsewhere). Decision: the browser sends name/size/mtime and the **server finds the file**.

#### Design
- `internal/locate` (`Find(Query, dirs) (path, error)`): candidates come from, in order, stopping at the first step that yields a match:
  1. `file://` URIs from `dataTransfer.getData('text/uri-list')` (Safari supplies them; Chrome does not) whose basename equals `Name`;
  2. Spotlight `mdfind -name <Name>` (5 s timeout), keeping results whose basename equals `Name` exactly (mdfind is substring);
  3. a depth-3 `WalkDir` of the folders of the currently open md / audio and of their parents (Spotlight may exclude folders).
  A candidate is accepted only if size equals and mtime is within ±1 ms of `File.lastModified`. Zero matches → `ErrNotFound` (message tells the user to use the buttons); several matches (identical copies) → ambiguity error, nothing opened. No normalization of NFC/NFD names (no third-party packages).
- `POST /api/open-dropped` body `{files:[{name,size,mtimeMs}], uris:[...]}` (JSON + token like all `/api/*`). Extension decides kind: `.md` → transcript, `.mp3/.m4a/.wav` → audio, anything else → 400. At most one of each. The md is opened first via `Session.OpenMD` (which auto-pairs audio), then a dropped audio goes through `Session.SetAudio`. Audio alone requires a transcript already open. Returns the usual `State`. `Session.SearchDirs()` supplies the walk folders. `.orig.md` is still refused by `OpenMD`.
- Front end (`web/app.js`, "drag & drop" section): document-level `dragenter/dragover/dragleave/drop`, only for drags whose types include `Files`; `preventDefault` on dragover/drop is essential or the browser navigates to / plays the file. `body.dropping` shows a dashed overlay (`style.css`, `::after`). If a `.md` is dropped, `guardDirty()` runs first (unsaved-edit confirm) and the result goes through `adopt()`; audio-only drop keeps unsaved edits (`S = st; setAudio()`, same as `pickAudio`). Errors → `alert`.
- Round-trip/save invariants untouched: drop only reads.

#### Verification
`go test ./...` (new `internal/locate/locate_test.go`: size+mtime filtering, URI path, ambiguity). Manual curl against a built binary: valid testdata md opened (state returned), wrong size → not-found message, `.txt` → unsupported message. The actual browser drag gesture was not exercised in a real browser.
