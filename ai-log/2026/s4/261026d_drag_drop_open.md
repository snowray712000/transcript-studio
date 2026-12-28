# 拖曳開檔：瀏覽器不給路徑，由伺服器找回來

2026-10-26 · sermon-proof `internal/locate`、`/api/open-dropped`、`web/` · 改寫自原 log `1026d`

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
