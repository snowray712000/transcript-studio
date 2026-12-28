# 多個候選字的存疑標記：一鍵選一個

2026-11-01 · sermon-proof `web/app.js`、`style.css` · 改寫自原 log `1101b`

## User request
標記常有全形斜線分隔的候選（例：`[疑似：時間／事件，00:12.000]`），按「解除」會整串放回去，還得手動刪。

## Decisions & rationale
- 只用全形 `／` 分隔（半形 `/` 不算）；兩個以上時每個候選一顆按鈕，按下只留那個。
- 「解除」保留原行為（全部放回），給想全留的情況。
- 「已確認」**不自動勾**（專案原則）。

## Results（原版）
瀏覽器實測：選候選後清單減一、顯示未存 1 段。

## 改寫到 Rust 之後
行為原樣移到 `web/src/suspects.ts`；格式與 regex 沒變（regex 在 `web/src/vttview.ts`）。

## Not done / not verified
原版未測三個以上候選在窄視窗、純鍵盤操作。
