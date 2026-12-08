import { describe, expect, it, vi } from "vitest";
import { copyRecoveryTextWithFallback } from "./recoveryClipboard";

describe("recovery clipboard fallback", () => {
  it("uses backend copy_recovery_text first and skips browser fallback on success", async () => {
    const tryBackendCopy = vi.fn(async () => true);
    const tryBrowserCopy = vi.fn(async () => {});

    const copied = await copyRecoveryTextWithFallback({
      text: "recovered transcript",
      tryBackendCopy,
      tryBrowserCopy,
    });

    expect(copied).toBe(true);
    expect(tryBackendCopy).toHaveBeenCalledTimes(1);
    expect(tryBrowserCopy).not.toHaveBeenCalled();
  });

  it("falls back to browser clipboard when backend copy fails or returns false", async () => {
    const onError = vi.fn();
    const tryBrowserCopy = vi.fn(async () => {});

    const copied = await copyRecoveryTextWithFallback({
      text: "recovered transcript",
      tryBackendCopy: async () => {
        throw new Error("OpenClipboard Access Denied");
      },
      tryBrowserCopy,
      onError,
    });

    expect(copied).toBe(true);
    expect(onError).toHaveBeenCalledWith("backend", expect.any(Error));
    expect(tryBrowserCopy).toHaveBeenCalledWith("recovered transcript");
  });

  it("returns false when both backend and browser copy fail", async () => {
    const onError = vi.fn();

    const copied = await copyRecoveryTextWithFallback({
      text: "recovered transcript",
      tryBackendCopy: async () => false,
      tryBrowserCopy: async () => {
        throw new Error("clipboard unavailable");
      },
      onError,
    });

    expect(copied).toBe(false);
    expect(onError).toHaveBeenCalledWith("browser", expect.any(Error));
  });
});
