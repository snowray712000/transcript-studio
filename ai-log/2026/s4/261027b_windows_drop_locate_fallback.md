# Windows 拖曳找不到檔案：加上全機走訪

2026-10-27 · sermon-proof `internal/locate` · 原編號 `1027b`（原文附於下方）

## User request
Windows 上拖曳一直顯示「找不到這個檔案的位置」，按鈕卻正常；懷疑是 `/` 與 `\` 的問題。

## Decisions & rationale
- 查過沒有分隔符錯誤。真正原因：三種找法在剛啟動的 Windows 全部落空——Chrome/Edge 不給 URI、沒有 Spotlight、還沒開檔所以沒有資料夾可走。
- 加最後手段：走訪家目錄 + Windows 各磁碟（深度 6、總時限 20 秒），找到的根就停。
- 全機走訪略過隱藏、`$` 開頭、`AppData`、`Windows`、`Program Files*`、`node_modules`、`ProgramData`、`System Volume Information`、`Library`。
- URI 支援 UNC（`file://server/share/x`）。
- 測試不可掃到真實家目錄（曾讓測試跑 17 秒）→ 全機根目錄做成可替換。

## Results（原版）
只靠推理 + 交叉編譯，沒有實機重現。下一篇證實深度不夠。

## 改寫到 Rust 之後
移植的是 `261101a` 之後的最終版（`src/locate/mod.rs`）；根目錄清單是 `Locator` 的欄位，測試預設為空。

## Not done / not verified
改寫後仍未在 Windows 實機測。

---

## 原始紀錄（全文）

以下是 sermon-proof 當時的紀錄全文（英文），只做了去識別。裡面的路徑、指令、套件是 Go 版的；現在的對應與差異看上面「改寫到 Rust 之後」、`261228i`（現行規格）。`<語料>` = 放 mp3 與逐字稿的資料夾。

### Windows drag-and-drop failed because nothing could locate the dropped file; added a wide home/drive walk

- Date: 2026-10-27
- Project: sermon-proof
- Type: fix
- Related logs: 1026d_drag_drop_open.md, 1027a_cross_platform_release_and_npm.md
- Commit: uncommitted

#### Symptom
On Windows, dragging a `.md` / audio onto the page failed ("找不到這個檔案的位置…") while the 開啟 / 音檔 dialog buttons worked. User suspected a `/` vs `\` path mismatch.

#### Diagnosis
No separator bug found (`uriPath` already converts `file:///C:/x` → `C:\x`; walk uses `filepath.Separator`). Real cause: `locate.Find` has three strategies and none works on a fresh Windows session — Chrome/Edge give no `text/uri-list`, `mdfind` is macOS-only, and the folder walk only covers the folders of an already-open transcript/audio (empty at start). Not reproduced on a real Windows machine (none available); verified by reasoning + cross-compile.

#### Changes (`internal/locate/locate.go`)
- New last-resort step `walkWide(name, add)` after the open-folder walk: roots from `wideRoots()` = user home, plus on Windows every existing drive root `C:\`…`Z:\`. Depth 6, 20 s overall deadline, stops at the first root that yields a match (so identical copies inside one root still report ambiguity). Same size + mtime(±1 ms) acceptance rule as before.
- `walkTree(root, name, depth, deadline, add)` replaces the inline walk. For wide walks `skipDir` prunes hidden/`$`-prefixed folders and `AppData`, `node_modules`, `Windows`, `Program Files*`, `ProgramData`, `System Volume Information`, `Library`. Walk errors on a file no longer `SkipDir` the whole folder.
- `uriPath`: Windows UNC (`file://server/share/x` → `\\server\share\x`), and `filepath.FromSlash` before `Clean`.
- `wideRoots` is a package var; the test file's `init` sets it to nil so other tests never scan the real home folder (that made the suite take 17 s). `TestFindByWideWalkWhenNothingIsOpen` covers the new path, hidden-folder skipping, and size mismatch.

#### Caveats
Slow on very large drives (bounded by the 20 s deadline); a transcript deeper than 6 levels, or on a drive/path not scanned in time, still needs the dialog buttons. Windows behaviour is untested on a real machine.
