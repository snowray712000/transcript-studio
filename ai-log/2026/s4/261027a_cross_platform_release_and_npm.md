# 跨平台執行、發行壓縮檔與 npm 套件

2026-10-27 · sermon-proof `internal/version`、`tools/release`、`tools/npmpack` · 原編號 `1027a`（原文附於下方）

## User request
要有 Windows／macOS／Linux 發行檔和 `npm i -g` 安裝，做法比照維護者的 FHL-MCP-Go。

## Decisions & rationale
- 參考專案沒有 CI：本機兩支只用標準庫的 Go 工具打包、手動上傳；照做。自動化要 `NPM_TOKEN`，當時沒設。
- npm 用 esbuild 式結構：一個啟動器套件 + 每平台一個套件放 `optionalDependencies`；平台套件要先發。
- 支援 windows/amd64、darwin/arm64、linux/amd64；沒有簽章與公證；沒有 LICENSE 所以套件沒填授權。
- 執行期跨平台：開瀏覽器 `open`／`rundll32`／`xdg-open`；選檔 osascript／PowerShell `OpenFileDialog`（輸出強制 UTF-8，取消 = exit 2）／zenity 或 kdialog（取消 = exit 1），都沒有就請使用者拖曳或命令列帶檔名。

## Results（原版）
三平台交叉編譯成功；darwin-arm64 的 tgz 實際 `npm i` 後可執行。

## 改寫到 Rust 之後
- **不移植**打包工具與版本檔：由本專案的 `.github/workflows/release.yml`（6 個平台）、`install.sh`／`install.ps1`、binstall、線上更新取代；版本號只在 `Cargo.toml`。
- **npm（`@fhlnet/sermon-proof`）**：建議不延續，維護者尚未決定（`doc/porting-plan.md` §8）。
- 選檔邏輯移到 `src/filedlg.rs`，行為相同；開瀏覽器只在直接於終端機執行且監聽本機時。

## Not done / not verified
Windows／Linux 實機、三種選檔視窗、實際 `npm publish` 都沒驗證；改寫後仍未驗證 Windows／Linux 的選檔視窗。

---

## 原始紀錄（全文）

以下是 sermon-proof 當時的紀錄全文（英文），只做了去識別。裡面的路徑、指令、套件是 Go 版的；現在的對應與差異看上面「改寫到 Rust 之後」、`261228i`（現行規格）。`<語料>` = 放 mp3 與逐字稿的資料夾。

### Cross-platform builds, release archives and npm packages (@fhlnet/sermon-proof)

- Date: 2026-10-27
- Project: sermon-proof
- Type: feature
- Related logs: 1026d_drag_drop_open.md
- Cross-project: model followed github.com/snowray712000/FHL-MCP-Go (`tools/release`, `tools/npmpack`)
- Commit: uncommitted

#### Goal / why
User wanted releases for Windows / macOS / Linux and `npm i -g` installation, like FHL-MCP-Go. Org scope on npm: `@fhlnet`.

#### Reference project findings
FHL-MCP-Go has no CI and no `.github/`. Releases are produced locally by two stdlib-only Go programs and published by hand: `tools/release` (cross-build, archives, `SHA256SUMS.txt`) and `tools/npmpack` (reads the release archives, verifies them against the sums, writes npm `.tgz` files; esbuild-style layout: one launcher package + one package per platform in `optionalDependencies`). Archive names `<app>_<ver>_<os>_<arch>.{zip|tar.gz}`. Same approach copied here (no CI added; a tag-triggered GitHub Actions workflow is an obvious later step but needs an `NPM_TOKEN` secret, which was not set up).

#### Code changes
- `internal/version/version.go`: `const Version = "0.1.0"`; single source for both tools. `main.go` gained `-version` (prints `sermon-proof <ver>`).
- Cross-platform runtime (previously macOS only):
  - `main.go openBrowser`: `open` (darwin), `rundll32 url.dll,FileProtocolHandler` (windows), `xdg-open` (others).
  - `internal/filedlg`: one `Pick(kind)` dispatching on `runtime.GOOS`. darwin: osascript as before (cancel = stderr contains `-128`). windows: `powershell -NoProfile -STA -Command` with `System.Windows.Forms.OpenFileDialog`, output encoding forced to UTF-8, cancel = `exit 2`. Linux: `zenity --file-selection` or `kdialog --getopenfilename` (cancel = exit 1); neither installed → error telling the user to drag the file or pass it on the command line.
  - `internal/locate`: `spotlight()` returns nil unless darwin (folder walk remains the fallback); `uriPath` strips the leading `/` of `file:///C:/x` on Windows.
- `tools/release/main.go` (`go run ./tools/release [-out dist] [-targets windows/amd64,darwin/arm64,linux/amd64] [-allow-dirty]`): refuses a dirty tracked tree; builds with `CGO_ENABLED=0 go build -trimpath -ldflags "-s -w"`; archive `sermon-proof_<ver>_<os>_<arch>.{zip for windows, tar.gz}` containing `<same-name>/sermon-proof[.exe]` and `README.md`; mtimes = HEAD commit time; writes sorted `SHA256SUMS.txt` (`<sha256>  <name>`).
- `tools/npmpack/main.go` (`go run ./tools/npmpack [-dist dist] [-scope fhlnet] [-version X]`): requires three-part semver; verifies each archive's sha256 against `SHA256SUMS.txt`; extracts only the binary; writes `dist/npm/*.tgz`: `@fhlnet/sermon-proof-{win32-x64,darwin-arm64,linux-x64}` (package.json with `os`/`cpu`, `bin/<exe>`) and `@fhlnet/sermon-proof` (launcher `bin/sermon-proof.js`, `optionalDependencies` pinned to the same version, `engines.node >=16`, `publishConfig.access=public`). Launcher resolves `<platform pkg>/bin/<exe>` via `require.resolve`, chmods it, spawns with `stdio: inherit`, forwards exit code/signal. Prints `npm publish` commands (platform packages first, launcher last); never publishes.
- `.gitignore`: `/dist/`. README gained install + maintainer release sections; CLAUDE.md platform line and a release note.

#### Decisions / gotchas
- Supported targets are only windows/amd64, darwin/arm64, linux/amd64 (matches the reference; add rows to `platforms` in npmpack and `-targets` in release for others, plus the launcher's `PACKAGES` map).
- No LICENSE file exists in this repo, so package.json has no `license` field and archives carry none. Add one before wide distribution.
- npm only takes formal semver; publish order matters because the launcher's optionalDependencies must already exist on the registry.
- No code signing / notarization.

#### Verification
`go vet ./...`, `go test ./...` pass; `GOOS=windows|linux|darwin go build` all succeed; both tools run end to end; `npm i` of the darwin-arm64 tgz plus the launcher tgz into a scratch project and `node_modules/.bin/sermon-proof -version` printed `sermon-proof 0.1.0`. NOT verified: running on real Windows / Linux, the PowerShell / zenity / kdialog dialogs, an actual `npm publish`, and the registry install path.
