# 統一逐字稿檔名（`-manual` → `.orig.md` 慣例）

2026-11-02 · 只動語料資料夾，沒改程式 · 原編號 `1102a`（原文附於下方）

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

---

## 原始紀錄（全文）

以下是 sermon-proof 當時的紀錄全文（英文），只做了去識別。裡面的路徑、指令、套件是 Go 版的；現在的對應與差異看上面「改寫到 Rust 之後」、`261228i`（現行規格）。`<語料>` = 放 mp3 與逐字稿的資料夾。

### Unify N59 transcript file naming (-manual -> .orig.md convention)

- Date: 2026-11-02
- Project: sermon-proof
- Type: config
- Related logs: 1026a_transcript_format_survey_and_design.md, 1026b_initial_implementation.md
- Cross-project: `../語音辨識/AGENTS.md` (naming bullet rewritten); data folder `<語料>/N59_雅各書/`
- Commit: uncommitted (no code in this repo changed)

#### Goal / why
The maintainer finished proofreading all 34 N59 sermons, but the files followed two opposite naming schemes. Before any further work (planned: a canonical subtitle-like intermediate format, front end that shows it next to the mp3, feeding it to AI as context) the names had to be made uniform.

#### Starting state
- 26 sermons proofread with this tool: `X-ver1.orig.md` = machine draft (backup made by the tool on first save), `X-ver1.md` = proofread latest.
- 8 sermons proofread by hand before the tool existed (`1_1`, `5_7`, `5_10`, `5_12`, `5_13`, `5_15`, `5_17`, `5_19`): `X-ver1.md` = machine draft, `X-ver1-manual.md` = proofread. Same name meant opposite things.
- Every pair has the same segment count. In the 26 tool-proofed files no inline `[疑似：…]` marker remains (a few files only show them inside the stale trailing table).

#### What changed (behavior level)
For each of the 8 hand-proofed sermons: `X-ver1.md` -> `X-ver1.orig.md`, then `X-ver1-manual.md` -> `X-ver1.md` (`mv -n`, 16 renames, no content change). Result: 34 `X-ver1.md` (latest) + 34 `X-ver1.orig.md` (machine draft) + 34 mp3 + one non-transcript `_prompt_period_using_mac_m1.md`. SHA-256 of all 16 files compared before/after: identical.

#### Design and decisions
- Chose the tool's existing convention as the target because `internal/transcript/save.go` (`OrigPath`) and `pair.go` (`IsOrigName`) already hardcode `.orig.md`; no code change needed. `pair.go` still strips `-manual`, harmless.
- Direction rejected: renaming the 26 to `-manual` (would break the tool's backup logic).
- `../語音辨識/AGENTS.md`: the old `*-manual.md` bullet replaced by a naming bullet (dated 2026-11-02) plus a note that `.transcription_work/` scripts and reference JSONs still say `-manual` as historical records.

#### Key files / types / functions
`internal/transcript/save.go` `OrigPath`; `internal/transcript/pair.go` `IsOrigName`, suffix-stripping loop.

#### Contracts and algorithms
Naming contract for a sermon base name `N59_a_b_c_d`: `.mp3`, `-ver1.orig.md` (machine draft, never edited), `-ver1.md` (latest proofread; becomes `-ver2…` only if the pipeline reruns).

#### Gotchas
- `../語音辨識/.transcription_work/` scripts (`select_*.py`, `build_manual_references.py`) glob `N59_*-ver1-manual.md` and `*manual.md`; they now match nothing. Their outputs (JSON with `manual_file`, `manual_sha256`) still have valid hashes because content did not change, but paths mention the old names. Update the scripts before re-running them.
- Stale `## 二、待人工確認清單` tables remain in all 26 tool-proofed `-ver1.md`; the 8 formerly manual ones have none.

#### Verification
Hash comparison of the 16 renamed files before/after = identical; `ls` shows 34/34/34 and zero `*manual*`. No tests run (no code changed).

#### Open issues / next steps (not done, to discuss)
Remaining inconsistencies: header disclaimer still says "AI 初稿，尚未逐段人工聽校" in proofread files; 4+ header styles; 19 files bold timestamps vs plain; 8 LF vs CRLF; stray `## N59_5_12_5_12` heading in the former `5_12` manual; stale table. Then design the canonical intermediate format (subtitle-like) for the front end and AI context.
