/** 段落清單、就地編輯、勾選狀態與未存草稿。 */

import { $, load, put, store, toast } from './api';
import { fmtClock, gotoSeg, jumpToSuspect, seekBy, togglePlay } from './player';
import { isLocal } from './shell';
import { READ_ONLY_HINT, state, textOf, type Review } from './state';
import { renderSuspects } from './suspects';
import { findSuspects } from './vttview';

export function buildList() {
  const list = $('list');
  list.textContent = '';
  state.rows = [];
  const s = state.s;
  const empty = (msg: string) => {
    const p = document.createElement('p');
    p.className = 'empty';
    p.textContent = msg;
    list.append(p);
  };
  if (!s?.open) {
    return empty(
      isLocal()
        ? '按左上角「開啟」選擇逐字稿 (.md / .vtt)，或把檔案拖進來。'
        : '伺服器還沒有開啟逐字稿。請在那台機器上開啟，或啟動時指定檔案：transcript-studio 講道.md',
    );
  }
  if (!s.segments.length) {
    const what = s.format === 'vtt' ? '字幕 (cue)' : '以 [mm:ss.mmm] 開頭的段落';
    return empty(`這個檔案裡找不到${what}（內容原樣保留，不會被改動）。`);
  }
  for (const seg of s.segments) {
    const row = document.createElement('div');
    row.className = 'seg';
    row.id = 'seg-' + seg.id;

    const head = document.createElement('div');
    head.className = 'segHead';
    const t = document.createElement('button');
    t.className = 't';
    t.textContent = seg.time;
    t.title = '跳到本段並播放';
    t.onclick = () => gotoSeg(seg.id, { play: true });
    const lab = document.createElement('label');
    const cb = document.createElement('input');
    cb.type = 'checkbox';
    cb.onchange = () => setReview('segments', seg.startMs, cb.checked);
    lab.append(cb, ' 已校對');
    const rev = document.createElement('button');
    rev.className = 'revert';
    rev.textContent = '還原';
    rev.title = '放棄本段未存的修改';
    rev.hidden = true;
    rev.onclick = () => {
      if (state.editingId === seg.id) endEdit();
      state.edits.delete(seg.id);
      saveDraft();
      renderBody(seg.id);
      refreshAll();
    };
    head.append(t, lab, rev);

    const body = document.createElement('div');
    body.className = 'body';
    body.onclick = () => {
      if (!window.getSelection()?.isCollapsed) return; // 使用者正在選字複製
      state.cur = seg.id;
      if (seg.readOnly) return toast(READ_ONLY_HINT);
      startEdit(seg.id);
    };

    row.append(head, body);
    list.append(row);
    state.rows[seg.id] = row;
    renderBody(seg.id);
  }
}

export function renderBody(id: number) {
  const el = state.rows[id].querySelector<HTMLDivElement>('.body')!;
  const text = textOf(id);
  el.textContent = '';
  let pos = 0;
  for (const s of findSuspects(text)) {
    if (s.index > pos) el.append(text.slice(pos, s.index));
    const mark = document.createElement('mark');
    mark.className = 'sus' + (state.review.suspects[s.ms] ? ' done' : '');
    mark.textContent = s.raw;
    mark.title = '點一下回聽 ' + fmtClock(s.ms / 1000, true);
    mark.onclick = (e) => {
      e.stopPropagation();
      jumpToSuspect(s.ms, id);
    };
    el.append(mark);
    pos = s.index + s.raw.length;
  }
  if (pos < text.length) el.append(text.slice(pos));
}

export const renderAllBodies = () => state.s?.segments.forEach((seg) => renderBody(seg.id));

function renderDirty() {
  const n = state.edits.size;
  const s = state.s;
  $('dirty').textContent = n ? `● 未存 ${n} 段` : s?.hasOrig ? `已有 .orig.${s.format} 備份` : '';
  document.title = s?.open ? (n ? '● ' : '') + s.mdName : 'transcript-studio';
}

export function refreshAll() {
  renderDirty();
  if (!state.s?.open) {
    $('progress').textContent = '';
    $('suspects').textContent = '';
    return;
  }
  for (const seg of state.s.segments) {
    const row = state.rows[seg.id];
    if (!row) continue;
    row.classList.toggle('edited', state.edits.has(seg.id));
    row.classList.toggle('active', seg.id === state.cur);
    const done = !!state.review.segments[seg.startMs];
    row.classList.toggle('done', done);
    row.querySelector<HTMLInputElement>('input[type=checkbox]')!.checked = done;
    row.querySelector<HTMLButtonElement>('.revert')!.hidden = !state.edits.has(seg.id);
  }
  renderSuspects();
}

