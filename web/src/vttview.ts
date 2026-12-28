/**
 * 逐字稿的顯示 / 查找用純函式。不碰 DOM、fetch、`/api`，只有 `<audio>` 和一個 .vtt 的靜態頁也能用
 * （TextTrack 的 cue 先轉成 `{ startMs }`）。
 */

export interface Meta {
  Key: string;
  Value: string;
}

export interface Suspect {
  raw: string;
  text: string;
  ms: number;
  index: number;
}

// 辨識流程寫的標記：[疑似：詞，mm:ss.mmm]。詞本身可能含逗號，所以靠結尾的時間定位。
const SUSPECT_SRC = '\\[疑似[：:]([\\s\\S]*?)[，,](\\d+(?::\\d{1,3}){1,2}\\.\\d{3})\\]';

/** "mm:ss.mmm" 或 "h:mm:ss.mmm" → 毫秒。 */
export function parseTimeMs(str: string): number {
  const [hms, ms] = str.split('.');
  return hms.split(':').reduce((a, p) => a * 60 + Number(p), 0) * 1000 + Number(ms);
}

/** 最後一個 startMs <= ms 的 cue 索引；第一個之前是 -1。cues 要依 startMs 排序。 */
export function cueIndexAt(cues: readonly { startMs: number }[], ms: number): number {
  let lo = 0;
  let hi = cues.length - 1;
  let ans = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (cues[mid].startMs <= ms) {
      ans = mid;
      lo = mid + 1;
    } else hi = mid - 1;
  }
  return ans;
}

const metaGet = (meta: readonly Meta[], key: string) => meta.find((x) => x.Key === key)?.Value ?? '';

/** "雅各書 (N59) 5:10–11 · 講員"；沒有這些欄位就是空字串。 */
export function metaSummary(meta: readonly Meta[]): string {
  const place = [metaGet(meta, 'book'), metaGet(meta, 'passage')].filter(Boolean).join(' ');
  return [place, metaGet(meta, 'speaker')].filter(Boolean).join(' · ');
}

/** 每一行 "key: value"，給 tooltip 用。 */
export const metaText = (meta: readonly Meta[]) => meta.map((x) => `${x.Key}: ${x.Value}`).join('\n');

export function findSuspects(text: string): Suspect[] {
  return [...text.matchAll(new RegExp(SUSPECT_SRC, 'g'))].map((m) => ({
    raw: m[0],
    text: m[1],
    ms: parseTimeMs(m[2]),
    index: m.index,
  }));
}
