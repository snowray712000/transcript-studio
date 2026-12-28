# 讓 ai-log 不依賴原專案

2026-12-28 · `ai-log/`、`CLAUDE.md`、`doc/porting-plan.md`

## User request
「原專案的話，你可以想像，我到時候就不會再維護他，甚至拿掉它，所以你的 ai-log 可以要再調整更完整，視為沒有原專案。」

## Decisions & rationale
- 上一版是濃縮改寫，細節要回原專案查 → 改為每篇附**原文全文**（英文，只去識別）。不重新翻譯，避免走樣。
- 一併收進只在原專案的文件：`.vtt` 任務需求書（`261102c`）、新專案 bootstrap prompt（`261101d`，含沒移植的打包工具行為）、原 CLAUDE.md（`261228a`）。
- 新增現行規格 `261228i`。

## Results
取代 `261228h` 的「細節回原專案查」。

## Not done / not verified
沒有搬：Go 原始碼與測試、`tools/`、`dist/`、真實講道樣本（本 repo 公開，改用合成樣本）。真實語料在語音辨識流程的資料夾，不屬於原專案。
