# 移植規畫：sermon-proof（Go）→ transcript-studio（Rust）

來源：原專案 sermon-proof（v1.5.0，`go test ./...` 於 2026-12-28 通過）。
來源專案全程**唯讀**；它的 `ai-log/index.md`、`ai-log/2026/s4/1102f_*`、`prompt-vtt-support.md` 目前尚未 commit。

## 1. 目標與範圍

功能對等：開啟 `.md` / `.vtt` 逐字稿、邊聽邊校、存疑清單、安全寫回、匯出 `.vtt`、拖曳開檔、同資料夾切換。
沿用本專案已有的：HTTPS、登入、`--start/--stop`、線上更新、安裝腳本、CI 發佈。

必須保住的原則（來自原專案 CLAUDE.md，移植第一步就抄進本專案的 CLAUDE.md）：

- **忠實**：不摘要、不潤稿、不自動改字、不自動標記已確認。
- **Round-trip**：未改動就寫出，與原檔逐位元組相同（BOM、CRLF/LF 混用、結尾換行）。
- **存檔安全**：首次存檔前建 `X.orig.*`（不覆蓋）；暫存檔 + rename；磁碟 hash 不符回 409。
- `.md` 是唯一來源，`.vtt` 是衍生副本。

## 2. 模組對照

| Go | Rust | 說明 |
|---|---|---|
| `internal/transcript/doc.go`, `vttdoc.go` | `src/transcript/{doc,vttdoc}.rs` | `Document` / `Block` 結構照搬 |
| `pair.go`, `save.go` | `src/transcript/{pair,save}.rs` | sidecar 檔名與 JSON 格式不變 |
| `vtt.go`, `internal/vttexport` | `src/transcript/vtt.rs`, `src/vttexport.rs` | |
| `internal/audio` | `src/audio/{mp3,duration}.rs` + `range.rs` | Range 要自己做 |
| `internal/server/session.go` | `src/session.rs` | `Arc<Mutex<Session>>` |
| `internal/server/server.go` | `src/api.rs`（`router(auth, session)`） | 併入現有 `main.rs` 的 Router |
| `internal/locate` | `src/locate/{mod,recent}.rs` | 在 `spawn_blocking` 執行 |
| `internal/filedlg` | `src/filedlg.rs` | 同樣呼叫 osascript / PowerShell / zenity |
| `tools/mdtovtt` | 子命令 `transcript-studio export-vtt` | 不再需要另外的工具 |
| `tools/release`, `tools/npmpack` | 不移植 | 由 `.github/workflows/release.yml` 取代（npm 見第 8 節） |
| `internal/version` | `Cargo.toml` | |
| `web/app.js`, `vttview.js` | `web/src/{main,transcript,editor,player,suspects,drop,state,api,shell,vttview}.ts` | 原生 TS，不引入框架 |
| `web/index.html`, `style.css` | `web/index.html`, `web/src/style.css` | 版本／更新／登入按鈕併入上方工具列 |

新增套件：`regex`、`tempfile`、`same-file`（判斷同一檔案）、`percent-encoding`（`file://` URI）。其餘用現有的。

## 3. API 與權限

本專案的「一般」級別是任何人可讀。逐字稿與音檔不該如此，所以**讀取端點也要 guard**。

| 端點 | 級別 | write |
|---|---|---|
| `GET /api/state`, `/api/siblings`, `/api/audio` | Admin | false |
| `POST /api/open-sibling`, `/api/reload`, `/api/save`, `/api/export-vtt` | Admin | true |
| `PUT /api/review` | Admin | true |
| `POST /api/pick-md`, `/api/pick-audio`, `/api/open-dropped` | LocalOnly | true |

- 原本的隨機 token（`X-Token`、`?t=`）與自寫的 Host/Origin 檢查移除：Host 不是 localhost 就不算本機（擋 DNS rebinding），寫入要帶 `X-Transcript-Studio-Requested`（擋 CSRF），`<audio>` 靠本機信任或 session cookie。
- `ApiError` 要加可選的 `code` 欄位（前端靠 `conflict` / `exists` 分流）。
- axum 的 `Json` 解析失敗預設回純文字，要包成 `{ "error": ... }`。
- 預設 body 上限 2 MB，`/api/save` 要放寬到 32 MB。

## 4. 行為會不同、要決定的地方

| 項目 | 原本 | 移植後（建議） |
|---|---|---|
| port | 隨機 | 10021（開發 10020）。副作用是好的：瀏覽器草稿、播放位置重啟後還在 |
| 自動開瀏覽器 | 預設開，`-no-open` 關 | 直接執行時開；`--start` 傳 `--no-open` |
| 命令列 | `sermon-proof [檔.md [音.mp3]]` | `transcript-studio [檔.md [音.mp3]]`，與子命令並存 |
| 非 UTF-8 檔 | 照讀（畫面亂碼，編輯該段可能寫壞） | 拒絕開啟並說明 |
| 多人連線 | 不可能 | 全部人共用同一個開啟中的檔案；先接受，靠 hash 409 防覆蓋 |
| 線上更新重啟 | 無此功能 | 記住最後開啟的檔案，重啟後自動開回 |
| `vttview.js` 可給靜態頁直接載入 | 是 | 變成 TS 模組（仍維持純函式、不碰 `/api`） |

## 5. 移植時容易出錯的點

