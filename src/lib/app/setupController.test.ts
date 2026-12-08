import { describe, expect, it, vi } from "vitest";
import { fallbackConfig } from "$lib/app/defaults";
import type { AsrConnectionStatus, ConnectionTestResult } from "$lib/types/app";
import { clonePlain } from "$lib/utils/config";
import { asrConfigFingerprint } from "$lib/utils/setupStatus";
import { createSetupController } from "./setupController.svelte";

function createHarness(safeInvoke: ReturnType<typeof vi.fn>) {
  const config = clonePlain(fallbackConfig);
  config.auth.console_api_key = "key-initial";
  let statusMessage = "";
  let testingAsr = false;
  let asrConnectionStatus: AsrConnectionStatus = "configured_not_tested";
  let asrTestedFingerprint = "";
  const notify = vi.fn();

  const controller = createSetupController({
    t: (key) => key,
    safeInvoke: safeInvoke as never,
    notify,
    getConfig: () => config,
    getStatusMessage: () => statusMessage,
    setStatusMessage: (message) => {
      statusMessage = message;
    },
    formatNumber: (value) => String(value),
    requireAuthFields: () => true,
    persistConfig: async () => null,
    asrConfigFingerprint: () => asrConfigFingerprint(config),
    localSetupStatusFromConfig: () => ({
      ready: true,
      missing_auth: false,
      has_audio_device: true,
      hotkey: config.hotkey,
      paste_method: config.typing.paste_method,
      privacy_recent_context_enabled: false,
      warnings: [],
    }),
    getSetupStatus: () => null,
    setSetupStatus: vi.fn(),
    setSetupStatusLoading: vi.fn(),
    getAudioDevices: () => [],
    setAudioDevices: vi.fn(),
    getTestingAsr: () => testingAsr,
    setTestingAsr: (value) => {
      testingAsr = value;
    },
    setAsrConnectionStatus: (value) => {
      asrConnectionStatus = value;
    },
    setAsrTestedConfigFingerprint: (value) => {
      asrTestedFingerprint = value;
    },
    getTestingLlm: () => false,
    setTestingLlm: vi.fn(),
    setLlmTestStatusMessage: vi.fn(),
    recordLlmTestResult: vi.fn(),
    getTestingScreenContext: () => false,
    setTestingScreenContext: vi.fn(),
    setScreenContextTestResult: vi.fn(),
  });

  return {
    config,
    controller,
    notify,
    setStatusMessage: (message: string) => {
      statusMessage = message;
    },
    get testingAsr() { return testingAsr; },
    get asrConnectionStatus() { return asrConnectionStatus; },
    get asrTestedFingerprint() { return asrTestedFingerprint; },
  };
}

describe("setup controller ASR connection test fingerprint guard", () => {
  it("records tested_ok with the pre-captured fingerprint when credentials stay unchanged", async () => {
    const safeInvoke = vi.fn(async (): Promise<ConnectionTestResult> => ({ message: "ok" }));
    const harness = createHarness(safeInvoke);
    const expectedFingerprint = asrConfigFingerprint(harness.config);

    await harness.controller.testAsrConfig();

    expect(harness.testingAsr).toBe(false);
    expect(harness.asrConnectionStatus).toBe("tested_ok");
    expect(harness.asrTestedFingerprint).toBe(expectedFingerprint);
  });

  it("does not tag edited credentials as tested_ok when the key changes mid-flight", async () => {
    let resolveTest!: (value: ConnectionTestResult) => void;
    const safeInvoke = vi.fn(
      () =>
        new Promise<ConnectionTestResult>((resolve) => {
          resolveTest = resolve;
        }),
    );
    const harness = createHarness(safeInvoke);

    const testPromise = harness.controller.testAsrConfig();
    expect(harness.testingAsr).toBe(true);
    expect(harness.asrConnectionStatus).toBe("testing");

    // User edits the key while the connection test is still in flight.
    harness.config.auth.console_api_key = "key-edited-mid-flight";
    resolveTest({ message: "ok" });
    await testPromise;

    expect(harness.testingAsr).toBe(false);
    expect(harness.asrConnectionStatus).toBe("configured_not_tested");
    expect(harness.asrTestedFingerprint).toBe("");
  });

  it("does not tag edited credentials as tested_failed when a stale test fails mid-flight", async () => {
    let resolveTest!: (value: null) => void;
    const safeInvoke = vi.fn(
      () =>
        new Promise<null>((resolve) => {
          resolveTest = resolve;
        }),
    );
    const harness = createHarness(safeInvoke);

    const testPromise = harness.controller.testAsrConfig();
    harness.config.auth.console_api_key = "key-fixed-mid-flight";
    harness.setStatusMessage("auth failed");
    resolveTest(null);
    await testPromise;

    expect(harness.asrConnectionStatus).toBe("configured_not_tested");
    expect(harness.asrTestedFingerprint).toBe("");
  });
});
