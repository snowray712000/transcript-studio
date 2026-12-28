# 深層資料夾仍找不到：加深並平行走訪

2026-10-28 · sermon-proof `internal/locate` · 改寫自原 log `1028a`

## User request
`261027b` 之後在真的 Windows 上仍失敗；使用者指出檔案所在的資料夾。

## Decisions & rationale
- 根因：那個資料夾在磁碟根下 **7 層**，深度上限只有 6，從沒走到。用真實檔案寫一次性測試重現。
- 深度 6 → 12。深了以後依序走要 10–33 秒 → 每個根一個執行緒、各自 15 秒時限（大的 C: 不會吃掉 D: 的時間），第一個命中就叫停其他的（約 5–6 秒）。
- 接受的代價：不同磁碟上的相同副本偵測不到（下一步 `261101a` 改回來）。
- 當時否決、留作後續：記住最近開過的資料夾。

## Results（原版）
使用者確認實機拖曳可用。`TestSaveBackupAtomicAndConflict` 在 Windows 因檢查 Unix 權限位元而失敗（原本就有，未修）。

## 改寫到 Rust 之後
深度 12、每根 15 秒照搬，用 `std::thread::scope`。任何深度上限都要大於實際資料的層數。

## Not done / not verified
改寫後未在 Windows 實機測；上面那個 Go 測試不存在於 Rust 版，Windows 上的權限行為未確認。
