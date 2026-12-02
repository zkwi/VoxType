import { describe, expect, it } from "vitest";
import {
  formatHotkey,
  hotkeyFromKeyboardEvent,
  normalizedHotkeyMainKeyFromCode,
  validateHotkeyText,
} from "./hotkeys";

function makeKeyEvent(
  overrides: Partial<{
    key: string;
    code: string;
    ctrlKey: boolean;
    altKey: boolean;
    shiftKey: boolean;
    metaKey: boolean;
  }>,
) {
  return {
    key: "",
    code: "",
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    metaKey: false,
    ...overrides,
  };
}

describe("hotkeys", () => {
  it("falls back to Digit and Key codes for shifted and IME keyboard events", () => {
    expect(
      hotkeyFromKeyboardEvent(
        makeKeyEvent({ key: "!", code: "Digit1", ctrlKey: true, shiftKey: true }),
      ),
    ).toBe("Ctrl + Shift + 1");
    expect(
      hotkeyFromKeyboardEvent(
        makeKeyEvent({ key: ")", code: "Digit0", altKey: true, shiftKey: true }),
      ),
    ).toBe("Alt + Shift + 0");
    expect(
      hotkeyFromKeyboardEvent(
        makeKeyEvent({ key: "Process", code: "KeyQ", ctrlKey: true, altKey: true }),
      ),
    ).toBe("Ctrl + Alt + Q");
  });

  it("prefers event.key when it is already a supported main key", () => {
    expect(
      hotkeyFromKeyboardEvent(
        makeKeyEvent({ key: "q", code: "KeyA", ctrlKey: true }),
      ),
    ).toBe("Ctrl + Q");
    expect(
      hotkeyFromKeyboardEvent(
        makeKeyEvent({ key: "F8", code: "F8", ctrlKey: true, shiftKey: true }),
      ),
    ).toBe("Ctrl + Shift + F8");
    expect(
      hotkeyFromKeyboardEvent(
        makeKeyEvent({ key: " ", code: "Space", altKey: true }),
      ),
    ).toBe("Alt + Space");
  });

  it("rejects modifier-only, unmodified, and unsupported punctuation events", () => {
    expect(
      hotkeyFromKeyboardEvent(
        makeKeyEvent({ key: "Shift", code: "ShiftLeft", shiftKey: true }),
      ),
    ).toBe("");
    expect(
      hotkeyFromKeyboardEvent(
        makeKeyEvent({ key: "1", code: "Digit1" }),
      ),
    ).toBe("");
    expect(
      hotkeyFromKeyboardEvent(
        makeKeyEvent({ key: ":", code: "Semicolon", ctrlKey: true, shiftKey: true }),
      ),
    ).toBe("");
    expect(normalizedHotkeyMainKeyFromCode(undefined)).toBe("");
    expect(normalizedHotkeyMainKeyFromCode("Numpad1")).toBe("");
  });

  it("formats and validates shifted digit hotkeys", () => {
    const formatted = formatHotkey("ctrl+shift+1");
    expect(formatted).toBe("Ctrl + Shift + 1");
    expect(
      validateHotkeyText(formatted, {
        required: "required",
        needsModifier: "needsModifier",
        unsupported: "unsupported",
      }),
    ).toBe("");
  });
});
