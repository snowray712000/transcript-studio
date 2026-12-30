# transcript-studio

邊聽音檔邊人工校對講道逐字稿，直接修改 `.md` / `.vtt`。用 Rust（axum + tokio）寫成，內嵌網頁介面（Vite + TypeScript），**單一執行檔**。
啟動後用瀏覽器開網址即可，像 Python 的 Flask 一樣；適合在沒有畫面的 Ubuntu（ssh）上跑。

> 校對功能移植自 Go 版的 sermon-proof（移植紀錄見 `doc/porting-plan.md`）。

## 安裝

Linux / macOS：

```bash
curl -fsSL https://github.com/snowray712000/transcript-studio/releases/latest/download/install.sh | sh
```

Windows（PowerShell）：

```powershell
irm https://github.com/snowray712000/transcript-studio/releases/latest/download/install.ps1 | iex
```

cargo binstall（下載預編譯檔，不需編譯）：

```bash
cargo binstall transcript-studio
```

（尚未發佈到 crates.io 前，請用 `cargo binstall --git https://github.com/snowray712000/transcript-studio transcript-studio`）

- `install.sh` 預設裝到 `~/.local/bin`（`INSTALL_DIR=...` 可改），不在 PATH 時會印提示，不會改你的 shell 設定檔。
- `install.ps1` 裝到 `%LOCALAPPDATA%\transcript-studio` 並加進使用者 PATH（不需系統管理員）。
- 指定版本：`VERSION=v1.1.1`（兩者皆可用）。
- 支援平台：Linux x86_64 / aarch64（musl 靜態連結）、Windows x86_64 / aarch64、macOS x86_64 / aarch64。

## 使用

```bash
transcript-studio                       # http://localhost:10021（只有本機）
transcript-studio 講道.md [音檔.mp3]    # 開啟逐字稿（.md / .vtt）；不給音檔時找同名 mp3
transcript-studio --no-open             # 不自動開瀏覽器
transcript-studio --dir ~/講道          # 在頁面上從這個資料夾選檔案
transcript-studio --host 0.0.0.0        # 給區網用，自動啟用 HTTPS，會印出區網網址與 CA 指紋
transcript-studio --help
```

| 參數 | 說明 |
|---|---|
| `--dir` | 讓頁面按「資料夾」從這裡（含子資料夾）選逐字稿與音檔。本機與登入的遠端都能用；看不到資料夾以外與隱藏檔。`--start` 會記在 `.start.env`，要取消用 `--dir ""` |
| `--host` | 預設 `127.0.0.1`（只有本機）。可指定多個（`--host 127.0.0.1,192.168.1.5` 或重複指定），同一個 port 一起監聽；`0.0.0.0` = 全部介面。有任何非 loopback 位址就全部走 HTTPS |
| `--port` | 預設 **10021**（release）/ **10020**（debug 建置），開發版與已安裝的穩定版可同時跑。被佔用時往上找最多 20 個（多個位址時整組一起換），都不行讓 OS 分配 |
| `--https` / `--http` | 強制開 / 關 HTTPS（預設：host 非 loopback 時自動開） |
| `--cert` / `--key` | 自備伺服器憑證 |
| `--san` | 額外寫入伺服器憑證的名稱或 IP（可重複） |
| `--no-trust-loopback` | 連本機也要登入（共用主機、反向代理的情境） |

子命令：

```bash
transcript-studio trust                 # 產生本機 CA 與憑證，印出路徑、SAN、指紋與各 OS 匯入說明
transcript-studio trust --install       # 把 CA 匯入這台機器（Windows / macOS；Linux 只印說明）
transcript-studio trust --from https://192.168.1.5:10021 --fingerprint <sha256>   # 從別台下載 CA 並比對指紋
transcript-studio update --check        # 只查詢有沒有新版
transcript-studio update                # 下載並替換執行檔（不重啟）
transcript-studio export-vtt -o 輸出資料夾 檔案或資料夾...   # 由 .md 產生 .vtt（--status、--force）
```

### 用 tmux 在背景跑（`--start`、`--stop`）