1. Rust `regex` 的 `\d`、`\s` 預設是 Unicode，Go 是 ASCII。一律寫 `[0-9]`、`[ \t]`，否則全形數字也會被當時間戳。
2. `String` 切行不可用 `lines()`（會吃掉 `\r`、分不出結尾有無換行），要照 `splitLines` 自己切。
3. `http.ServeContent` 的 Range（單段、後綴、416）與 `If-Modified-Since` 要自己實作並測試，否則無法拖曳進度條。
4. mp3 的 Info/Xing 補頭要逐位元組一致（CBR 不放 TOC，原因見原專案 log `1026c`）。
5. `VTT` 的 meta 目前序列化成大寫 `Key` / `Value`；前後端一起改成小寫，或保留 `serde(rename)`。
6. `review.json` 用 `BTreeMap`，key 順序才與 Go 版一致。
7. 存檔要保留原檔權限；Windows 上 rename 覆蓋與檔案被占用要實機確認。
8. `locate` 走訪不跟隨 symlink、有深度與 15 秒上限，照搬。

## 6. 階段

每階段結束 `cargo test` 通過才進下一階段。

| # | 內容 | 完成條件 |
|---|---|---|
| 0 | CLAUDE.md 加原則；建合成測試樣本 | 樣本涵蓋 CRLF 混用、BOM、無結尾換行、兩種時間戳 |
| 1 | transcript 核心（解析、輸出、配對、存檔、review、vtt） | 移植 transcript 測試；真實語料 round-trip 全過 |
| 2 | audio（補頭、時長、Range） | 移植 mp3 測試；輸出與 Go 版逐位元組相同 |
| 3 | vttexport + `export-vtt` 子命令 | 對語料副本匯出，與 Go 版輸出相同 |
| 4 | session + API + 權限 + CLI 參數 | 移植 session 測試；另測遠端未登入一律 401 |
| 5 | 前端改 TS | 瀏覽器實測播放、seek、編輯、存疑解除、409、草稿還原 |
| 6 | locate + filedlg + 拖曳 | 移植 locate 測試；macOS 實機拖曳 |
| 7 | 對照驗證、README、Versions.md、e2e | 見第 7 節 |

先做 1、2 是因為它們不依賴網頁，而且資料安全風險都在這裡。

## 7. 驗證

- **新舊對照**：把真實語料（34 篇）複製到暫存資料夾，Go 版與 Rust 版各跑一次，比對：解析後的 State JSON、改一段後的存檔內容、`.vtt` 匯出、`/api/audio` 回應的 sha256。原資料夾只讀。
- `cargo test`（移植原有約 48 個測試）、`sh script/test-install.sh`、`script/e2e-update.sh`。
- 未驗證風險：Windows / Linux 的選檔視窗在原專案就沒實機測過。
- **WebKit 跳轉偏移（2026-12-28 第 5 階段測出，已修）**：WebKit 看到 `Info` 標記會用標稱位元率估時間（1030 秒處偏 4.86 秒）。
  改用 `Xing` 標記（frames + bytes，仍不帶 TOC）。另外，語料中 4 個檔案只有一個 frame 位元率不同，原本走 TOC 分支會偏到 1.8 秒，
  現在 99% 以上相同就視為固定位元率。修後抽樣 8 個檔案、各 5 個位置，Playwright WebKit 與 Chromium 都在 0.03 秒內；Safari 本體未測。

### 結果（2026-12-28）

- 階段 0–7 完成。新舊伺服器對 34 篇（2,424 段，全部有音檔）的副本做同樣操作：state、siblings、音檔與各種 Range、
  存檔後的檔案、過期 hash 的 409、review.json、`.vtt` 匯出、`.vtt` 編輯，**沒有差異**（正規化：暫存路徑；無 meta 時 Go 回 `null`、本版回 `[]`）。
- 與原版刻意不同：非 UTF-8 拒絕；存檔失敗移除不完整的 `.orig`；一批編輯有一個無效就全部不套用；多段 Range 回整檔；
  擋掉跨站的音檔請求；編輯錯誤回 400；Spotlight 改查檔名（原版比顯示名稱，有標題標籤的 mp3 找不到）；
  WebKit 只到秒的修改時間可比對；存檔途中新打的字保留。
  之後為修 WebKit 跳轉，補上的 mp3 標頭不再與 Go 版逐位元組相同（`Info` → `Xing`，及上述 4 個檔案改為不帶 TOC）；
  上面的新舊對照是在這之前做的。
- 尚未驗證：Finder 實際拖曳與選檔視窗的人工操作、Safari 本體、Windows、Linux 上的選檔視窗、`--start`（本機沒有 tmux）。

## 8. 待決定

1. **沒有畫面的主機怎麼開檔？** 本專案目標包含 ssh 上的 Ubuntu，但原版靠系統選檔視窗與拖曳（找的是伺服器的磁碟），遠端用不了。建議：階段 0–7 先做對等版（命令列帶檔名 + 同資料夾切換可用），之後加網頁檔案瀏覽器，限定在 `--root` 指定的資料夾內。
2. **npm 發佈（`@fhlnet/sermon-proof`）要不要延續？** 建議不延續，用本專案的 `install.sh` / `install.ps1` / binstall。

## 9. 不帶進本 repo 的東西

- **`testdata/` 的真實講道逐字稿**：本 repo 預計公開（安裝與更新只支援公開 repo），放進來等於公開講員的講稿。改用合成樣本；真實語料用環境變數指定路徑（沿用原本 `SERMON_PROOF_CORPUS` 的作法，改名 `TRANSCRIPT_STUDIO_CORPUS`）。
- 原專案的 `ai-log/`、`dist/`、執行檔：留在原處。
