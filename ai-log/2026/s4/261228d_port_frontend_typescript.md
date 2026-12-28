# 前端改寫成 TypeScript（階段 5）

2026-12-28 · `web/index.html`、`web/src/*.ts`、`web/src/style.css`、`web/dist`

## User request
「執行第 5 步，然後停止：前端改 TS；瀏覽器實測播放、seek、編輯、409、草稿還原」

## Decisions & rationale
- 不引入框架。模組：`api`、`shell`（登入／版本／更新）、`vttview`（純函式）、`state`、`player`、`editor`、`suspects`、`transcript`。
- 版本／更新／登入併到上方工具列。
- 改善原版：只清掉「送出當下內容相同」的編輯；登入逾時存檔時保留修改、重新登入後再存。

## Results
Playwright Chromium 實測全過（播放、seek 偏移 0.003～0.029 秒、編輯、409 兩種選擇、草稿還原、存疑處、匯出、遠端登入）。
WebKit 發現跳轉偏移（1030 秒偏 4.86 秒）→ `261228g`。
踩雷：測試先用了沒有存疑標記的定稿；前一輪當掉的測試伺服器佔住 port。

## Not done / not verified
Safari 本體。
