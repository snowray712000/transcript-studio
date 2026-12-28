/** 和後端溝通、以及各模組共用的小工具。 */

/** 寫入操作（POST 等）一律帶這個標頭（防 CSRF），本機免登入時也要帶。 */
const REQUESTED = { 'X-Transcript-Studio-Requested': '1' };

export const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;

export class ApiError extends Error {
  constructor(
    message: string,
    readonly status: number,
    /** 後端給的代號，例如 `conflict`、`exists`。 */
    readonly code?: string,
  ) {
    super(message);
  }
}

/** 失敗時丟 [`ApiError`]，訊息取後端的 `{ error }`。 */
export async function api<T>(path: string, init?: RequestInit): Promise<T> {
  const r = await fetch(path, init);
  const text = await r.text();
  if (!r.ok) {
    let msg = `${r.status} ${r.statusText}`;
    let code: string | undefined;
    try {
      const body = JSON.parse(text) as { error?: string; code?: string };
      msg = body.error ?? msg;
      code = body.code;
    } catch {
      /* 不是 JSON */
    }
    throw new ApiError(msg, r.status, code);
  }
  try {
    return JSON.parse(text) as T;
  } catch {
    return text as unknown as T;
  }
}

function send<T>(method: string, path: string, body?: unknown): Promise<T> {
  return api<T>(path, {
    method,
    headers: { ...REQUESTED, ...(body === undefined ? {} : { 'Content-Type': 'application/json' }) },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
}
export const post = <T>(path: string, body?: unknown) => send<T>('POST', path, body);
export const put = <T>(path: string, body?: unknown) => send<T>('PUT', path, body);

export function store(key: string, val: string | null) {
  try {
    if (val === null) localStorage.removeItem(key);
    else localStorage.setItem(key, val);
  } catch {
    /* 無痕模式等：不存就算了 */
  }
}
export function load(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

let toastTimer = 0;
export function toast(msg: string) {
  const t = $('toast');
  t.textContent = msg;
  t.classList.add('show');
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => t.classList.remove('show'), 2200);
}
