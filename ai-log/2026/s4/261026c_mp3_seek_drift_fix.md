# 瀏覽器跳轉偏移：送音檔時補一個標頭 frame

2026-10-26 · sermon-proof `internal/audio/mp3.go` · 改寫自原 log `1026c`

## User request
逐字稿時間是真實音訊時間（辨識流程用 ffmpeg 解碼），`audio.currentTime` 必須一致，否則每次跳段都跳錯位置。

## 調查
樣本檔：ID3v2 後 39955 個 MPEG1 Layer III frame，44.1 kHz 單聲道，標稱 48 kbps，**每個 frame 156 bytes、無 padding**，無 Xing/Info/VBRI。真實長度 1043.722 秒，瀏覽器回報 1038.85：它用「檔案大小 ÷ 標稱位元率」，實際位元率是 47.77 kbps，短了 0.47%。
量法：Chromium 裡從 T 播放，擷取輸出和整檔解碼的 PCM 做互相關。偏移隨時間線性增加：30 秒 0.03、300 秒 1.3、1030 秒 4.75。

## Decisions & rationale
- 磁碟檔不動；送出時在音訊 frame 前補一個合成標頭 frame（丟掉 ID3v2 與尾端雜訊），依路徑+mtime+大小快取。
- 不是 MP3、ID3 後 4 KB 找不到同步、少於 100 frame、或本來就有標頭 → 原樣送。
- 固定位元率：只放 frames + bytes，**不放 TOC**。否決「Xing + TOC」：第一版這樣做，長度對了但跳轉亂跳（−0.6～−3.8 秒），因為 TOC 刻度是檔案的 1/256（約 4 秒）。
- 變動位元率：`Xing` + 由真實 frame 位移算的 TOC。
- 否決：請維護者重新編碼、或轉成 WAV（要外部工具、檔案大）。

## Results（原版）
修後各點偏移固定在 −0.09～−0.06 秒（輸出延遲），長度 1043.722。

## 改寫到 Rust 之後（`src/audio/`）
- Range 自己實作（原本靠 `http.ServeContent`）。移植當下與 Go 版逐位元組相同（`261228b`）。
- **後來發現原版只量了 Chromium**：WebKit 看到 `Info` 標記仍用標稱位元率（1030 秒偏 4.86 秒）。現在固定位元率也用 `Xing` 標記；另有 4 個檔案只有一個 frame 位元率不同，原本走 TOC 分支偏到 1.8 秒，現在 99% 以上相同就算固定。詳見 `261228g`。
- 「不放 TOC」這個當時的結論不變，重測再次證實 TOC 版很不準。

## Not done / not verified
原版未測桌面 Safari／Chrome。原 log 提醒：若某瀏覽器仍偏，改標頭前先用同一套互相關量（`261228g` 照做了）。