let reviewTimer = 0;
export function setReview(kind: keyof Review, key: number, on: boolean) {
  if (on) state.review[kind][key] = true;
  else delete state.review[kind][key];
  clearTimeout(reviewTimer);
  reviewTimer = window.setTimeout(() => {
    put('/api/review', state.review).catch((e: Error) => toast('勾選狀態未能儲存：' + e.message));
  }, 400);
  renderAllBodies(); // 存疑處的顏色
  refreshAll();
}

// ---------------------------------------------------------------- 編輯

export function setText(id: number, text: string) {
  if (text === state.base[id]) state.edits.delete(id);
  else state.edits.set(id, text);
  saveDraft();
}

function autosize(ta: HTMLTextAreaElement) {
  ta.style.height = 'auto';
  ta.style.height = ta.scrollHeight + 2 + 'px';
}

export function startEdit(id: number) {
  if (state.editingId === id || !state.s || state.s.segments[id].readOnly) return;
  endEdit();
  const row = state.rows[id];
  const view = row.querySelector<HTMLDivElement>('.body')!;
  const ta = document.createElement('textarea');
  ta.className = 'editor';
  ta.rows = 1;
  ta.value = textOf(id);
  ta.spellcheck = false;
  view.hidden = true;
  view.after(ta);
  state.editingId = id;
  ta.oninput = () => {
    setText(id, ta.value);
    autosize(ta);
    row.classList.toggle('edited', state.edits.has(id));
    row.querySelector<HTMLButtonElement>('.revert')!.hidden = !state.edits.has(id);
    renderDirty();
    renderSuspects();
  };
  ta.onkeydown = onEditKey;
  ta.onblur = () => {
    if (state.editingId === id) endEdit();
  };
  autosize(ta);
  ta.focus();
  ta.setSelectionRange(ta.value.length, ta.value.length);
}

export function endEdit() {
  const id = state.editingId;
  if (id === null) return;
  state.editingId = null;
  const row = state.rows[id];
  row.querySelector('textarea')?.remove();
  row.querySelector<HTMLDivElement>('.body')!.hidden = false;
  renderBody(id);
  refreshAll();
}

function moveEdit(delta: number) {
  const id = Math.min(state.s!.segments.length - 1, Math.max(0, state.editingId! + delta));
  endEdit();
  gotoSeg(id);
  startEdit(id);
}

function onEditKey(e: KeyboardEvent) {
  if (e.isComposing || e.keyCode === 229) return; // 輸入法組字中
  const meta = e.metaKey || e.ctrlKey;
  const actions: Record<string, () => void> = meta
    ? { Enter: endEdit, ArrowUp: () => moveEdit(-1), ArrowDown: () => moveEdit(1), '[': () => seekBy(-3), ']': () => seekBy(3) }
    : { Enter: () => {}, Escape: togglePlay }; // 段落維持單一段：Enter 不換行
  const act = actions[e.key];
  if (!act) return;
  e.preventDefault();
  act();
}

// ---------------------------------------------------------------- 草稿（分頁當掉、誤關時救回；不是存檔）

const draftKey = () => 'draft:' + state.s!.mdPath;

export function saveDraft() {
  if (!state.s?.open) return;
  store(draftKey(), state.edits.size ? JSON.stringify({ hash: state.s.hash, edits: [...state.edits] }) : null);
}

/** 草稿的基準和目前磁碟內容相同才問要不要還原。 */
export function restoreDraft() {
  if (!state.s?.open) return;
  const raw = load(draftKey());
  if (!raw) return;
  try {
    const d = JSON.parse(raw) as { hash: string; edits: [number, string][] };
    if (d.hash === state.s.hash && d.edits.length && confirm(`發現 ${d.edits.length} 段未存的草稿，要還原嗎？`)) {
      for (const [id, text] of d.edits) if (id < state.base.length) setText(id, text);
      renderAllBodies();
      return;
    }
  } catch {
    /* 壞掉的草稿 */
  }
  store(draftKey(), null);
}
