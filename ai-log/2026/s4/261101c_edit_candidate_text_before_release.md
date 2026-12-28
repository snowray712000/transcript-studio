# 在右側清單直接改候選字再解除

2026-11-01 · sermon-proof `web/app.js` · 原編號 `1101c`（原文附於下方）

## User request
候選都不對時，原本要先解除、再到左側找那段手改；想直接在右邊改好再放回。

## Decisions & rationale
- 候選文字改成輸入框（預填整串）；「解除」或 Enter（組字中忽略）放回框內文字。
- 清單每次重畫會洗掉打到一半的字 → 以存疑時間（ms）為 key 存草稿（只在記憶體），解除時刪、換檔時清。
- 輸入框的 click 不往外傳，避免跳音檔。
- 候選按鈕行為不變（忽略輸入框）。

## Results（原版）
瀏覽器實測：改字 → 切換篩選仍在 → 解除，清單 85 → 84。

## 改寫到 Rust 之後
`web/src/suspects.ts` 的 `drafts`。第 5 階段實測過「改字後解除」（`261228d`）。

## Not done / not verified
輸入法組字 + Enter 在真實瀏覽器未測。

---

## 原始紀錄（全文）

以下是 sermon-proof 當時的紀錄全文（英文），只做了去識別。裡面的路徑、指令、套件是 Go 版的；現在的對應與差異看上面「改寫到 Rust 之後」、`261228i`（現行規格）。`<語料>` = 放 mp3 與逐字稿的資料夾。

### Edit the candidate wording in the side list before releasing a suspect marker

Date: 2026-11-01 · Type: feature · Files: `web/app.js`, `web/style.css`

#### Problem
When none of the recognizer's candidates in a `[疑似：詞，mm:ss.mmm]` marker was right, the user had to 解除 first (marker becomes plain text in the segment on the left) and then scroll to that segment and fix the wording by hand. They wanted to correct the candidate text directly in the right-hand list, then release.

#### Behavior
- Frontend only; no Go / format change. `SUSPECT_RE` untouched.
- In each right-hand suspect item, the candidate text is now an `<input type="text" class="word">` prefilled with the marker's inner text (e.g. `時間／事件`, all candidates). The user edits it freely (delete a candidate, type a new word, empty it).
- 解除 button and Enter inside the field (ignored while IME `isComposing`) call `removeSuspect(s, word.value)`, replacing the whole `[疑似：…，時間]` with the field's text. Same edit path as before (`setText` → segment becomes edited, needs 存檔; 已確認 is NOT auto-ticked).
- The per-candidate buttons from 1101b are unchanged (click = replace immediately with that candidate, ignoring the field).
- Drafts: `renderSuspects()` rebuilds the list on every `refreshAll()` (e.g. ticking another checkbox), which would wipe typed text. `suspectDrafts` (Map keyed by suspect `ms`, same key as `review.suspects`) stores the field's value on `input`; render prefills from it; `removeSuspect` deletes the entry and `adopt()` clears the map when a file is opened. The draft is in memory only (not persisted).
- Field `click` stops propagation so it does not jump the audio; the global shortcut handler already ignores `INPUT` targets, so typing does not trigger space/arrow shortcuts.
- CSS: `#suspects .st {min-width:0}`, `#suspects .word` full width, inherited font, 15px.

#### Verification
Served a scratchpad copy of `testdata/N59_1_12_1_13-ver1.md`; via the page changed a two-candidate field to `時間`, toggled the 只顯示未確認 filter (re-render kept the typed value), clicked 解除: list went 85 → 84, dirty indicator `● 未存 1 段`, segment text contained the new wording. `go test ./...` passes. Not checked: IME composition + Enter in a real browser, narrow window layout.
