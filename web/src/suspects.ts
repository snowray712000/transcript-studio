/** 右側「存疑處」清單。 */

import { $, toast } from './api';
import { refreshAll, renderBody, setReview, setText } from './editor';
import { fmtClock, jumpToSuspect } from './player';
import { allSuspects, READ_ONLY_HINT, state, textOf } from './state';
import type { Suspect } from './vttview';

/** 欄位裡改到一半的候選字（ms → 文字），重畫清單時保留。 */
export const drafts = new Map<number, string>();

type Item = Suspect & { segId: number };

/** 把標記換成 `replacement`（需再存檔）。 */
function removeSuspect(s: Item, replacement: string) {
  if (state.s!.segments[s.segId].readOnly) return toast(READ_ONLY_HINT);
  const text = textOf(s.segId);
  const i = text.indexOf(s.raw);
  if (i < 0) return;
  drafts.delete(s.ms);
  setText(s.segId, text.slice(0, i) + replacement + text.slice(i + s.raw.length));
  const ta = state.rows[s.segId].querySelector('textarea');
  if (state.editingId === s.segId && ta) ta.value = textOf(s.segId);
  renderBody(s.segId);
  refreshAll();
}

function item(s: Item, done: boolean): HTMLLIElement {
  const li = document.createElement('li');
  li.className = done ? 'done' : '';
  const cb = document.createElement('input');
  cb.type = 'checkbox';
  cb.checked = done;
  cb.title = '已確認（工具不會自動勾選）';
  cb.onclick = (e) => e.stopPropagation();
  cb.onchange = () => setReview('suspects', s.ms, cb.checked);
  const st = document.createElement('div');
  st.className = 'st';
  const ts = document.createElement('div');
  ts.className = 'ts mono';
  ts.textContent = fmtClock(s.ms / 1000, true);
  // 候選字可以直接在這裡改，再按「解除」把改好的字放回段落
  const word = document.createElement('input');
  word.type = 'text';
  word.className = 'word';
  word.value = drafts.get(s.ms) ?? s.text;
  word.title = '可直接在這裡修正候選字，再按「解除」（Enter 亦可）';
  word.onclick = (e) => e.stopPropagation();
  word.oninput = () => drafts.set(s.ms, word.value);
  word.onkeydown = (e) => {
    if (e.key === 'Enter' && !e.isComposing) {
      e.preventDefault();
      removeSuspect(s, word.value);
    }
  };
  st.append(ts, word);
  const un = document.createElement('button');
  un.className = 'un';
  un.textContent = '解除';
  un.title = '把 [疑似：詞，時間] 換成欄位裡的文字（需再存檔）';
  un.onclick = (e) => {
    e.stopPropagation();
    removeSuspect(s, word.value);
  };
  li.append(cb, st, un);
  // 多個候選以全形斜線分隔（決志／覺知）：可以只留一個
  const options = s.text.split('／').filter(Boolean);
  if (options.length > 1) {
    const box = document.createElement('div');
    box.className = 'opts';
    for (const o of options) {
      const b = document.createElement('button');
      b.className = 'opt';
      b.textContent = o;
      b.title = `只用這個：把 [疑似：…] 換成「${o}」（需再存檔）`;
      b.onclick = (e) => {
        e.stopPropagation();
        removeSuspect(s, o);
      };
      box.append(b);
    }
    li.append(box);
    un.title = '換成欄位裡的文字（預設為全部候選都保留，可先修改；需再存檔）';
  }
  li.onclick = () => jumpToSuspect(s.ms, s.segId);
  return li;
}

export function renderSuspects() {
  if (!state.s?.open) return;
  const list = $('suspects');
  const all = allSuspects();
  const done = (s: Item) => !!state.review.suspects[s.ms];
  const segDone = state.s.segments.filter((s) => state.review.segments[s.startMs]).length;
  $('progress').textContent =
    `已校對 ${segDone}/${state.s.segments.length} 段 · 存疑已確認 ${all.filter(done).length}/${all.length}`;
  const onlyOpen = $<HTMLInputElement>('onlyOpen').checked;
  const shown = all.filter((s) => !(onlyOpen && done(s)));
  list.replaceChildren(...shown.map((s) => item(s, done(s))));
  if (!shown.length) {
    const li = document.createElement('li');
    li.className = 'none';
    li.textContent = all.length ? '全部已確認' : '沒有存疑標記';
    list.append(li);
  }
}
