# 多個候選字的存疑標記：一鍵選一個

2026-11-01 · sermon-proof `web/app.js`、`style.css` · 原編號 `1101b`（原文附於下方）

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

---

## 原始紀錄（全文）

以下是 sermon-proof 當時的紀錄全文（英文），只做了去識別。裡面的路徑、指令、套件是 Go 版的；現在的對應與差異看上面「改寫到 Rust 之後」、`261228i`（現行規格）。`<語料>` = 放 mp3 與逐字稿的資料夾。

### Pick one candidate when releasing a multi-option suspect marker

Date: 2026-11-01 · Type: feature · Files: `web/app.js`, `web/style.css`

#### Problem
Markers can carry several candidate wordings separated by a full-width slash, e.g. `[疑似：時間／事件，00:33.580]`. The 解除 button replaced the marker with the whole inner text (`時間／事件`), so the user then had to edit the segment by hand to delete the unwanted candidate.

#### Behavior
- Frontend only. No Go / format change; the marker regex (`SUSPECT_RE`) is untouched.
- `optionsOf(word)` splits the marker's inner text on `／` (U+FF0F only; ASCII `/` is not treated as a separator) and drops empty pieces.
- In the right-hand suspect list, when a marker has 2+ options, a row of small buttons (`.opts`, one per candidate) is added under the item (grid columns 2–3). Clicking one calls `removeSuspect(s, option)`, which replaces the whole `[疑似：…，時間]` with exactly that candidate.
- The existing 解除 button is kept and still substitutes the full text (all candidates), for the case where the user wants to keep everything; its tooltip says so when there are several options.
- `removeSuspect(s, replacement = s.text)`: same edit path as before (`setText`, refresh open textarea, `renderBody`, `refreshAll`), so the segment becomes "edited" and still needs 存檔. The "已確認" checkbox is NOT auto-ticked (project rule: never auto-confirm).
- CSS: `#suspects .opts` (flex wrap, grid-column 2 / 4) and `#suspects .opt` (font 14px).

#### Verification
Served a copy of `testdata/N59_1_12_1_13-ver1.md` from the scratchpad, clicked a candidate via the page: marker `時間／事件` disappeared from the list, dirty indicator showed `● 未存 1 段`. `go build` and `go test ./...` pass (no transcript code changed). Not checked: candidate buttons for 3+ options on a narrow window, keyboard-only use.
