# 移植找檔、選檔視窗、拖曳開檔（階段 6）

2026-12-28 · `src/locate/`、`src/filedlg.rs`、`src/api.rs`、`web/src/drop.ts`

## User request
「執行第 6 步，然後停止：locate + filedlg + 拖曳；macOS 實機拖曳」

## Decisions & rationale
- `pick-md`、`pick-audio`、`open-dropped` 為 `LocalOnly`；遠端頁面不顯示按鈕。
- locate 移植 `261101a` 的最終版。
- 實測發現兩個問題並修：`mdfind -name` 找不到有標題標籤的 mp3（改查 `kMDItemFSName`）；WebKit 的修改時間只到秒。

## Results
79 測試。真實檔案 + Spotlight，瀏覽器**模擬**拖放在 Chromium、WebKit 全過（約 0.2 秒找到）。

## Not done / not verified
「macOS 實機拖曳」**沒做到**：沒有操作桌面的工具。Finder 拖曳與系統選檔視窗待人工測（`~/transcript-studio-dragtest` 有副本）。Spotlight 沒收錄時會掃家目錄，macOS 可能跳授權詢問。
