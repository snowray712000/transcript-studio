# 統一逐字稿檔名（`-manual` → `.orig.md` 慣例）

2026-11-02 · 只動語料資料夾，沒改程式 · 改寫自原 log `1102a`

## User request
一卷書全部校完，但兩套命名互相矛盾：用工具校的是 `-ver1.orig.md`（初稿）／`-ver1.md`（定稿）；工具出現前手校的 8 篇是 `-ver1.md`（初稿）／`-ver1-manual.md`（定稿）——同一個檔名意思相反。

## Decisions & rationale
- 以工具慣例為準（程式已寫死 `.orig.md`，不用改碼）。否決：反過來把 26 篇改成 `-manual`（破壞備份邏輯）。
- 只改名不改內容。命名契約：`X.mp3`、`X-ver1.orig.md`（機器初稿，不編輯）、`X-ver1.md`（最新定稿；流程重跑才會有 ver2）。

## Results
16 次改名，前後 SHA-256 相同；34 定稿 + 34 初稿 + 34 mp3。

## 改寫到 Rust 之後
契約不變，`src/transcript/pair.rs` 依賴它（仍會去掉 `-manual`，無害）。

## Not done / not verified
檔頭說明過時、四種以上檔頭樣式、粗體／非粗體時間戳混用、LF/CRLF 混用、過時的檔尾表格——都留著。語料資料夾裡辨識流程的舊腳本仍找 `-manual`。
