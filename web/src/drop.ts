/**
 * 拖曳開檔。頁面看不到拖進來的檔案路徑，所以送名稱、大小、修改時間（加上瀏覽器肯給的
 * `file://` URI），由伺服器找出是哪一個檔。
 */

import { post, toast } from './api';
import { savePos } from './player';
import { isLocal } from './shell';
import type { Snapshot } from './state';
import { adopt, adoptAudio, confirmDiscard } from './transcript';

const TRANSCRIPT_EXT = /\.(md|vtt)$/i;

async function openDropped(files: File[], uris: string[]) {
  files = files.filter((f) => f.name);
  if (!files.length) return;
  const transcript = files.some((f) => TRANSCRIPT_EXT.test(f.name));
  if (transcript && !confirmDiscard()) return;
  if (transcript) savePos();
  try {
    const st = await post<Snapshot>('/api/open-dropped', {
      files: files.map((f) => ({ name: f.name, size: f.size, mtimeMs: f.lastModified })),
      uris,
    });
    if (!transcript) return adoptAudio(st);
    adopt(st);
    if (!st.hasAudio) toast('找不到對應的 mp3，請按「音檔」或一起拖入');
  } catch (e) {
    alert((e as Error).message);
  }
}

const hasFiles = (e: DragEvent) => !!e.dataTransfer && [...e.dataTransfer.types].includes('Files');

export function setupDrop() {
  let depth = 0;
  const done = () => {
    depth = 0;
    document.body.classList.remove('dropping');
  };
  // 不管是不是本機都要 preventDefault，否則瀏覽器會直接打開 / 播放那個檔案、離開本頁
  const on = (type: 'dragenter' | 'dragover' | 'dragleave' | 'drop', handler: (e: DragEvent) => void) =>
    document.addEventListener(type, (e) => {
      if (!hasFiles(e)) return;
      e.preventDefault();
      handler(e);
    });
  on('dragenter', () => {
    depth++;
    if (isLocal()) document.body.classList.add('dropping');
  });
  on('dragover', (e) => (e.dataTransfer!.dropEffect = isLocal() ? 'copy' : 'none'));
  on('dragleave', () => {
    if (--depth <= 0) done();
  });
  on('drop', (e) => {
    done();
    if (!isLocal()) return toast('拖曳開檔只能在伺服器本機使用');
    if (document.querySelector('dialog[open]')) return;
    const uris = (e.dataTransfer!.getData('text/uri-list') || '').split(/\r?\n/).filter((l) => l && !l.startsWith('#'));
    void openDropped([...e.dataTransfer!.files], uris);
  });
}
