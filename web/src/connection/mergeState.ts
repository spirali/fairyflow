/**
 * The fields of a new message whose value differs from what the store has (feature 024,
 * FR-009a). Unchanged fields keep their old objects, so components that read them don't redraw.
 */
export function changedFields<T extends Record<string, unknown>>(current: Partial<T>, next: T): Partial<T> {
  const changed: Partial<T> = {};
  for (const key of Object.keys(next) as (keyof T)[]) {
    if (!sameValue(current[key], next[key])) changed[key] = next[key];
  }
  return changed;
}

/** `next`, with every entry that did not change kept as the object `current` holds. */
export function keepEntries<T>(current: Record<string, T>, next: Record<string, T>): Record<string, T> {
  return Object.fromEntries(
    Object.entries(next).map(([key, value]) => [
      key,
      sameValue(current[key], value) ? current[key] : value,
    ]),
  );
}

/**
 * `next`, with every part that equals the same part of `current` kept as `current`'s object, and
 * `current` itself when nothing changed. A message the server resends whole on every frame then
 * redraws only the components whose part of it changed.
 */
export function keepShared<T>(current: T, next: T): T {
  if (sameValue(current, next)) return current;
  if (typeof current !== "object" || typeof next !== "object" || current === null || next === null) {
    return next;
  }
  if (Array.isArray(current) && Array.isArray(next)) {
    return next.map((value, i) => (i < current.length ? keepShared(current[i], value) : value)) as T;
  }
  if (Array.isArray(current) || Array.isArray(next)) return next;
  const before = current as Record<string, unknown>;
  return Object.fromEntries(
    Object.entries(next as Record<string, unknown>).map(([key, value]) => [
      key,
      key in before ? keepShared(before[key], value) : value,
    ]),
  ) as T;
}

/** Deep equality for the plain JSON values the server sends. */
function sameValue(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  if (Array.isArray(a) && Array.isArray(b)) {
    return a.length === b.length && a.every((value, i) => sameValue(value, b[i]));
  }
  const ka = Object.keys(a);
  const kb = Object.keys(b);
  if (ka.length !== kb.length) return false;
  return ka.every((key) => sameValue((a as Record<string, unknown>)[key], (b as Record<string, unknown>)[key]));
}
