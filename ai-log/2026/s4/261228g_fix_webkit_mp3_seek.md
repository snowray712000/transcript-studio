# 修 WebKit（Safari 引擎）跳轉偏移

2026-12-28 · `src/audio/mp3.rs`、`README.md`、`doc/porting-plan.md`

## User request
「修 Safari 跳轉」

## Decisions & rationale
- 沿用 `261026c` 的提醒：改標頭前先量。同一支音檔做 6 種標頭變體（Info／Xing，有無 TOC，不同位元率，VBRI），兩個引擎各量。
- WebKit 對 `Info` 用標稱位元率；`Xing`（frames + bytes、無 TOC）兩邊都準。TOC 版仍然很不準。
- 掃全部 160 個 mp3：156 個固定、4 個只有一個 frame 不同卻走 TOC 分支（偏到 1.8 秒，Chromium 也是）→ 99% 以上相同視為固定位元率。
- 接受和 Go 版不再逐位元組相同。

## Results
抽樣 8 檔各 5 點，Playwright WebKit 與 Chromium 都在 0.03 秒內。80 測試。
踩雷：第一次互相關沒正規化，900 秒處出現假的 6.8 秒偏移。

## Not done / not verified
**Safari 本體未測**（使用者表示先不測）。其他工具編出、本來就帶 `Info` 的 mp3 仍原樣送出，WebKit 是否偏沒測。原 Go 版沒改。