安裝後只有執行檔，在任何目錄都能用（Linux / macOS；需要 tmux；Windows 不支援）：

```bash
transcript-studio --start               # 互動模式：每項顯示預設值，Enter 採用；可設定管理密碼
transcript-studio --start -y            # 全用預設或上次的值（沒有 TTY 時自動視為 -y）
transcript-studio --start --host 127.0.0.1,192.168.1.5 --port 10021 -y
transcript-studio --start --restart     # 已在執行時直接重開，不詢問
transcript-studio --stop                # 先送 Ctrl+C，5 秒內沒結束才關 session
tmux attach -t transcript-studio        # 看畫面（Ctrl+b 再按 d 離開）
```

在原始碼目錄也可以用同樣參數的 `./start.sh`、`./stop.sh`（`--start` / `--stop` 就是把這兩支腳本編進執行檔再執行；
`--start` / `--stop` 必須是第一個參數，其餘原封不動交給腳本）。

- **已在執行時**（互動模式）會問：1) 關閉再重開（預設）2) 取消。所有選項都問完、檢查通過後才關舊服務，中途 Ctrl+C 不會讓服務停掉。
  `-y` 或沒有 TTY 直接重開；`--restart` 不問要不要重開。
- **監聽位址**：互動模式列出 `127.0.0.1`（只有本機）、`0.0.0.0`（全部介面）和這台機器目前的 IPv4（含介面名稱），
  用編號選，可多選（`1,3`），也可直接輸入位址；選到 `0.0.0.0` 就只留它。上次存的 IP 已不在這台機器上時，
  在關掉舊服務之前就報錯。線上更新重啟會沿用同一組位址與 port。
- 執行 `target/release/transcript-studio`（原始碼目錄）；不存在就用 `cargo run --release`。
- 上次的輸入（不含密碼）存在 `.start.env`：原始碼目錄在該目錄（不入版控），`--start` 在 `~/.local/share/transcript-studio/run/`。
- 程式異常結束時 session 會保留畫面，方便看錯誤；`--stop` 負責清掉。
- 新增啟動參數：只改 `start.sh` 上方的 `OPTIONS` 清單；改完要重新編譯，`--start` 才會用到新的腳本。

## 校對逐字稿

```bash
transcript-studio 講道.md          # 自動配對同名 .mp3 並開瀏覽器
transcript-studio                  # 不帶檔名：在頁面按「開啟」，或把檔案拖進來
```

逐字稿是 Markdown，每段以時間戳開頭（`[mm:ss.mmm]`）；也能開 WebVTT。點時間戳跳到該段並播放，點文字就地編輯，
⌘S / Ctrl+S 存檔。右側列出行內的 `[疑似：詞，mm:ss.mmm]` 標記（可回聽、改字、解除），以及同資料夾的其他逐字稿。
完整快捷鍵在頁面右側「快捷鍵」。

**它做什麼、不做什麼**

- 只改各段的文字；檔頭、時間戳、表格與不認得的內容原樣保留。未改動就寫出，與原檔逐位元組相同（含 BOM、CRLF／LF）。
- 第一次存檔前複製 `X.orig.md` / `X.orig.vtt`（之後不覆蓋）；先寫暫存檔再改名；磁碟檔被外部改過就拒絕存檔。
- 選初稿 `X.orig.md`（`.vtt` 同理）時開的是 `X.md`：還沒有就複製一份初稿，初稿本身不改。
- 不摘要、不潤稿、不自動改字。「已校對」「已確認」記在 `X.review.json`，不寫進逐字稿，也不會自動勾。
- 只收 UTF-8。
- 「匯出 .vtt」按鈕（或 `export-vtt` 子命令）由 `.md` 產生同名的 WebVTT 副本；`.md` 是唯一來源，重新匯出會取代 `.vtt`。
- 檔尾的「待人工確認清單」表格不會隨修改更新；「存疑處」清單以行內標記為準。
- mp3 沒有 Xing/Info 標頭時，送給瀏覽器前會補上（不動原檔），跳轉才準。

**開檔方式與限制**

