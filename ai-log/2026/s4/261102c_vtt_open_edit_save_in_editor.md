# 編輯器直接開／改／存 `.vtt`

2026-11-02 · sermon-proof 1.3.1 → 1.4.0 · 改寫自原 log `1102c`

## User request
`.vtt` 也要有同樣的校對體驗：逐位元組 round-trip、同樣的存檔保護；`.md` 照舊。之後純網頁（沒有後端）和 AI 也要用，所以格式邏輯集中一處、新前端邏輯不依賴 `/api/*`。

## Decisions & rationale
- **一個 `Document`、兩個解析器**（否決另立 vtt 型別）：只有「改過的 cue」的輸出分支不同；沒改的輸出原始位元組。
- 第一行（可帶 BOM）必須是 `WEBVTT`。NOTE、STYLE、REGION、格式錯的時間行、payload 含 `-->` 的區塊 → 全當原文保留。cue id 不假設是數字；只有空白的行不算空行。
- payload 有原始標籤或未跳脫字元（`<v Bob>`、`&nbsp;`）時，重新跳脫會弄壞 → **唯讀**（顯示、不給改）。
- 改後內文含空行會讓 cue 被切開 → 存檔拒絕並指出是哪個時間。
- `review.json` 會撞名（`X.md` 和 `X.vtt`），且兩檔可能分岔 → `.vtt` 用 `X.vtt.review.json`。
- 不改 NOTE、status、時間。
- 前端純函式抽到 `vttview.js`（時間解析、二分搜尋、meta、疑似標記），靜態頁可直接載入。

## Results（原版）
testdata + 4000 組隨機混合 + 69 `.md`／68 `.vtt` 真實檔 round-trip 全同；瀏覽器實測改 cue、存檔、解除、409。

## 踩雷
`.orig.vtt` 開檔時拒絕；語料裡的 `X.orig.vtt` 是機器初稿，所以第一次存 `X.vtt` 不會另做備份（和 `.md` 一樣）。

## 後續
同日維護者決定 `.md` 才是唯一來源（`261102e`）；本功能保留但不宣傳。

## 改寫到 Rust 之後
`src/transcript/vttdoc.rs`（`parse_vtt_doc`）、`parse_by_name`。`vttview.js` 變成 TS 模組 `web/src/vttview.ts`：仍是純函式，但**靜態頁不能再直接 `<script>` 載入**，要先建置。

## Not done / not verified
貼上多行文字要到存檔才擋；沒有 JS 自動測試。
