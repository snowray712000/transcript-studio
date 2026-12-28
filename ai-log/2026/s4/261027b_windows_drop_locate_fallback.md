# Windows 拖曳找不到檔案：加上全機走訪

2026-10-27 · sermon-proof `internal/locate` · 改寫自原 log `1027b`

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
