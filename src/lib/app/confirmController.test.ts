import { describe, expect, it } from "vitest";
import { createConfirmController } from "./confirmController.svelte";

describe("confirm controller", () => {
  it("resolves true on confirm and false on cancel", async () => {
    const dialog = createConfirmController();

    expect(dialog.visible).toBe(false);
    const first = dialog.ask({
      title: "Clear hotwords",
      body: "Are you sure?",
      confirmLabel: "Clear",
      cancelLabel: "Cancel",
      tone: "danger",
    });

    expect(dialog.visible).toBe(true);
    expect(dialog.title).toBe("Clear hotwords");
    expect(dialog.tone).toBe("danger");

    dialog.confirm();
    expect(await first).toBe(true);
    expect(dialog.visible).toBe(false);

    const second = dialog.ask({
      title: "Migrate config",
      body: "Move old config?",
      confirmLabel: "Migrate",
      cancelLabel: "Cancel",
    });
    expect(dialog.tone).toBe("primary");
    dialog.cancel();
    expect(await second).toBe(false);
    expect(dialog.visible).toBe(false);
  });

  it("queues concurrent requests sequentially and settles pending promises on dispose", async () => {
    const dialog = createConfirmController();

    const first = dialog.ask({
      title: "First",
      body: "First body",
      confirmLabel: "OK",
      cancelLabel: "Cancel",
    });
    const second = dialog.ask({
      title: "Second",
      body: "Second body",
      confirmLabel: "OK",
      cancelLabel: "Cancel",
    });

    expect(dialog.title).toBe("First");
    const firstId = dialog.requestId;
    expect(firstId).toBeGreaterThan(0);
    dialog.confirm();
    expect(await first).toBe(true);
    expect(dialog.visible).toBe(true);
    expect(dialog.title).toBe("Second");
    expect(dialog.requestId).toBeGreaterThan(firstId);

    dialog.dispose();
    expect(await second).toBe(false);
    expect(dialog.visible).toBe(false);
    expect(dialog.requestId).toBe(0);
  });
});