- 「開啟」「音檔」與拖曳**只能在跑伺服器的那台機器上用**：找的是它的磁碟，選檔視窗也開在它的螢幕上。
  遠端登入後可以校對目前開著的檔案、切換同資料夾的逐字稿；沒有畫面的主機請在啟動時帶檔名，
  或用 `--dir` 指定資料夾，在頁面上選（遠端也能用）。
- 選檔視窗：macOS 用 osascript，Windows 用 PowerShell，Linux 需要 `zenity` 或 `kdialog`。
- 所有連線看的是同一個開啟中的檔案。

## 管理者權限

這是個人工具：**本機使用者就是主人，不設限制**；只有從別台機器連進來的人才分一般 / 管理。

| 級別 | 內容 | 誰可以 |
|---|---|---|
| 一般 | 網頁外殼、版本與更新紀錄、查詢新版 | 任何人 |
| 管理 | 讀寫逐字稿、聽音檔、匯出、線上更新 | 本機，或已登入者 |
| 僅本機 | 用這台機器的選檔視窗、拖曳開檔 | 只有本機 |

- **本機** = 連線來源是 loopback **且** Host 是 `localhost` / `127.0.0.1` / `[::1]`。
- **`ssh -L` 隧道進來的連線視為本機**（能 ssh 進來就是主人）。
- 只有一組管理密碼。第一次執行的預設密碼是 `admin`；用 `transcript-studio --start`（或 `./start.sh`）互動模式設定新密碼
  （經環境變數 `TRANSCRIPT_STUDIO_ADMIN_PASSWORD` 交給 server，不出現在命令列，也不寫進任何檔案）。
  server 只存 argon2 雜湊：`~/.config/transcript-studio/admin.json`（Linux；其他 OS 為對應的設定目錄）。
- 使用預設密碼又監聽非 loopback 時，啟動會印出明顯警告。
- 遠端登入一律走 HTTPS。連續失敗 5 次，該 IP 鎖 1 分鐘。session 閒置 12 小時逾時。

遠端呼叫 API：

```bash
# 指令稿：每次帶 Bearer（不需先登入，也不需 X-Transcript-Studio-Requested）
curl --cacert ~/transcript-studio-ca.crt -X POST -H "Authorization: Bearer <密碼>" https://192.168.1.5:10021/api/update

# 瀏覽器：POST /api/login（JSON body 帶密碼）→ session cookie；之後寫入操作要帶標頭
curl ... -c jar -X POST -H 'X-Transcript-Studio-Requested: 1' -H 'Content-Type: application/json' \
     -d '{"password":"<密碼>"}' https://192.168.1.5:10021/api/login
```

寫入操作（POST）一律要帶 `X-Transcript-Studio-Requested: 1`（防 CSRF，本機也要），Bearer 除外。
失敗回應：未登入 401、級別不夠或缺標頭 403、嘗試太多次 429，內容為 `{ "error": "訊息" }`。

## HTTPS 與憑證

WebGPU、剪貼簿、相機等 API 只在 secure context（localhost 或 https）可用，`http://192.168.x.x` 不行。
因此 `--host` 非 loopback 時自動啟用 HTTPS：程式自己產生一個**本機 CA**，再用它簽發伺服器憑證。
CA 只需在每台裝置匯入一次，之後 IP 變動、伺服器憑證重簽都不用再處理。

- 存放：`~/.local/share/transcript-studio/tls/`（`dirs::data_local_dir()`），私鑰 chmod 600；`ca.key` 不會離開本機。
- 效期：CA 10 年；伺服器憑證 365 天，超過 300 天或 SAN 改變時自動重簽。
- 其他裝置：開 `https://<IP>:<port>/trust`，下載 `/ca.crt`，依頁面上各 OS 步驟匯入，並比對 SHA-256 指紋
  （server 啟動時也會印出）。
- 沒有畫面的 Linux 機器：`transcript-studio trust --from https://<IP>:<port> --fingerprint <指紋>`，
  或照 `/trust` 頁面的 `curl -k` + `openssl` 步驟。

**常見坑**

