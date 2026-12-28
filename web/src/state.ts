/** 目前開著的逐字稿與畫面狀態，各模組共用。 */

import { findSuspects, type Meta, type Suspect } from './vttview';

export interface Seg {
  id: number;
  startMs: number;
  time: string;
  body: string;
  endMs?: number;
  readOnly?: boolean;
}

export interface Review {
  segments: Record<string, boolean>;
  suspects: Record<string, boolean>;
}

/** `/api/state` 的回應。 */
export interface Snapshot {
  open: boolean;
  mdPath: string;
  mdName: string;
  audioPath: string;
  audioName: string;
  hasAudio: boolean;
  hasOrig: boolean;
  hash: string;
  format: string;
  meta: Meta[];
  segments: Seg[];
  review: Review | null;
}

export const state = {
  /** 伺服器最後一次回的狀態。 */
  s: null as Snapshot | null,
  /** 各段已存檔的內文。 */
  base: [] as string[],
  /** 段落 id → 還沒存的內文。 */
  edits: new Map<number, string>(),
  review: { segments: {}, suspects: {} } as Review,
  /** 各段的 DOM 列。 */
  rows: [] as HTMLDivElement[],
  /** 目前段落。 */
  cur: 0,
  /** 跳轉後，播放到 ms 之前固定停在 id（提前播放的那幾秒屬於上一段）。 */
  pin: null as { id: number; ms: number } | null,
  editingId: null as number | null,
};

export const textOf = (id: number) => state.edits.get(id) ?? state.base[id];

export function allSuspects(): (Suspect & { segId: number })[] {
  return (state.s?.segments ?? []).flatMap((seg) => findSuspects(textOf(seg.id)).map((s) => ({ ...s, segId: seg.id })));
}

export const READ_ONLY_HINT = '這一段含 WebVTT 標籤或未跳脫字元，本工具不編輯';
