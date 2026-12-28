# 先找最近開過的資料夾；全機走訪不再提早停

2026-11-01 · sermon-proof `internal/locate/recent.go` · 改寫自原 log `1101a`

## User request
處理 `261028a` 留下的兩個弱點：每次拖曳約 5 秒；兩顆磁碟上的相同副本不會報「有多個」——選錯副本會讓人校對、存到另一個檔。

## Decisions & rationale
- 開過檔的資料夾記成 MRU（上限 20），存 `recent-dirs.json`（只是加速，錯誤全忽略）。
- 順序：URI → Spotlight → 開著的資料夾 → **最近資料夾** → 全機走訪；前一步有結果就不往下。
- 全機走訪改為每個根都跑完，相同副本才看得到。
- 用「是否同一個檔案」去重（根目錄重疊時同一檔會以不同寫法出現兩次）。
- 接受的取捨：最近資料夾命中就停，別處的副本不偵測；要偵測就得每次付 5 秒。第一次拖曳最壞約 15 秒。

## Results（原版）
新增測試（不跑全機走訪即命中、持久化／順序／上限、跨根副本、重疊根算一個）通過。

## 改寫到 Rust 之後
`src/locate/recent.rs`，用 `same-file` crate；檔案在系統設定目錄的 `transcript-studio/` 下；整個查找放 `spawn_blocking`。取捨不變。

## Not done / not verified
冷啟動第一次拖曳的時間未在 Windows 量過。
