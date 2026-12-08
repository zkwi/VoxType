import { describe, expect, it, vi } from "vitest";
import { disposeNativeEventController } from "./nativeEventController.svelte";

describe("disposeNativeEventController", () => {
  it("disposes all fulfilled listeners even when one registration fails or one disposer throws", async () => {
    const disposeFirst = vi.fn();
    const disposeThrowing = vi.fn(() => {
      throw new Error("already unsubscribed");
    });
    const disposeLast = vi.fn();

    await disposeNativeEventController([
      Promise.resolve(disposeFirst),
      Promise.reject(new Error("listen failed")),
      Promise.resolve(disposeThrowing),
      Promise.resolve(disposeLast),
    ]);

    expect(disposeFirst).toHaveBeenCalledTimes(1);
    expect(disposeThrowing).toHaveBeenCalledTimes(1);
    expect(disposeLast).toHaveBeenCalledTimes(1);
  });
});
