/** 逐字稿畫面的整體流程：載入、切換、存檔、匯出、快捷鍵。 */

import { $, api, ApiError, post, toast } from './api';
import { buildList, endEdit, refreshAll, restoreDraft, saveDraft, setReview, startEdit } from './editor';
import { setupBrowse } from './browse';
import { audio, gotoSeg, nextSuspect, savePos, seekBy, setAudio, setupPlayer, stepSpeed, togglePlay } from './player';
import { allSuspects, state, type Snapshot } from './state';
import { drafts, renderSuspects } from './suspects';
import { metaSummary, metaText } from './vttview';

/** 換成伺服器給的狀態，丟掉畫面上的修改。 */
export function adopt(st: Snapshot) {
  state.editingId = null;
  state.s = st;
  state.base = st.segments.map((s) => s.body);
  state.edits.clear();
  drafts.clear();
  state.review = st.review ?? { segments: {}, suspects: {} };
  state.cur = 0;
  state.pin = null;
  $('fileName').textContent = st.open ? st.mdName : '尚未開啟檔案';
  $('meta').textContent = metaSummary(st.meta);
  $('meta').title = metaText(st.meta);
  $('btnExport').hidden = !(st.open && st.format === 'md');
  buildList();
  setAudio();
  restoreDraft();
  refreshAll();
  void refreshFiles();
}

/** 目前開著的檔案；讀取失敗回訊息。`login` 表示要先登入。 */
export async function loadState(onNeedLogin: () => void) {
  try {
    adopt(await api<Snapshot>('/api/state'));
  } catch (e) {
    const p = document.createElement('p');
    p.className = 'empty';
    if (e instanceof ApiError && e.status === 401) {
      p.textContent = '請先登入（右上角）才能看逐字稿。';
      onNeedLogin();
    } else p.textContent = '無法連到後端：' + (e as Error).message;
    $('list').replaceChildren(p);
  }
}

export const hasTranscript = () => !!state.s?.open;

export const confirmDiscard = () => !state.edits.size || confirm('有未存的修改，確定要放棄嗎？');

/** 只換了音檔：保留畫面上未存的修改。 */
export function adoptAudio(st: Snapshot) {
  state.s = st;
  setAudio();
}

async function pickTranscript() {
  if (!confirmDiscard()) return;
  savePos();
  audio.pause();
  try {
    const st = await post<Snapshot | { cancelled: true }>('/api/pick-md', {});
    if ('cancelled' in st) return;
    adopt(st);
    if (!st.hasAudio) toast('找不到對應的 mp3，請按「音檔」');
  } catch (e) {
    alert((e as Error).message);
  }
}

/** 從 `--dir` 資料夾選到的檔案。回傳是否成功。 */
async function openFile(path: string): Promise<boolean> {
  const isTranscript = /\.(md|vtt)$/i.test(path);
  if (isTranscript) {
    if (!confirmDiscard()) return false;
    savePos();
    audio.pause();
  } else if (!state.s?.open) {
    toast('請先開啟逐字稿');
    return false;
  }
  try {
    const st = await post<Snapshot>('/api/open-file', { path });
    if (!isTranscript) adoptAudio(st);
    else {
      adopt(st);
      if (!st.hasAudio) toast('找不到對應的 mp3，請按「資料夾」選音檔');
      else if (/\.orig\.(md|vtt)$/i.test(path)) toast(`已開啟 ${st.mdName}（AI 初稿保持不動）`);
    }
    return true;
  } catch (e) {
    if (!needsLogin(e)) alert((e as Error).message);
    return false;
  }
}

async function pickAudio() {
  if (!state.s?.open) return toast('請先開啟逐字稿');
  try {
    const st = await post<Snapshot | { cancelled: true }>('/api/pick-audio', {});
    if (!('cancelled' in st)) adoptAudio(st);
  } catch (e) {
    alert((e as Error).message);
  }
}

// ---------------------------------------------------------------- 同資料夾的逐字稿

interface Sibling {
  name: string;
  hasAudio: boolean;
  hasOrig: boolean;
  current: boolean;
}

let filesSeq = 0; // 丟掉比較舊的回應
async function refreshFiles() {
  const mine = ++filesSeq;
  const box = $('files');
  if (!state.s?.open) {
    box.hidden = true;
    return;
  }
  let list: Sibling[];
  try {
    list = await api<Sibling[]>('/api/siblings');
  } catch {
    return;
  }
  if (mine !== filesSeq) return;
  list.sort((a, b) => a.name.localeCompare(b.name, 'zh-Hant', { numeric: true }));
  const ul = $('fileList');
  ul.replaceChildren(
    ...list.map((f) => {
      const li = document.createElement('li');
      li.className = f.current ? 'cur' : '';
      li.title = f.current ? '目前開啟中' : '切換到 ' + f.name;
      const name = document.createElement('span');
      name.textContent = f.name;
      li.append(name);
      const tags = [/\.orig\.(md|vtt)$/i.test(f.name) && 'AI 初稿', !f.hasAudio && '無音檔', f.hasOrig && '已存過'].filter(Boolean);
      if (tags.length) {
        const t = document.createElement('span');
        t.className = 'tag' + (f.hasAudio ? '' : ' warn');
        t.textContent = tags.join(' · ');
        li.append(t);
      }
      if (!f.current) li.onclick = () => void openSibling(f.name);
      return li;
    }),
  );
  $('filesCount').textContent = `(${list.length})`;
  box.hidden = list.length < 2; // 沒有可切換的
  ul.querySelector('.cur')?.scrollIntoView({ block: 'nearest' });
}

