/** 音檔播放與跳轉。 */

import { $, load, store, toast } from './api';
import { state } from './state';
import { cueIndexAt } from './vttview';

export const audio = $<HTMLAudioElement>('audio');
export const SPEEDS = [0.75, 1, 1.25, 1.5, 2];
let speed = 1;
let loadedAudio = '';
let raf = 0;

const pad = (n: number | string, w = 2) => String(n).padStart(w, '0');

export function fmtClock(sec: number, frac: boolean): string {
  sec = Math.max(0, sec || 0);
  const m = Math.floor(sec / 60);
  const s = sec - m * 60;
  return `${pad(m)}:${frac ? pad(s.toFixed(1), 4) : pad(Math.floor(s))}`;
}

const leadSec = () => Number($<HTMLSelectElement>('lead').value) || 0;

export function setAudio() {
  const s = state.s;
  const has = !!s?.hasAudio;
  $('noAudio').hidden = !(s?.open && !has);
  for (const id of ['btnPrev', 'btnBack', 'btnPlay', 'btnFwd', 'btnNext', 'btnReplay', 'seek']) {
    $<HTMLButtonElement>(id).disabled = !has;
  }
  if (!s || !has) {
    if (loadedAudio) {
      audio.removeAttribute('src');
      audio.load();
    }
    loadedAudio = '';
    return;
  }
  if (loadedAudio !== s.audioPath) {
    loadedAudio = s.audioPath;
    // p 只用來讓瀏覽器在換檔時不沿用舊的快取
    audio.src = `/api/audio?p=${encodeURIComponent(s.audioPath)}`;
    audio.load();
  }
  applySpeed();
}

function applySpeed() {
  audio.playbackRate = speed;
  audio.preservesPitch = true;
  for (const b of $('speeds').children as HTMLCollectionOf<HTMLElement>) {
    b.classList.toggle('on', Number(b.dataset.v) === speed);
  }
}

function setSpeed(v: number) {
  speed = v;
  store('speed', String(v));
  applySpeed();
}

/** 調慢 (-1) 或調快 (+1) 一格。 */
export function stepSpeed(delta: number) {
  setSpeed(SPEEDS[Math.min(SPEEDS.length - 1, Math.max(0, SPEEDS.indexOf(speed) + delta))]);
}

export function togglePlay() {
  if (!state.s?.hasAudio) return;
  if (audio.paused) audio.play().catch(() => {});
  else audio.pause();
}

const segAt = (ms: number) => Math.max(0, cueIndexAt(state.s?.segments ?? [], ms));

function seekToMs(ms: number, id: number) {
  state.pin = { id, ms };
  audio.currentTime = Math.max(0, ms / 1000 - leadSec());
  setCur(id, true);
  updateUI();
}

export function gotoSeg(id: number, { play = false } = {}) {
  const segs = state.s?.segments;
  if (!segs?.length) return;
  id = Math.min(segs.length - 1, Math.max(0, id));
  if (state.s!.hasAudio) {
    seekToMs(segs[id].startMs, id);
    if (play) audio.play().catch(() => {});
  } else setCur(id, true);
}

export function jumpToSuspect(ms: number, segId: number) {
  if (!state.s?.hasAudio) return toast('沒有音檔');
  seekToMs(ms, segId);
  audio.play().catch(() => {});
  const row = state.rows[segId];
  if (!row) return;
  row.classList.add('flash');
  setTimeout(() => row.classList.remove('flash'), 900);
}

/** 下一個未確認的存疑處（到尾端就回到第一個）。 */
export function nextSuspect(open: { ms: number; segId: number }[]) {
  if (!open.length) return toast('沒有未確認的存疑處');
  const now = audio.currentTime * 1000;
  const next = open.find((s) => s.ms > now + 500 + leadSec() * 1000) ?? open[0];
  jumpToSuspect(next.ms, next.segId);
}

export function seekBy(sec: number) {
  if (!state.s?.hasAudio) return;
  state.pin = null;
  audio.currentTime = Math.min(audio.duration || Infinity, Math.max(0, audio.currentTime + sec));
  updateUI();
}

function setCur(id: number, force: boolean) {
  const changed = id !== state.cur;
  state.cur = id;
  if (!changed && !force) return;
  state.rows.forEach((r, i) => r.classList.toggle('active', i === id));
  const row = state.rows[id];
  if (row && (force || state.editingId === null)) {
    const r = row.getBoundingClientRect();
    if (r.top < $('bar').offsetHeight + 8 || r.bottom > window.innerHeight - 8) {
      row.scrollIntoView({ block: 'center', behavior: 'smooth' });
    }
  }
}

function updateUI() {
  if (!state.s?.hasAudio) return;
  const t = audio.currentTime;
  const ms = t * 1000;
  if (state.pin && ms >= state.pin.ms) state.pin = null;
  if (state.s.segments.length) setCur(state.pin ? state.pin.id : segAt(ms), false);
  $('cur').textContent = fmtClock(t, true);
  const seek = $<HTMLInputElement>('seek');
  if (isFinite(audio.duration)) {
    $('dur').textContent = fmtClock(audio.duration, false);
    seek.max = String(audio.duration);
  }
  if (document.activeElement !== seek) seek.value = String(t);
}

/** 記住播放位置（每個逐字稿各一個）。 */
export function savePos() {
  if (state.s?.open && state.s.hasAudio) store('pos:' + state.s.mdPath, String(audio.currentTime));
}

export function setupPlayer() {
  const loop = () => {
    updateUI();
    if (!audio.paused) raf = requestAnimationFrame(loop);
  };
  audio.addEventListener('play', () => {
    $('btnPlay').textContent = '⏸ 暫停';
    cancelAnimationFrame(raf);
    raf = requestAnimationFrame(loop);
  });
  audio.addEventListener('pause', () => {
    $('btnPlay').textContent = '▶ 播放';
    savePos();
  });
  audio.addEventListener('ended', () => ($('btnPlay').textContent = '▶ 播放'));
  audio.addEventListener('timeupdate', updateUI);
  audio.addEventListener('seeked', updateUI);
  audio.addEventListener('loadedmetadata', () => {
    applySpeed();
    const p = Number(load('pos:' + state.s?.mdPath));
    if (p > 0 && p < audio.duration) {
      audio.currentTime = p;
      if (state.s?.segments.length) setCur(segAt(p * 1000), true);
    }
    updateUI();
  });
  audio.addEventListener('error', () => audio.getAttribute('src') && toast('音檔載入失敗'));

  $('btnPlay').onclick = togglePlay;
  $('btnBack').onclick = () => seekBy(-3);
  $('btnFwd').onclick = () => seekBy(3);
  $('btnPrev').onclick = () => gotoSeg(state.cur - 1);
  $('btnNext').onclick = () => gotoSeg(state.cur + 1);
  $('btnReplay').onclick = () => gotoSeg(state.cur, { play: true });
  const seek = $<HTMLInputElement>('seek');
  seek.oninput = () => {
    state.pin = null;
    audio.currentTime = Number(seek.value);
    updateUI();
  };
  const lead = $<HTMLSelectElement>('lead');
  lead.onchange = () => store('lead', lead.value);
  const ld = load('lead');
  if (ld !== null && [...lead.options].some((o) => o.value === ld)) lead.value = ld;

  const sp = Number(load('speed'));
  if (SPEEDS.includes(sp)) speed = sp;
  for (const v of SPEEDS) {
    const b = document.createElement('button');
    b.textContent = v + '×';
    b.dataset.v = String(v);
    b.onclick = () => setSpeed(v);
    $('speeds').append(b);
  }
  applySpeed();
}
