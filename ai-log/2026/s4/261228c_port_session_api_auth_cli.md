# 移植 session、API、權限、命令列（階段 4）

2026-12-28 · `src/session.rs`、`src/api.rs`、`src/main.rs`、`src/error.rs`、`src/update.rs`、`start.sh`

## User request
「執行第 4 步，然後停止：session + API + 權限 + CLI 參數；遠端未登入一律 401」

## Decisions & rationale
- 逐字稿讀寫與音檔都要 `Level::Admin`；原版的 token 與 Host/Origin 檢查移除。音檔另擋跨站請求（`Sec-Fetch-Site`）。
- `ApiError` 加 `code`（`conflict`／`exists`）給前端分流；錯誤一律 `{ "error": ... }`。
- 命令列帶檔名；`--no-open`；`start.sh` 帶 `--no-open`。
- 線上更新重啟用環境變數 `TRANSCRIPT_STUDIO_OPEN` 帶回開著的檔案。
- 所有連線共用同一個開啟中的檔案，靠 hash 409 防互相覆蓋。

## Results
66 測試。實機：區網 IP 未登入 8 個端點全 401（同一台機器，不是另一台裝置）、偽造 Host 401、Bearer 200、Range 206、舊 hash 存檔 409、`.orig` 與原檔相同。
過程中第一次遠端測試因 zsh 不分詞而印 000，是測試腳本的錯，改用 bash 重跑。

## Not done / not verified
`--start` 實跑（沒有 tmux）。更新後重開當時未驗證，`261228f` 補上。
