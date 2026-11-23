/**
 * Pointer moves batched to one per animation frame (feature 024, FR-007). Only the latest move
 * is sent; any other message first sends the pending move, so the server sees them in order and
 * never misses the last position before a release.
 */
export interface MoveBatcher<M> {
  /** Queues a move; the latest one is sent on the next frame. */
  move(message: M): void;
  /** Sends a message at once, after the pending move. */
  send(message: M): void;
  /** Sends the pending move now, if there is one. */
  flush(): void;
}

export function createMoveBatcher<M>(
  send: (message: M) => void,
  schedule: (run: () => void) => void = (run) => requestAnimationFrame(run),
): MoveBatcher<M> {
  let pending: M | null = null;
  let scheduled = false;
  const flush = () => {
    if (pending !== null) {
      const message = pending;
      pending = null;
      send(message);
    }
  };
  return {
    move(message) {
      pending = message;
      if (!scheduled) {
        scheduled = true;
        schedule(() => {
          scheduled = false;
          flush();
        });
      }
    },
    send(message) {
      flush();
      send(message);
    },
    flush,
  };
}
