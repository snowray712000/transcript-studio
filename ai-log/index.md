# ai-log index

說「更新文件」時新增；每條一份 log，新的加在最後。

要知道**現在**的行為，先讀 `261228i`。
2026-10-26～11-02 是 Go 版前身 sermon-proof 的紀錄（中文摘要＋改寫後的差異＋原文全文）；原專案不再維護，這裡就是完整紀錄。

- [2026/s4/261026a_transcript_format_survey_and_design.md](2026/s4/261026a_transcript_format_survey_and_design.md) — 普查真實逐字稿格式與核可的設計決定。
  Keywords: CRLF, 疑似標記, round-trip, review.json, .orig.md, 待人工確認清單
- [2026/s4/261026b_initial_implementation.md](2026/s4/261026b_initial_implementation.md) — 第一版：解析、安全存檔、配對音檔、API、UI；附 Rust 版刻意不同處。
  Keywords: src/transcript, session.rs, 409, token, 快捷鍵, IME, str::lines
- [2026/s4/261026c_mp3_seek_drift_fix.md](2026/s4/261026c_mp3_seek_drift_fix.md) — 無標頭 mp3 讓瀏覽器跳轉偏約 5 秒；補標頭 frame，固定位元率不放 TOC。
  Keywords: mp3, Xing, Info, TOC, Range, currentTime, src/audio
- [2026/s4/261026d_drag_drop_open.md](2026/s4/261026d_drag_drop_open.md) — 拖曳開檔：瀏覽器不給路徑，伺服器用名稱+大小+mtime 找。
  Keywords: open-dropped, locate, mdfind, text/uri-list
- [2026/s4/261027a_cross_platform_release_and_npm.md](2026/s4/261027a_cross_platform_release_and_npm.md) — 原版跨平台與 npm 發行；Rust 版改用 release.yml／install 腳本。
  Keywords: npm, @fhlnet, zenity, kdialog, PowerShell, filedlg.rs, macOS, Windows, Linux
- [2026/s4/261027b_windows_drop_locate_fallback.md](2026/s4/261027b_windows_drop_locate_fallback.md) — Windows 拖曳找不到：加全機走訪與略過清單。
  Keywords: locate, walk, UNC, AppData, Windows
- [2026/s4/261028a_windows_drop_deep_paths_parallel_walk.md](2026/s4/261028a_windows_drop_deep_paths_parallel_walk.md) — 7 層深找不到：深度 12、各根平行走訪。
  Keywords: locate, WIDE_DEPTH, thread::scope, Windows
- [2026/s4/261101a_recent_folders_first_and_cross_root_ambiguity.md](2026/s4/261101a_recent_folders_first_and_cross_root_ambiguity.md) — 先找最近資料夾；跨磁碟相同副本要報重複。
  Keywords: recent-dirs.json, locate/recent.rs, same-file, Ambiguous
- [2026/s4/261101b_pick_one_candidate_on_suspect_release.md](2026/s4/261101b_pick_one_candidate_on_suspect_release.md) — `／` 分隔的候選各給一顆按鈕。
  Keywords: suspects.ts, 疑似, 解除
- [2026/s4/261101c_edit_candidate_text_before_release.md](2026/s4/261101c_edit_candidate_text_before_release.md) — 右側清單直接改候選字再解除。
  Keywords: suspects.ts, drafts, 解除
- [2026/s4/261101d_new_project_bootstrap_prompt.md](2026/s4/261101d_new_project_bootstrap_prompt.md) — 開發作法整理成新專案 prompt；含沒移植的打包／npm 工具行為。
  Keywords: bootstrap, tools/release, tools/npmpack, SHA256SUMS, ai-log 規則
- [2026/s4/261102a_unify_n59_file_naming.md](2026/s4/261102a_unify_n59_file_naming.md) — 語料檔名統一成 `.orig.md` 慣例（沒改程式）。
  Keywords: 命名, -manual, -ver1, pair.rs
- [2026/s4/261102b_webvtt_intermediate_format_and_converter.md](2026/s4/261102b_webvtt_intermediate_format_and_converter.md) — WebVTT 中間格式與轉換器。
  Keywords: vtt, NOTE, status, export-vtt, duration.rs
