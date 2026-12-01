/** Reads a remembered value, or null when storage is unavailable or empty. */
export function remembered(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

/** Remembers a value when storage is available. */
export function remember(key: string, value: string) {
  try { localStorage.setItem(key, value); } catch { /* Storage is optional. */ }
}

/** Forgets a remembered value when storage is available. */
export function forget(key: string) {
  try { localStorage.removeItem(key); } catch { /* Storage is optional. */ }
}
