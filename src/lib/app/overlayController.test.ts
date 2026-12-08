import { afterEach, describe, expect, it, vi } from "vitest";
import { fallbackConfig } from "$lib/app/defaults";
import { createOverlayController } from "./overlayController.svelte";

function stubOverlayDom() {
  let fontAssignments = 0;
  let currentFont = "";
  let measureCalls = 0;
  let getContextCalls = 0;
  let computedStyleCalls = 0;

  const context = {
    get font() {
      return currentFont;
    },
    set font(value: string) {
      fontAssignments += 1;
      currentFont = value;
    },
    measureText(value: string) {
      measureCalls += 1;
      const match = /(\d+)px/.exec(currentFont);
      const size = match ? Number(match[1]) : 20;
      return { width: Array.from(value).length * size };
    },
  };

  const canvas = {
    getContext(type: string) {
      if (type !== "2d") return null;
      getContextCalls += 1;
      return context;
    },
  };

  const fakeWindow = {
    innerWidth: 400,
    innerHeight: 76,
    getComputedStyle: vi.fn(() => {
      computedStyleCalls += 1;
      return { paddingLeft: "0px", paddingRight: "6px" };
    }),
    setTimeout: globalThis.setTimeout.bind(globalThis),
    clearTimeout: globalThis.clearTimeout.bind(globalThis),
  };

  const fakeDocument = {
    createElement: vi.fn((tag: string) => (tag === "canvas" ? canvas : {})),
  };

  vi.stubGlobal("window", fakeWindow);
  vi.stubGlobal("document", fakeDocument);

  return {
    fakeWindow,
    get fontAssignments() { return fontAssignments; },
    get measureCalls() { return measureCalls; },
    get getContextCalls() { return getContextCalls; },
    get computedStyleCalls() { return computedStyleCalls; },
  };
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("overlay controller layout caching and font guard", () => {
  it("caches overlay box dimensions across streaming deltas and invalidates on mount, resize, and config change", () => {
    const dom = stubOverlayDom();
    const config = structuredClone(fallbackConfig);
    const controller = createOverlayController({
      getConfig: () => config,
      updateUi: (ui) => {
        config.ui = { ...config.ui, ...ui };
      },
      isOverlay: () => true,
      isRecording: () => true,
      getAudioLevel: () => 0.2,
      safeInvoke: async () => null,
      t: (key) => key,
    });

    const box = { clientWidth: 320, clientHeight: 60 };
    controller.textElement = box as unknown as HTMLDivElement;
    expect(dom.computedStyleCalls).toBe(1);

    // 连续实时字幕增量更新：不应重复触发 getComputedStyle
    controller.applyPayload({ text: "你好" });
    controller.applyPayload({ text: "你好世界" });
    controller.applyPayload({ text: "这是一段超过单行宽度的实时语音识别字幕文本内容" });
    expect(dom.computedStyleCalls).toBe(1);

    // 相同外观配置推送不应使尺寸缓存失效
    controller.applyConfig({ ...config.ui });
    controller.applyPayload({ text: "继续实时语音输入" });
    expect(dom.computedStyleCalls).toBe(1);

    // 外观配置变更应使缓存失效并重新测量一次
    box.clientWidth = 420;
    controller.applyConfig({ ...config.ui, width: 500 });
    expect(dom.computedStyleCalls).toBe(2);

    // 窗口 resize（refreshLayout）应使缓存失效并重新测量一次
    box.clientWidth = 360;
    controller.refreshLayout();
    expect(dom.computedStyleCalls).toBe(3);

    // 后续增量更新继续命中缓存
    controller.applyPayload({ text: "再次更新增量字幕" });
    expect(dom.computedStyleCalls).toBe(3);

    controller.dispose();
  });

  it("reuses the 2d context and only reassigns context.font when font size changes", () => {
    const dom = stubOverlayDom();
    const config = structuredClone(fallbackConfig);
    const controller = createOverlayController({
      getConfig: () => config,
      updateUi: (ui) => {
        config.ui = { ...config.ui, ...ui };
      },
      isOverlay: () => true,
      isRecording: () => true,
      getAudioLevel: () => 0.1,
      safeInvoke: async () => null,
      t: () => "正在录音...",
    });

    controller.textElement = { clientWidth: 320, clientHeight: 60 } as unknown as HTMLDivElement;

    // 多条短单行字幕都保持 20px：font 只应在首次测量时赋值一次
    controller.applyPayload({ text: "第一句" });
    controller.applyPayload({ text: "第二句" });
    controller.applyPayload({ text: "第三句" });
    controller.applyPayload({ text: "第四句" });

    expect(dom.getContextCalls).toBe(1);
    expect(dom.fontAssignments).toBe(1);
    expect(dom.measureCalls).toBeGreaterThanOrEqual(4);

    // 较长双行字幕触发不同字号测量时，font 赋值次数仍远少于 measureText 调用次数
    controller.applyPayload({ text: "这是一段明显超过两行容量的实时语音字幕内容用于验证字号切换缓存" });
    expect(dom.getContextCalls).toBe(1);
    expect(dom.fontAssignments).toBeGreaterThan(1);
    expect(dom.fontAssignments).toBeLessThan(dom.measureCalls);

    controller.dispose();
  });

  it("relaxes double-line min font size to 12px for PASTE_FAILED and ASR errors in short overlay windows", () => {
    stubOverlayDom();
    const config = structuredClone(fallbackConfig);
    const controller = createOverlayController({
      getConfig: () => config,
      updateUi: (ui) => {
        config.ui = { ...config.ui, ...ui };
      },
      isOverlay: () => true,
      isRecording: () => false,
      getAudioLevel: () => 0,
      safeInvoke: async () => null,
      t: (key) =>
        key === "overlayStatusPasteFailed"
          ? "粘贴失败，文本已复制，可手动 Ctrl+V。"
          : key === "overlayStatusAsrConnectTimeout"
            ? "连接识别服务超时，请检查网络后重试。"
            : key,
    });

    // Short high-DPI window where 14px cannot fit 2 lines (32px height -> max 2-line font is 12px)
    controller.textElement = { clientWidth: 210, clientHeight: 32 } as unknown as HTMLDivElement;

    controller.applyPayload({
      text: "fallback",
      status_code: "PASTE_FAILED",
    });

    expect(controller.mode).toBe("double");
    expect(controller.fontSize).toBe(12);
    expect(controller.displayLines.join("")).toContain("Ctrl+V");

    controller.applyPayload({
      text: "fallback",
      status_code: "ASR_CONNECT_TIMEOUT",
    });

    expect(controller.mode).toBe("double");
    expect(controller.fontSize).toBe(12);
    expect(controller.displayLines.join("")).toBe("连接识别服务超时，请检查网络后重试。");

    controller.dispose();
  });

  it("skips text layout work during idle polls when the overlay remains hidden", async () => {
    vi.useFakeTimers();
    try {
      const dom = stubOverlayDom();
      const config = structuredClone(fallbackConfig);
      const safeInvoke = vi.fn(async (command: string) => {
        if (command === "get_overlay_text") {
          return { text: "上一轮隐藏时的旧字幕", visible: false };
        }
        return null;
      });
      const controller = createOverlayController({
        getConfig: () => config,
        updateUi: (ui) => {
          config.ui = { ...config.ui, ...ui };
        },
        isOverlay: () => true,
        isRecording: () => false,
        getAudioLevel: () => 0,
        safeInvoke: safeInvoke as never,
        t: (key) => key,
      });

      controller.startPolling();
      await vi.advanceTimersByTimeAsync(0);
      expect(safeInvoke).toHaveBeenCalledWith("get_overlay_text", undefined, true);
      expect(controller.visible).toBe(false);
      expect(dom.measureCalls).toBe(0);

      controller.dispose();
    } finally {
      vi.useRealTimers();
    }
  });
});
