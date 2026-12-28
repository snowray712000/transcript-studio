# 現行規格（baseline）：不靠任何舊專案就能重建行為

2026-12-28 · 對應 commit `eac5483` 之後的 `src/`、`web/src/` · 這是快照；之後行為有變，寫新的 log，不改這篇。

## User request
原專案 sermon-proof 之後不再維護、可能拿掉，ai-log 要完整到「沒有原專案也看得懂、做得出來」。

## Decisions & rationale
舊紀錄保留當時的思路（含原文全文），但裡面的 API、指令是 Go 版的。這篇只寫**現在**的行為，理由請看括號內的舊紀錄。

## 產品與不可違反的原則
邊聽 mp3 邊人工校對講道逐字稿，直接改回原檔。
- 忠實：不摘要、不潤稿、不自動改字、不自動標記已確認。`……`、`...` 是停頓，不是刪節。
- 未改動就寫出 = 逐位元組相同。`.md` 是唯一來源，`.vtt` 是衍生副本（`261102e`）。
- 語料是使用者原始資料，唯讀。逐字稿由另一個「語音辨識」流程產生（`261026a`、`261102f`）。

## 檔案與命名（`261102a`）
`X.mp3`、`X-ver1.orig.md`（機器初稿）、`X-ver1.md`（定稿）。
- 備份：`X.md` → `X.orig.md`（`.vtt` 同理），只建一次。`.orig.*` 拒絕開啟、不列在清單。
- 勾選：`X.md` → `X.review.json`；`X.vtt` → `X.vtt.review.json`。內容 `{"segments":{"<startMs>":true},"suspects":{"<標記ms>":true}}`，pretty JSON + 換行，key 依字串排序。
- 配對音檔：去副檔名找 `.mp3`/`.MP3`；找不到依序去掉尾端 `.orig`、`-manual`、`-verN` 再試。

## `.md` 解析（`src/transcript/doc.rs`，`261026b`）
- 切行只認 `\n`／`\r\n`，保留行尾；單獨 `\r` 不算。
- 段落行：`^((?:\*\*)?\[([0-9]{1,3}(?::[0-9]{1,3}){1,2}\.[0-9]{3})\](?:\*\*)?)([ \t\x{3000}]*)(.*)$`。
- 續行：非空白、不是段落行、trim 後不以 `#` `|` `>` `- ` `* ` 或三個反引號開頭。
- 其他全部是原樣區塊。改過的段落 = 前綴 + 分隔（原本空且內文非空時補一個空格）+ 內文 + 行尾。
- 新內文換行正規化成主要行尾（超過半數是 CRLF 才算 CRLF）。一批修改有一個不合法就全部不套用。
- 只收 UTF-8。regex 不用 `\d`。

## `.vtt`（`vttdoc.rs`，`261102c`）
- 第一行（可帶 BOM）是 `WEBVTT`，否則拒絕。第一個 cue 之前的第一個 NOTE 區塊給 meta（以 `": "` 切）。
- 空行分區塊；時間行 `((?:\d{2,}:)?\d{2}:\d{2}\.\d{3}) --> 同` 在第 1 行，或第 2 行（第 1 行是 id 且不含 `-->`）才是 cue；payload 含 `-->` 整塊當原文。
- 顯示時解 `&amp; &lt; &gt;`，寫回改過的 cue 時跳脫。重新跳脫還原不了原文的 cue 唯讀。改後內文不可含空行。

## 存檔（`save.rs`）
磁碟 sha256 必須等於載入時的（否則 409 `conflict`）→ `create_new` 寫 `.orig`（失敗就移除半成品並中止）→ 同資料夾暫存檔、保留權限、fsync、rename。沒有實質修改不寫。

## 匯出 `.vtt`（`vttexport.rs`、`vtt.rs`，`261102b`、`261102e`）
- 一段一個 cue `sNNN`；結束 = 下一段開始，最後一段 = 音檔長度（不大於開始則 +1000 ms）。LF 換行。
- NOTE 順序：book、passage、speaker（這三項只有檔名符合 `N<卷>_<章>_<節>_<章>_<節>-verN[.orig].md` 時）、audio、duration、version、status（`.orig.md` 一律 `machine-draft`，定稿另寫 `draft:`）、timing、notation、converted-from。
- 書名取自資料夾 `<代碼>_<書名>`（代碼要與檔名一致），講員取自再上一層資料夾名。
- 寫出前解析回來逐段比對。網頁：目標不同須 `overwrite`（否則 409 `exists`）；磁碟 `.md` 必須與載入時相同。
- CLI：`export-vtt 檔案或資料夾... -o DIR [--status proofread] [--force]`；資料夾只取符合命名的 `.md`；沒 `--force` 既有檔 SKIP；有失敗則結束碼 1。

