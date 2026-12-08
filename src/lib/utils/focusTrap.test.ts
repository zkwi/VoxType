import { afterEach, describe, expect, it, vi } from "vitest";
import { focusTrap, wrappedFocusIndex } from "$lib/utils/focusTrap";

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("focus trap navigation", () => {
  it("wraps Shift+Tab from the first control to the last", () => {
    expect(wrappedFocusIndex(0, -1, 3)).toBe(2);
  });

  it("wraps Tab from the last control to the first", () => {
    expect(wrappedFocusIndex(2, 1, 3)).toBe(0);
  });

  it("keeps a single focusable control selected", () => {
    expect(wrappedFocusIndex(0, 1, 1)).toBe(0);
  });

  it("handles Escape on window in capture phase so it does not leak to underlying listeners", () => {
    const windowListeners = new Map<string, { handler: (event: KeyboardEvent) => void; capture: boolean }>();
    const fakeWindow = {
      addEventListener: vi.fn((type: string, handler: (event: KeyboardEvent) => void, capture = false) => {
        windowListeners.set(type, { handler, capture });
      }),
      removeEventListener: vi.fn((type: string) => {
        windowListeners.delete(type);
      }),
      requestAnimationFrame: vi.fn(),
    };
    const fakeDocument = { activeElement: null };
    vi.stubGlobal("window", fakeWindow);
    vi.stubGlobal("document", fakeDocument);
    vi.stubGlobal("HTMLElement", class {});

    const node = {
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      querySelector: vi.fn(() => null),
      querySelectorAll: vi.fn(() => []),
      focus: vi.fn(),
    } as unknown as HTMLElement;

    const onEscape = vi.fn();
    const action = focusTrap(node, { onEscape });

    const entry = windowListeners.get("keydown");
    expect(entry?.capture).toBe(true);

    const event = {
      key: "Escape",
      defaultPrevented: false,
      preventDefault: vi.fn(),
      stopPropagation: vi.fn(),
    } as unknown as KeyboardEvent;

    entry?.handler(event);
    expect(onEscape).toHaveBeenCalledTimes(1);
    expect(event.preventDefault).toHaveBeenCalledTimes(1);
    expect(event.stopPropagation).toHaveBeenCalledTimes(1);

    action.destroy();
    expect(fakeWindow.removeEventListener).toHaveBeenCalledWith("keydown", entry?.handler, true);
  });

  it("re-focuses initialFocus and updates onEscape when focusKey changes while preserving returnFocus", () => {
    const windowListeners = new Map<string, (event: KeyboardEvent) => void>();
    const rafQueue: FrameRequestCallback[] = [];
    const fakeWindow = {
      addEventListener: vi.fn((type: string, handler: (event: KeyboardEvent) => void) => {
        windowListeners.set(type, handler);
      }),
      removeEventListener: vi.fn(),
      requestAnimationFrame: vi.fn((cb: FrameRequestCallback) => {
        rafQueue.push(cb);
        return rafQueue.length;
      }),
    };
    class FakeHTMLElement {
      isConnected = true;
      focus = vi.fn();
    }
    const opener = new FakeHTMLElement();
    const confirmBtn = new FakeHTMLElement();
    const cancelBtn = new FakeHTMLElement();
    vi.stubGlobal("window", fakeWindow);
    vi.stubGlobal("document", { activeElement: opener });
    vi.stubGlobal("HTMLElement", FakeHTMLElement);

    const node = {
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      querySelector: vi.fn((selector: string) =>
        selector === ".confirm-action" ? confirmBtn : selector === ".cancel-action" ? cancelBtn : null,
      ),
      querySelectorAll: vi.fn(() => [cancelBtn, confirmBtn]),
      focus: vi.fn(),
    } as unknown as HTMLElement;

    const firstEscape = vi.fn();
    const secondEscape = vi.fn();
    const action = focusTrap(node, { initialFocus: ".confirm-action", onEscape: firstEscape, focusKey: 1 });
    rafQueue.shift()?.(0);
    expect(confirmBtn.focus).toHaveBeenCalledTimes(1);

    // Next queued confirm switches from primary -> danger: focus must move to .cancel-action and onEscape updates.
    action.update({ initialFocus: ".cancel-action", onEscape: secondEscape, focusKey: 2 });
    rafQueue.shift()?.(0);
    expect(cancelBtn.focus).toHaveBeenCalledTimes(1);

    windowListeners.get("keydown")?.({
      key: "Escape",
      defaultPrevented: false,
      preventDefault: vi.fn(),
      stopPropagation: vi.fn(),
    } as unknown as KeyboardEvent);
    expect(firstEscape).not.toHaveBeenCalled();
    expect(secondEscape).toHaveBeenCalledTimes(1);

    // Original opener still receives focus on destroy.
    action.destroy();
    rafQueue.shift()?.(0);
    expect(opener.focus).toHaveBeenCalledTimes(1);
  });
});