- 匯入 CA 後要**完全**重開瀏覽器（所有視窗）。
- macOS 鑰匙圈要選「**系統**」，不要選「登入」或「本機項目」，並設為「永遠信任」。
- CA 重新產生（例如刪掉 tls 目錄）後，**所有裝置都要重新匯入**。

**替代方案**：不用 HTTPS，從自己的電腦開 ssh 隧道：

```bash
ssh -L 10021:localhost:10021 <server>
```

然後在本機開 http://localhost:10021（視為本機連線，不需登入）。

## 線上更新

網頁右上角的版本號旁有更新按鈕；有新版時變綠色「⬆ 有新版 vX」。具管理權限者按「更新」後，
程式從 GitHub Release 下載新版、驗證 sha256、試跑 `--version`，換掉自己並以相同參數重啟（同一個 port），
頁面自動 reload。重啟時沿用原本的位址與 port。SSH 到 server 時可用 `transcript-studio update`。只支援公開 repo。

## 開發

### 前置需求與常見問題

- 需要 Rust（`cargo`）。只改前端時才需要 Node.js（`npm`）；用 `./start.sh` 才需要 tmux。
- **`zsh: command not found: cargo`**（macOS 常見）：還沒裝 Rust，或剛裝好、這個終端機還沒載入。

  ```bash
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # 安裝 Rust，全部選預設即可
  . "$HOME/.cargo/env"                                              # 讓目前的終端機找得到 cargo（或直接關掉重開）
  cargo --version                                                   # 有印出版本就成功
  ```

  已經裝過卻還是找不到：確認 `~/.cargo/bin` 在 PATH 裡（`echo $PATH`）。
- macOS 編譯時出現找不到 `cc` / `linker`：執行 `xcode-select --install` 安裝命令列工具。
- 沒有 tmux：`brew install tmux`（Ubuntu：`sudo apt install tmux`）。

```bash
cargo run                          # 後端（debug，port 10020）
cd web && npm install && npm run dev   # Vite（HMR），/api 代理到後端
DEV_API=http://127.0.0.1:10022 npm run dev   # 後端換了 port 時
cd web && npm run build            # 發佈前：型別檢查 + 輸出 web/dist，然後一起 commit
cargo test
script/test-install.sh             # install.sh 的 JSON 解析測試（真實的 releases/latest 回應）
script/e2e-update.sh               # 端到端：假 release server + 權限 + 線上更新 + install.sh（Linux / macOS；先 cargo build --release）
TRANSCRIPT_STUDIO_CORPUS=資料夾 cargo test corpus   # 對真實逐字稿做 round-trip（唯讀）
```

- 前端 `web/dist` **要 commit**：CI 與 `cargo install` 的安裝端都不需要 Node.js。
- debug build 時 rust-embed 直接讀磁碟，改前端只要重新 `npm run build`，不必重編 Rust。
- 版本號只放在 `Cargo.toml`；頁首顯示 vX.Y.Z，點了開「更新紀錄」視窗（內容來自 `doc/Versions.md`，編進執行檔，`GET /api/changelog`）。
  中間碼奇數的版本預設顯示，偶數版本要勾「細節」才顯示。

API：

| 路徑 | 說明 |
|---|---|
| `GET /api/health` | 回 `ok` |
| `GET /api/version` | 回版本號 |
| `GET /api/changelog` | 回 `doc/Versions.md` 原文（前端解析） |
| `GET /api/auth` | 目前的權限狀態 |
| `POST /api/login` / `POST /api/logout` | 登入 / 登出 |
| `GET /api/update` | 查詢新版：`{current, latest, hasUpdate, canApply, url}` |
| `POST /api/update` | 下載、替換、重啟（管理） |
| `GET /api/state` | 目前開著的逐字稿（管理） |
| `GET /api/audio` | 目前的音檔，支援 Range（管理） |
| `GET /api/siblings`、`POST /api/open-sibling` | 同資料夾的逐字稿、切換（管理） |
| `GET /api/browse?dir=`、`POST /api/open-file` | 列出、開啟 `--dir` 資料夾裡的檔案（管理） |
| `POST /api/save`、`POST /api/reload` | 存檔（`{baseHash, edits}`，衝突回 409）、重新讀取（管理） |
| `PUT /api/review`、`POST /api/export-vtt` | 勾選狀態、匯出 `.vtt`（管理） |
| `POST /api/pick-md`、`/api/pick-audio`、`/api/open-dropped` | 選檔視窗、拖曳開檔（僅本機） |
| `GET /ca.crt`、`GET /trust` | CA 憑證、匯入說明（HTTPS 時） |