## 音檔（`src/audio/`，`261026c`、`261228g`）
- 無 Xing/Info/VBRI 且 ≥100 frame 的 MP3（≤512 MB）：送出「合成標頭 frame + 音訊 frame」，磁碟不動。
- 標記一律 `Xing`；99% 以上 frame 位元率相同 → flags 3（frames、bytes），否則 flags 7（加 100 格 TOC）。
- Range：單段、後綴、416（`bytes */size`）、`If-Modified-Since`、`If-Range`；多段回整檔。`Sec-Fetch-Site` 不是 `same-origin`/`none` 回 403。

## API（`src/api.rs`、`src/session.rs`）
權限：逐字稿讀寫與音檔要本機或已登入；選檔／拖曳只限本機；寫入要 `X-Transcript-Studio-Requested: 1`（Bearer 除外）。全部連線共用一個開啟中的檔案。
- `GET /api/state`：`{open, mdPath, mdName, audioPath, audioName, hasAudio, hasOrig, hash, eol, format, meta:[{Key,Value}], segments:[{id,startMs,time,body,endMs?,readOnly?}], review}`
- `GET /api/siblings`：`[{name,hasAudio,hasOrig,current}]`；`POST /api/open-sibling {name}`（只收單純檔名，非 `.` 開頭、非 `.orig`）。
- `POST /api/save {baseHash, edits:[{id,text}]}`（上限 32 MB）回 state；`POST /api/reload`；`PUT /api/review`（4 MB）回 `{ok:true}`。
- `POST /api/export-vtt {status, overwrite}`：`{name,path,cues,replaced,unchanged}`。
- `POST /api/pick-md`、`/api/pick-audio`（取消回 `{cancelled:true}`）；`POST /api/open-dropped {files:[{name,size,mtimeMs}], uris}`。
- 錯誤 `{error, code?}`。登入、更新等端點見 `README.md`。

## 找回拖曳的檔案（`src/locate/`，`261026d`～`261101a`、`261228e`）
順序、有結果即停：`file://` URI → Spotlight `kMDItemFSName`（5 秒）→ 開著檔案的資料夾與上層（深度 3）→ 最近資料夾（20 個，`recent-dirs.json`）→ 家目錄（Windows 加各磁碟）平行走訪（深度 12、每根 15 秒、略過系統資料夾）。大小相同且 mtime 差 ≤1 ms（回報整秒時比到秒）；多個相同 → 報錯。

## 前端（`web/src/`，`261101b`、`261101c`、`261228d`）
- 存疑標記只在前端解析：`\[疑似[：:]([\s\S]*?)[，,](\d+(?::\d{1,3}){1,2}\.\d{3})\]`；`／` 分隔多候選；候選可改字再「解除」。
- 跳轉提前 0.5 秒（可選 0/0.5/1/2），播到段落開始前固定停在該段。速度 0.75–2。
- localStorage：`draft:<path>`（帶 hash，相同才詢問還原）、`pos:<path>`、`speed`、`lead`。
- 存檔只清掉「與送出時相同」的修改；401 保留修改、登入後再存。
- 快捷鍵列表在 `web/index.html`；輸入法組字中、有對話框時不處理。

## 命令列
`transcript-studio [檔.md|.vtt [音檔]] [--no-open]`；其餘（`--host`、`trust`、`update`、`--start`）見 `README.md`。

## 版本沿革
sermon-proof 0.1.0（10-26）→ 1.1.1（多候選）→ 1.3.1（候選可改）→ 1.4.0（`.vtt`、匯出）→ 1.5.0（同資料夾清單，最後一版）→ transcript-studio 0.1.0（未發佈）。

## Results
行為曾與 sermon-proof 1.5.0 對照（`261228b`、`261228f`）；之後只改了 mp3 標頭（`261228g`）。

## Not done / not verified
Finder 實機拖曳、系統選檔視窗人工操作、Safari 本體、Windows、Linux 選檔視窗、`--start`。沒做：網頁檔案瀏覽器（遠端主機開任意檔）、切段併段、純網頁版、存檔自動匯出。Go 版的原始碼與打包工具不在本 repo；npm 套件 `@fhlnet/sermon-proof` 若曾發佈，無法再從這裡更新。
