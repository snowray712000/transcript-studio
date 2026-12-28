# 右側列出同資料夾逐字稿，點一下切換

2026-11-02 · sermon-proof 1.5.0 · 改寫自原 log `1102d`

## User request
一個資料夾有幾十篇，每換一篇都要拖或按「開啟」很煩。

## Decisions & rationale
- 只列逐字稿（音檔由配對推得）；自然排序；少於 2 個就不顯示；標「無音檔」「已存過」。
- **客戶端不傳路徑**：只收單純檔名，接到目前檔案的資料夾；排除資料夾、`.` 開頭（外接碟的 `._X.md`）、`.orig.*`。
- 另開 GET 端點（state 每次存檔都會回，不塞清單）。不逐檔讀勾選進度。
- 切換前先 `savePos(); audio.pause()`，否則播放位置會記到新檔名下（當時注意到「開啟」有同樣的潛在問題，沒動）。

## Results（原版）
`TestSessionSiblings` 與手動點選通過。

## 改寫到 Rust 之後
`GET /api/siblings`、`POST /api/open-sibling` 行為相同（`web/src/transcript.ts`）；遠端登入後也能用，是沒有畫面的主機換檔的方式。「開啟」按鈕也改成先存播放位置再暫停，上述潛在問題消失。

## Not done / not verified
上一篇／下一篇快捷鍵、清單顯示校對進度：沒做。
