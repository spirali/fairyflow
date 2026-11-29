import { afterEach, describe, expect, it, vi } from "vitest";
import { connectPresent } from "./presentClient";

/** A socket that opens only when the test says so. */
class FakeSocket {
  static OPEN = 1;
  static last: FakeSocket;
  readyState = 0;
  sent: unknown[] = [];
  onopen: (() => void) | null = null;
  constructor() {
    FakeSocket.last = this;
  }
  send(data: string) {
    this.sent.push(JSON.parse(data));
  }
  open() {
    this.readyState = FakeSocket.OPEN;
    this.onopen?.();
  }
}

afterEach(() => vi.unstubAllGlobals());

describe("connectPresent", () => {
  it("tells a socket that opens late the latest size, and nothing else sent before", () => {
    vi.stubGlobal("WebSocket", FakeSocket);
    vi.stubGlobal("location", { host: "localhost" });
    const connection = connectPresent("key", { canvas: () => null, onMessage: () => {}, onClosed: () => {} });
    connection.send({ type: "viewport", width: 100, height: 50, dpr: 1 });
    connection.send({ type: "next" });
    connection.send({ type: "viewport", width: 200, height: 100, dpr: 2 });
    expect(FakeSocket.last.sent).toEqual([]);
    FakeSocket.last.open();
    expect(FakeSocket.last.sent).toEqual([{ type: "viewport", width: 200, height: 100, dpr: 2 }]);
  });
});
