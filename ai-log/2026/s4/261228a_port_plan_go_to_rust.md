# 移植規畫：sermon-proof（Go）→ transcript-studio（Rust）

2026-12-28 · `doc/porting-plan.md`、`CLAUDE.md`

## User request
「閱讀 sermon-proof 專案，規畫將它移成目前的專案架構 rust 的方式。」之後「開始做」，再逐階段「執行第 N 步，然後停止」。

## Decisions & rationale
- 目標是功能對等，沿用本專案既有的 HTTPS、登入、`--start/--stop`、線上更新、CI 發佈。
- 順序先做 transcript、audio（不依賴網頁，資料安全風險都在這），再 session/API、前端、拖曳。
- 原專案與真實語料唯讀；`testdata/` 只放合成樣本（本 repo 會公開）。
- 原專案的原則（忠實、round-trip、存檔安全、`.md` 唯一來源）先抄進 `CLAUDE.md`。
- **權限**：本專案「一般」級是任何人可讀，逐字稿與音檔不行 → 讀取端點也要 guard。
- 每階段用「和 Go 版對照」當完成條件，不只靠移植過來的單元測試。

## Results
規畫 8 階段（0–7），全部完成，見 `261228b`～`f`。

## Not done / not verified
待決定：沒有畫面的主機要不要做網頁檔案瀏覽器（建議限定 `--root`）；npm 發佈要不要延續（建議不要）。