- [2026/s4/261102c_vtt_open_edit_save_in_editor.md](2026/s4/261102c_vtt_open_edit_save_in_editor.md) — 直接開改存 `.vtt`，逐位元組 round-trip（v1.4.0 原版）。
  Keywords: parse_vtt_doc, ReadOnly, vttview.ts, X.vtt.review.json
- [2026/s4/261102d_switch_between_sibling_transcripts.md](2026/s4/261102d_switch_between_sibling_transcripts.md) — 同資料夾逐字稿清單切換（v1.5.0 原版）。
  Keywords: /api/siblings, /api/open-sibling, savePos
- [2026/s4/261102e_md_is_source_export_vtt.md](2026/s4/261102e_md_is_source_export_vtt.md) — 決定 `.md` 唯一來源，`.vtt` 由匯出產生。
  Keywords: vttexport.rs, /api/export-vtt, --force, status
- [2026/s4/261102f_prompt_tuning_for_proofreading.md](2026/s4/261102f_prompt_tuning_for_proofreading.md) — 量測初稿標記精確度並調整辨識 prompt。
  Keywords: 疑似, ／, prompt, 精確度
- [2026/s4/261228a_port_plan_go_to_rust.md](2026/s4/261228a_port_plan_go_to_rust.md) — 移植到 Rust 的規畫、階段與權限決定（v0.1.0）。
  Keywords: porting-plan.md, Level::Admin, testdata
- [2026/s4/261228b_port_core_transcript_audio_vttexport.md](2026/s4/261228b_port_core_transcript_audio_vttexport.md) — 移植 transcript／audio／vttexport，與 Go 版對照。
  Keywords: round-trip, Range, TRANSCRIPT_STUDIO_CORPUS, .gitattributes
- [2026/s4/261228c_port_session_api_auth_cli.md](2026/s4/261228c_port_session_api_auth_cli.md) — 移植 session、API、權限、命令列。
  Keywords: api.rs, 401, --no-open, TRANSCRIPT_STUDIO_OPEN, ApiError code
- [2026/s4/261228d_port_frontend_typescript.md](2026/s4/261228d_port_frontend_typescript.md) — 前端改 TypeScript，Chromium 實測。
  Keywords: web/src, Playwright, 409, draft, WebKit
- [2026/s4/261228e_port_locate_filedialog_dragdrop.md](2026/s4/261228e_port_locate_filedialog_dragdrop.md) — 移植找檔、選檔、拖曳；修 Spotlight 與 WebKit mtime。
  Keywords: locate, filedlg.rs, LocalOnly, kMDItemFSName, lastModified
- [2026/s4/261228f_port_verification_docs_e2e.md](2026/s4/261228f_port_verification_docs_e2e.md) — 新舊伺服器 34 篇無差異；e2e 可在 macOS 跑。
  Keywords: e2e-update.sh, XDG_CONFIG_HOME, HOME, Versions.md
- [2026/s4/261228g_fix_webkit_mp3_seek.md](2026/s4/261228g_fix_webkit_mp3_seek.md) — 修 WebKit 跳轉偏移：Info→Xing、單一異常 frame 視為固定位元率。
  Keywords: Safari, WebKit, mp3.rs, Xing, Info, TOC, 互相關
- [2026/s4/261228h_migrate_ai_logs.md](2026/s4/261228h_migrate_ai_logs.md) — 把原專案 ai-log 改寫進本專案。
  Keywords: ai-log, index.md
- [2026/s4/261228i_baseline_current_spec.md](2026/s4/261228i_baseline_current_spec.md) — 現行規格：格式、存檔、匯出、音檔、API、找檔、前端。
  Keywords: spec, baseline, API, regex, review.json, Xing, locate, export-vtt
- [2026/s4/261228j_make_logs_self_contained.md](2026/s4/261228j_make_logs_self_contained.md) — 紀錄附上原文全文，不再依賴原專案。
  Keywords: ai-log, sermon-proof