## 第一次推送到 GitHub

`new-project.sh` 只做 `git init`（分支 `main`）並設好 `origin`，**不會 commit，也不會在 GitHub 上建 repo**。
以下在專案目錄下做一次即可；1、3 是每台電腦做一次。

### 1. 設定 git 身分（沒設定過才需要）

```bash
git config --global user.name "你的名字"
git config --global user.email "you@example.com"    # 不想公開信箱可用 GitHub 設定頁 Emails 裡的 noreply 位址
```

### 2. commit

```bash
git add -A
git commit -m "Initial commit"
```

### 3. 登入 GitHub（二選一）

GitHub 不接受用帳號密碼 push。

**方法 A：GitHub CLI（建議）**

```bash
sudo apt install gh        # macOS：brew install gh
gh auth login              # 選 GitHub.com → HTTPS → Yes（讓 git 使用此登入）→ Login with a web browser
```

沒有畫面的機器（ssh）也可以：它會印一組代碼，在自己電腦的瀏覽器開 https://github.com/login/device 輸入。

**方法 B：SSH 金鑰**

```bash
ssh-keygen -t ed25519 -C "you@example.com"     # 一路按 Enter 即可；已經有 ~/.ssh/id_ed25519 就跳過
cat ~/.ssh/id_ed25519.pub                      # 整行貼到 https://github.com/settings/keys → New SSH key
ssh -T git@github.com                          # 第一次問 fingerprint 回 yes；看到 "Hi <帳號>!" 就成功
git remote set-url origin git@github.com:snowray712000/transcript-studio.git   # origin 改走 SSH
```

### 4. 在 GitHub 建同名的空 repo

用了方法 A 可以直接下指令：

```bash
gh repo create snowray712000/transcript-studio --public
```

或在網頁開 https://github.com/new：

- Repository name 填 `transcript-studio`（要和專案名稱一樣）。
- 選 **Public**（安裝腳本與線上更新只支援公開 repo）。
- **不要**勾 Add a README、.gitignore、license：repo 要是空的，否則第一次 push 會被拒絕。

### 5. push

```bash
git remote -v                  # 確認 origin 指向 snowray712000/transcript-studio
git push -u origin main        # -u 只需第一次，之後直接 git push
```

push 只是上傳程式碼，還不會發佈 Release；要發佈見下方〈發佈〉。

### 常見錯誤

| 訊息 | 原因與處理 |
|---|---|
| `src refspec main does not match any` | 還沒 commit（步驟 2），或分支不叫 `main`（`git branch -M main`） |
| `Repository not found` | GitHub 上還沒建 repo、名稱或帳號打錯（`git remote -v`），或登入的是別的帳號（`gh auth status`） |
| `Authentication failed` / `Permission denied (publickey)` | 步驟 3 沒完成 |
| `rejected ... (fetch first)` | 建 repo 時勾了 README 之類：`git pull --rebase origin main` 解掉衝突後再 push |
| `refusing to allow ... to create or update workflow` | 登入的權限不含 workflow：`gh auth refresh -s workflow`（用 token 的話要勾 `workflow`） |
| `remote origin already exists` | 不用再 `git remote add`；要改網址用 `git remote set-url origin <網址>` |

沒有 `origin`（例如用了 `--no-git`）時，先做：

```bash
git init -b main
git remote add origin https://github.com/snowray712000/transcript-studio.git
```

## 發佈

1. 改 `Cargo.toml` 的 `version`，更新 `doc/Versions.md`，commit。
2. `git tag v<版本> && git push origin v<版本>` → GitHub Actions 建置 6 個平台並發佈 Release
   （含 `.sha256`、`install.sh`、`install.ps1`）。
