# 新舊對照、文件、端到端測試（階段 7）

2026-12-28 · `README.md`、`doc/Versions.md`（0.1.0）、`doc/porting-plan.md`、`script/e2e-update.sh`

## User request
「執行第 7 步，然後停止：對照驗證、README、Versions.md、e2e」

## Decisions & rationale
- 兩版伺服器各拿一份語料副本做相同 HTTP 操作比較，而不只比函式。
- e2e 原本只能 Linux；macOS 上 `XDG_*` 無效會寫到真的設定 → macOS 改隔離 `HOME`，並去掉 GNU 專用寫法。
- e2e 加查：遠端 401／403、更新重啟後開回原逐字稿。

## Results
34 篇（2,424 段）無差異（正規化暫存路徑；無 meta 時 Go 回 `null`、Rust 回 `[]`）。79 測試、語料 round-trip（124 md；69 md + 68 vtt）、安裝測試、e2e 52 項全過，真實設定未被改。
踩雷：語料測試只讀一層資料夾。

## Not done / not verified
改過的 e2e 腳本未在 Linux 重跑；`--start` 沒測。
