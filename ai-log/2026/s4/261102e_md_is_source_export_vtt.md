# `.md` 是唯一來源；`.vtt` 是匯出的副本

2026-11-02 · sermon-proof `internal/vttexport`、UI「匯出 .vtt」 · 改寫自原 log `1102e`

## User request
辨識流程照舊產 `.md`、人工校對照舊在 `.md`，只要能轉出 `.vtt`；`.vtt` 不必能用工具改。避免兩個事實來源。

## Decisions & rationale
- 否決「改以 `.vtt` 為唯一格式」：一版一檔、流程文件要改、AI 手寫合法 VTT 易錯、狀態沒處放。
- 轉換抽成共用模組；工具加 `-force`（內容相同回 `same`）。
- 按鈕只在開 `.md` 時出現；`status` 用 prompt 讓**使用者宣告**；有未存修改先要求存檔；磁碟 `.md` 必須和載入時相同；目標已存在且不同要確認才覆蓋；`.orig.md` 一律 `machine-draft`。
- 不備份被取代的 `.vtt`（可重產）；`.md` 永遠不寫。
- 匯出不帶勾選紀錄；之後改 `.md` 不會自動重匯（刻意）。

## Results（原版）
68 個輸出與前版逐位元組相同。重構時抓到 `X.md` 與 `X.orig.md` 輸出撞名的 bug。

## 改寫到 Rust 之後
`src/vttexport.rs`、`POST /api/export-vtt`、`transcript-studio export-vtt -o 資料夾 [--status] [--force]`（不再需要另外的工具）。「`.md` 唯一來源」寫進本專案 `CLAUDE.md`。

## Not done / not verified
存檔時自動匯出：未決定。
