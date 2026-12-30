/** `--dir` 資料夾的選檔視窗。沒指定 `--dir` 時按鈕不出現。 */

import { $, api, load, store } from './api';

interface Entry {
  name: string;
  kind: 'dir' | 'transcript' | 'draft' | 'audio';
  hasAudio: boolean;
  hasOrig: boolean;
  hasFinal: boolean;
}

interface Listing {
  root: string;
  dir: string;
  entries: Entry[];
}

/** 上次瀏覽到的子資料夾。 */
const DIR_KEY = 'browseDir';

const fetchDir = (dir: string) => api<Listing>(`/api/browse?dir=${encodeURIComponent(dir)}`);

let open: (path: string) => Promise<boolean>;
let seq = 0; // 丟掉比較舊的回應

function row(label: string, tag: string, onClick: () => void): HTMLLIElement {
  const li = document.createElement('li');
  const btn = document.createElement('button');
  btn.type = 'button';
  const name = document.createElement('span');
  name.textContent = label;
  const note = document.createElement('span');
  note.className = 'tag';
  note.textContent = tag;
  btn.append(name, note);
  btn.onclick = onClick;
  li.append(btn);
  return li;
}

function render({ root, dir, entries }: Listing) {
  $('browse-path').textContent = dir ? `${root} / ${dir}` : root;
  const join = (name: string) => (dir ? `${dir}/${name}` : name);
  const rows = entries.map((e) => {
    if (e.kind === 'dir') return row(`📁 ${e.name}`, '', () => void show(join(e.name)));
    const tags =
      e.kind === 'audio'
        ? ['音檔']
        : [
            e.kind === 'draft' && (e.hasFinal ? 'AI 初稿 → 開定稿' : 'AI 初稿'),
            !e.hasAudio && '無音檔',
            e.hasOrig && '已存過',
          ].filter(Boolean);
    return row(`${e.kind === 'audio' ? '🎵' : '📄'} ${e.name}`, tags.join(' · '), async () => {
      if (await open(join(e.name))) $<HTMLDialogElement>('browse-dialog').close();
    });
  });
  if (dir) rows.unshift(row('⬆ 上一層', '', () => void show(dir.split('/').slice(0, -1).join('/'))));
  if (!entries.length) {
    const li = document.createElement('li');
    li.className = 'muted';
    li.textContent = '這裡沒有逐字稿、音檔或子資料夾。';
    rows.push(li);
  }
  $('browse-list').replaceChildren(...rows);
}

async function show(dir: string) {
  const mine = ++seq;
  let listing: Listing;
  try {
    listing = await fetchDir(dir);
  } catch (e) {
    // 記住的子資料夾可能已經不在
    if (dir) return show('');
    $('browse-list').textContent = `讀取失敗：${(e as Error).message}`;
    return;
  }
  if (mine !== seq) return;
  store(DIR_KEY, listing.dir);
  render(listing);
}

function showDialog() {
  const dlg = $<HTMLDialogElement>('browse-dialog');
  if (!dlg.open) dlg.showModal();
  void show(load(DIR_KEY) ?? '');
}

export function setupBrowse(openFile: (path: string) => Promise<boolean>) {
  open = openFile;
  $('btnBrowse').onclick = showDialog;
  $('browse-close').onclick = () => $<HTMLDialogElement>('browse-dialog').close();
}

/** 問伺服器有沒有 `--dir`，有才顯示按鈕；`autoOpen` 時直接打開。未登入時什麼都不做。 */
export async function initBrowse(autoOpen: boolean) {
  const enabled = await fetchDir('').then(
    (l) => !!l.root,
    () => false,
  );
  $('btnBrowse').hidden = !enabled;
  if (enabled && autoOpen && !document.querySelector('dialog[open]')) showDialog();
}
