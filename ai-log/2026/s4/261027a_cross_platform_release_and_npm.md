# 跨平台執行、發行壓縮檔與 npm 套件

2026-10-27 · sermon-proof `internal/version`、`tools/release`、`tools/npmpack` · 改寫自原 log `1027a`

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
