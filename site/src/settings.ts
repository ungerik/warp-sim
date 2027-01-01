import { createContext, useContext, useEffect, useState } from 'react';

// Only mounted pages own the address. Embedded figures leave their host URL alone.
// Keep the opening query stable while independent figures load asynchronously.
export const PageQuery = createContext<URLSearchParams | null>(null);

type Scalar = string | number | boolean;
export type Fields = Record<string, Scalar>;
export type Choices = Record<string, readonly Scalar[]>;

export function readFields<T extends Fields>(
  query: URLSearchParams | null, prefix: string, defaults: T, choices: Choices = {},
): T {
  const values: Fields = { ...defaults };
  for (const [key, fallback] of Object.entries(defaults)) {
    const raw = query?.get(prefix + key);
    if (!raw?.trim()) continue;
    let value: Scalar;
    if (typeof fallback === 'boolean') {
      if (!['true', 'false', '1', '0'].includes(raw)) continue;
      value = raw === 'true' || raw === '1';
    } else if (typeof fallback === 'number') {
      value = Number(raw);
      if (!Number.isFinite(value)) continue;
    } else {
      if (!choices[key]) continue;
      value = raw;
    }
    if (!choices[key] || choices[key].includes(value)) values[key] = value;
  }
  return values as T;
}

export function writeFields(params: URLSearchParams, prefix: string, defaults: Fields, values: Fields) {
  for (const [key, fallback] of Object.entries(defaults)) {
    const value = values[key];
    if (value === fallback || value === undefined) params.delete(prefix + key);
    else params.set(prefix + key, String(value));
  }
}

// Batch sibling effects and limit History API calls during continuous drags/playback.
const pending = new Map<string, (params: URLSearchParams) => void>();
let timer: number | undefined;
// Allow quick successive edits, but slow sustained playback before browsers
// start rejecting history writes. Keep only the latest value for each owner.
let lastWrite = -Infinity;
let burst = 0;
let currentSearch: string | undefined;

// Section links create history entries. Back and Forward move between
// sections without undoing edits made since the section was visited.
export function keepSettingsOnNavigation() {
  currentSearch = location.search;
  window.addEventListener('popstate', restoreSearch);
}

function restoreSearch() {
  if (currentSearch !== undefined && location.search !== currentSearch) {
    history.replaceState(history.state, '', location.pathname + currentSearch + location.hash);
  }
}

export function updateQuery(owner: string, edit: (params: URLSearchParams) => void) {
  pending.set(owner, edit);
  if (timer !== undefined) return;
  const now = performance.now();
  const interval = burst < 8 ? 50 : 400;
  timer = window.setTimeout(() => {
    timer = undefined;
    const url = new URL(location.href);
    const before = url.searchParams.toString();
    for (const apply of pending.values()) apply(url.searchParams);
    pending.clear();
    if (url.searchParams.toString() !== before) {
      history.replaceState(history.state, '', url);
      currentSearch = url.search;
      const written = performance.now();
      burst = Math.max(0, burst - (written - lastWrite) / 400) + 1;
      lastWrite = written;
    }
  }, Math.max(0, lastWrite + interval - now));
}

export function useSetting<T extends Scalar>(
  key: string, fallback: T, allowed?: readonly T[] | ((value: T) => boolean),
) {
  const query = useContext(PageQuery);
  const state = useState<T>(() => {
    const choices = typeof allowed === 'function' || !allowed ? {} : { [key]: allowed };
    const value = readFields(query, '', { [key]: fallback }, choices)[key];
    return typeof allowed === 'function' && !allowed(value) ? fallback : value;
  });
  const [value] = state;
  useEffect(() => {
    if (query) updateQuery(key, (params) => writeFields(params, '', { [key]: fallback }, { [key]: value }));
  }, [query, key, fallback, value]);
  return state;
}
