# 為人工校對調整辨識 prompt

2026-11-02 · 改的是兄弟專案「語音辨識」的 prompt，本工具程式沒動 · 原編號 `1102f`（原文附於下方）

## User request
從校對者角度，馬可福音的 AI 初稿 prompt 要不要改？

## 量測（雅各書 34 篇，初稿對定稿）
- 2424 段、764 段有標記、共 997 個標記；**約 84% 的標記段落校對者只拿掉標記、沒改字**。
- 標記越長越常真的有錯：1–2 字 5%、3–5 字 9%、6–10 字 16%、11 字以上 24%。短語氣詞標記幾乎全是雜訊。
- 沒標記卻被改的只有 9 段 → **覆蓋率沒問題，問題是精確度**。
- 只有 55/997 用 `／` 候選；檔尾表格 1399 列與行內重複。
- 注意：兩卷用的辨識引擎不同，馬可的實際比率要等第一篇校完才知道。

## Decisions & rationale
- 兩引擎一致的虛詞不標；標最小可疑範圍；用 `／` 且最佳猜測在前；單一引擎聽到的插入保留成標記而非丟掉；會眾回應／口誤要標。
- 抓到的經文專名用和合本寫法不標。
- 檔尾表格不再重複行內標記，只列行內放不下的（長空白、段落級疑慮、引擎分歧等），或「無」。
- 「拿掉標記沒改字」是校對成本，不是初稿錯誤率。

## 改寫到 Rust 之後
不受影響：工具對 `[疑似：…]`、`／`、檔尾表格的處理相同。

## Not done / not verified
新 prompt 還沒跑過；第一篇校完後要重做統計。

---

## 原始紀錄（全文）

以下是 sermon-proof 當時的紀錄全文（英文），只做了去識別。裡面的路徑、指令、套件是 Go 版的；現在的對應與差異看上面「改寫到 Rust 之後」、`261228i`（現行規格）。`<語料>` = 放 mp3 與逐字稿的資料夾。

### Tune the N41 transcription prompt for human proofreading

- Date: 2026-11-02
- Project: sermon-proof
- Type: investigation
- Related logs: 1026a_transcript_format_survey_and_design.md, 1101b_pick_one_candidate_on_suspect_release.md, 1101c_edit_candidate_text_before_release.md
- Cross-project: `<語料>/N41_馬可福音/_prompt_period_using_mac_m1.md` (edited); `../語音辨識/AGENTS.md` (unchanged, still requires a checklist); `../語音辨識/transcription-reference/speakers/<講員>.md` (2026-11-02 diff summary, unchanged)
- Commit: uncommitted (no change inside this repo)

#### Goal / why
The maintainer asked, from the proofreader's side, whether the AI-draft prompt for Mark (N41) should be improved. The answer was backed by measuring how the 34 hand-proofed James (N59) sermons differ from their machine drafts.

#### Starting state
The prompt said only "mark uncertain places with `[疑似：…]`", with no threshold, and required a section "二、待人工確認清單" that listed every uncertain item.

#### Measurements (N59, `X-ver1.orig.md` vs `X-ver1.md`, first candidate taken for `／`)
- 2424 segments, 764 with markers, 997 markers total. 645 of the 764 marker segments (~84%) were only un-marked by the proofreader, text unchanged; 119 segments changed (146 edits).
- Marker length vs. first candidate absent from the final text: 1–2 chars 332 markers / 5%; 3–5 chars 373 / 9%; 6–10 chars 225 / 16%; 11+ chars 67 / 24%. Short particle markers (好, 呢, 了, 吧, 這個) were nearly all noise.
- Unflagged segments changed by the proofreader: only 9 (13 edits), so coverage is fine; precision is the problem. One was a proper-name spelling (某專名的同音異字).
- Only 55 of 997 markers used `／` candidates, although the UI offers one button per candidate.
- The trailing checklist table had 1399 rows, duplicating the inline markers. The tool ignores the table and it is never updated after proofreading.
- Caveat: N59 drafts came from faster-whisper beam 5; N41 uses mlx greedy, so the real rates for N41 are unknown until the first N41 file is proofed (rerun the same comparison then).

#### What changed (behavior level)
Edits to the N41 prompt only:
1. Step 7: marking rules — do not mark function words/fillers on which both engines agree; mark the smallest suspect span; use `／` with the best guess first; a filler/insertion heard by only one engine goes into the text as `[疑似：詞，t]` instead of being dropped; possible congregation responses or slips of the tongue are marked, not silently attributed to the speaker.
2. Step 6: proper nouns present in the fetched FHL (和合本) text use the 和合本 spelling without a marker; others get a marker.
3. Step 10: section 二 must not repeat inline markers; it lists only what inline markers cannot carry (long gaps, tail artifacts, clause/paragraph-level doubt, engine disagreements, congregation/slip candidates, excluded content), or "無".

#### Design and decisions
- The AGENTS.md rule "附人工確認清單" is kept (the section still exists); only its content is narrowed. Changing that rule is left to the maintainer.
- The N59 prompt and `../語音辨識/` rules were not touched.

#### Gotchas
- Do not treat "marker removed unchanged" as a proofreader error rate; it is the cost of review, not a quality signal for the draft.
- The tool treats `[疑似：…]` text after `／` as separate candidates and the section 二 table as opaque raw text (see 1026a).

#### Verification
Prompt edits were checked by re-reading the diff only; no AI run was made with the new prompt yet.

#### Open issues / next steps
After the first N41 draft is proofed, rerun the marker statistics and adjust the thresholds. Consider copying the same rules into other books' prompts.