async function openSibling(name: string) {
  if (!confirmDiscard()) return;
  // 先暫停，讓播放位置記在原本那份逐字稿名下
  savePos();
  audio.pause();
  try {
    const st = await post<Snapshot>('/api/open-sibling', { name });
    adopt(st);
    if (!st.hasAudio) toast('找不到對應的 mp3，請按「音檔」');
  } catch (e) {
    alert((e as Error).message);
  }
}

// ---------------------------------------------------------------- 存檔與匯出

let onUnauthorized = () => {};

/** 登入逾時或伺服器重啟：修改還留在畫面上，登入後可以再存。 */
function needsLogin(e: unknown): boolean {
  if (!(e instanceof ApiError && e.status === 401)) return false;
  toast('請重新登入；未存的修改還在');
  onUnauthorized();
  return true;
}

let saving = false;
async function save() {
  if (!state.s?.open || saving) return;
  if (!state.edits.size) return toast('沒有變更');
  const sent = [...state.edits];
  saving = true;
  try {
    const st = await post<Snapshot>('/api/save', {
      baseHash: state.s.hash,
      edits: sent.map(([id, text]) => ({ id, text })),
    });
    state.s = st;
    state.base = st.segments.map((s) => s.body);
    // 存檔途中又改過的段落要留著
    for (const [id, text] of sent) if (state.edits.get(id) === text) state.edits.delete(id);
    saveDraft();
    refreshAll();
    toast('已存檔');
  } catch (e) {
    if (needsLogin(e)) return;
    if (e instanceof ApiError && e.code === 'conflict') {
      if (confirm('磁碟上的檔案在載入後被外部改動過，無法安全存檔。\n要重新載入嗎？（會放棄畫面上未存的修改）')) {
        state.edits.clear();
        saveDraft();
        try {
          adopt(await post<Snapshot>('/api/reload', {}));
        } catch (err) {
          alert('重新載入失敗：' + (err as Error).message);
        }
      }
    } else alert('存檔失敗：' + (e as Error).message);
  } finally {
    saving = false;
  }
}

interface ExportResult {
  name: string;
  cues: number;
  replaced: boolean;
  unchanged: boolean;
}

/** `.md` 是唯一來源；這裡在旁邊寫出它的 `.vtt` 副本。 */
async function exportVtt() {
  if (!state.s?.open || state.s.format !== 'md') return;
  if (state.edits.size) return toast('請先存檔：匯出的是已存檔的版本');
  const status = prompt('匯出 .vtt。NOTE 的 status 要寫什麼？（由你宣告，工具不會自己判斷；例如 proofread）', 'proofread');
  if (status === null) return;
  const send = (overwrite: boolean) => post<ExportResult>('/api/export-vtt', { status, overwrite });
  try {
    let r: ExportResult;
    try {
      r = await send(false);
    } catch (e) {
      if (!(e instanceof ApiError && e.code === 'exists')) throw e;
      if (!confirm(e.message + '。要用目前的 .md 重新產生並取代它嗎？\n（若有人直接改過那個 .vtt，改動會消失）')) return;
      r = await send(true);
    }
    toast(r.unchanged ? `${r.name} 已是最新` : `${r.replaced ? '已更新' : '已匯出'} ${r.name}（${r.cues} 段）`);
  } catch (e) {
    if (!needsLogin(e)) alert('匯出失敗：' + (e as Error).message);
  }
}

// ---------------------------------------------------------------- 接線

function onKey(e: KeyboardEvent) {
  if (e.isComposing || e.keyCode === 229 || document.querySelector('dialog[open]')) return;
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 's') {
    e.preventDefault();
    void save();
    return;
  }
  if (/^(TEXTAREA|INPUT|SELECT|BUTTON)$/.test((e.target as HTMLElement).tagName)) return;
  if (e.metaKey || e.ctrlKey || e.altKey || !state.s?.open) return;
  const seg = state.s.segments[state.cur];
  const actions: Record<string, () => void> = {
    ' ': togglePlay,
    ArrowLeft: () => seekBy(-3),
    ArrowRight: () => seekBy(3),
    ArrowUp: () => gotoSeg(state.cur - 1),
    ArrowDown: () => gotoSeg(state.cur + 1),
    r: () => gotoSeg(state.cur, { play: true }),
    '[': () => stepSpeed(-1),
    ']': () => stepSpeed(1),
    Enter: () => seg && startEdit(state.cur),
    n: () => nextSuspect(allSuspects().filter((s) => !state.review.suspects[s.ms])),
    c: () => seg && setReview('segments', seg.startMs, !state.review.segments[seg.startMs]),
  };
  const act = actions[e.key.length === 1 ? e.key.toLowerCase() : e.key];
  if (!act) return;
  e.preventDefault();
  act();
}

export function setupTranscript(onNeedLogin: () => void) {
  onUnauthorized = onNeedLogin;
  setupPlayer();
  setupBrowse(openFile);
  $('btnOpen').onclick = () => void pickTranscript();
  $('btnAudio').onclick = () => void pickAudio();
  $('btnSave').onclick = () => {
    endEdit();
    void save();
  };
  $('btnExport').onclick = () => void exportVtt();
  $('onlyOpen').onchange = renderSuspects;
  document.addEventListener('keydown', onKey);
  // 按鈕點過後會留著焦點，空白鍵 / 方向鍵快捷鍵就被它吃掉
  document.addEventListener('click', (e) => {
    (e.target as Element).closest<HTMLElement>('button, input[type=checkbox], input[type=range], select')?.blur();
  });
  window.addEventListener('beforeunload', (e) => {
    savePos();
    if (state.edits.size) e.preventDefault();
  });
}
