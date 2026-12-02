export function formatHotkey(value: string) {
  return value
    .split("+")
    .map((part) => {
      const normalized = part.trim().toLowerCase();
      if (normalized === "ctrl" || normalized === "control") return "Ctrl";
      if (normalized === "alt") return "Alt";
      if (normalized === "shift") return "Shift";
      if (normalized === "win" || normalized === "meta") return "Win";
      if (normalized === "space") return "Space";
      if (normalized === "enter") return "Enter";
      if (normalized === "tab") return "Tab";
      return part.trim().toUpperCase();
    })
    .filter(Boolean)
    .join(" + ");
}

export function hotkeyFromKeyboardEvent(
  event: Pick<KeyboardEvent, "key" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey"> & { code?: string },
) {
  const key = normalizedHotkeyMainKey(event.key) || normalizedHotkeyMainKeyFromCode(event.code);
  if (!key) return "";
  const modifiers = [];
  if (event.ctrlKey) modifiers.push("Ctrl");
  if (event.altKey) modifiers.push("Alt");
  if (event.shiftKey) modifiers.push("Shift");
  if (event.metaKey) modifiers.push("Win");
  if (modifiers.length === 0) return "";
  return [...modifiers, key].join(" + ");
}

export function normalizedHotkeyMainKeyFromCode(code: string | undefined) {
  if (!code) return "";
  const digitMatch = /^Digit([0-9])$/.exec(code);
  if (digitMatch) return digitMatch[1];
  const keyMatch = /^Key([A-Z])$/.exec(code);
  if (keyMatch) return keyMatch[1];
  return "";
}

export function normalizedHotkeyMainKey(key: string) {
  if (/^[a-z]$/i.test(key)) return key.toUpperCase();
  if (/^[0-9]$/.test(key)) return key;
  if (/^F([1-9]|1[0-2])$/i.test(key)) return key.toUpperCase();
  if (key === " " || key.toLowerCase() === "space" || key === "Spacebar") return "Space";
  if (key.toLowerCase() === "tab") return "Tab";
  if (key.toLowerCase() === "enter") return "Enter";
  return "";
}

export function validateHotkeyText(
  value: string,
  messages: { required: string; needsModifier: string; unsupported: string },
) {
  const parts = value
    .split("+")
    .map((part) => part.trim())
    .filter(Boolean);
  if (parts.length === 0) return messages.required;
  const modifiers = parts.slice(0, -1).map((part) => part.toLowerCase());
  const key = parts[parts.length - 1];
  const hasModifier = modifiers.some((part) => ["ctrl", "control", "alt", "shift", "win", "meta"].includes(part));
  if (!hasModifier) return messages.needsModifier;
  if (!normalizedHotkeyMainKey(key)) return messages.unsupported;
  return "";
}
