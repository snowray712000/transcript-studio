# 移植核心：transcript、audio、vttexport（階段 0–3）

2026-12-28 · `src/transcript/`、`src/audio/`、`src/vttexport.rs`、`testdata/`、`.gitattributes`

## User request
「開始做」「執行第 2 步（audio：輸出與 Go 版逐位元組相同）」「第 3 步（對語料副本匯出與 Go 版相同）」。

## Decisions & rationale
- 照搬 Go 的 `Document`／`Block` 結構；regex 一律 `[0-9]`；自己切行。
- 非 UTF-8 拒絕開啟（原版照讀，編輯可能寫壞）。
- Range 自己實作（單段、後綴、416、`If-Modified-Since`）；多段回整檔。
- `.gitattributes` 讓 `testdata/` 不做換行轉換。

## Results
- transcript：44 測試；與 Go 版對 272 個 `.md`／`.vtt`（17,263 段）解析、改寫、VTT、配對無差異；語料 round-trip 全過。
- audio：160 個真實 mp3 + 10 合成、1,530 個 Range 回應與 Go 比對，只差「空檔 + 後綴 Range」（Go 回不合法的 `bytes 0--1/0`）。
- vttexport：190 個檔副本、兩種 status，輸出與訊息相同。
- audio 的「逐位元組相同」後來因修 WebKit 而改變（`261228g`）。

## Not done / not verified
Windows 上 rename 覆蓋與檔案被占用的行為未實測。
