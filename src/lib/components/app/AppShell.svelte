<script lang="ts">
  import type { Snippet } from "svelte";
  import type { CopyKey, Language } from "$lib/i18n";
  import type { Section } from "$lib/types/app";
  import {
    BarChart3,
    House,
    KeyRound,
    LockKeyhole,
    Maximize2,
    Mic,
    Minus,
    PanelBottomClose,
    RotateCcw,
    Settings,
    Sparkles,
    X as XIcon,
  } from "lucide-svelte";

  type Translate = (key: CopyKey, values?: Record<string, string>) => string;
  type MaybeAsync = void | Promise<void>;
  type ConfigSaveState = "idle" | "pending" | "saving" | "saved" | "error";

  type Props = {
    children?: Snippet;
    uiCompact: boolean;
    windowHidden: boolean;
    selectedSection: Section;
    language: Language;
    recording: boolean;
    sessionBusy: boolean;
    configSaveState: ConfigSaveState;
    configSaveError: string;
    inputStatus: string;
    inputStatusLabel: string;
    micBars: number[];
    requiresAsrAuth: boolean;
    t: Translate;
    micStatusText: () => string;
    sidebarMicStatusText: () => string;
    micBarHeight: (index: number) => string;
    micBarOpacity: (index: number) => string;
    onSelectSection: (section: Section) => void;
    onOpenMicrophoneSettings: () => void;
    onSetLanguage: (language: string) => void;
    onHideToTray: () => MaybeAsync;
    onRequestClose: () => MaybeAsync;
    onRetrySave: () => MaybeAsync;
    onMinimize: () => MaybeAsync;
    onToggleMaximize: () => MaybeAsync;
  };

  let {
    children,
    uiCompact,
    windowHidden,
    selectedSection,
    language,
    recording,
    sessionBusy,
    configSaveState,
    configSaveError,
    inputStatus,
    inputStatusLabel,
    micBars,
    requiresAsrAuth,
    t,
    micStatusText,
    sidebarMicStatusText,
    micBarHeight,
    micBarOpacity,
    onSelectSection,
    onOpenMicrophoneSettings,
    onSetLanguage,
    onHideToTray,
    onRequestClose,
    onRetrySave,
    onMinimize,
    onToggleMaximize,
  }: Props = $props();

  const navItems = [
    { id: "Home", icon: House },
    { id: "ApiConfig", icon: KeyRound },
    { id: "Options", icon: Settings },
    { id: "Hotwords", icon: Sparkles },
    { id: "History", icon: BarChart3 },
    { id: "Privacy", icon: LockKeyhole },
  ] as const;

  const navLabelKeys: Record<Section, CopyKey> = {
    Home: "navHome",
    Hotwords: "overviewVocabulary",
    ApiConfig: "navApiConfig",
    Options: "navOptions",
    Privacy: "navPrivacy",
    History: "navHistory",
  };

  function configSaveStatusText() {
    if (configSaveState === "error") return t("settingsSaveFailed");
    if (configSaveState === "pending") return t("settingsSavePending");
    if (configSaveState === "saving") return t("settingsSaving");
    return t("settingsSaved");
  }
</script>

<div class:ui-compact={uiCompact} class:window-hidden={windowHidden} class="app-frame">
  <header class="window-titlebar" data-tauri-drag-region>
    <div class="window-title" data-tauri-drag-region>
      <span class="window-title-mark" data-tauri-drag-region>
        <img src="/app-icon.svg" alt="" aria-hidden="true" draggable="false" data-tauri-drag-region />
      </span>
      <strong data-tauri-drag-region>{t("appTitle")}</strong>
      {#if t("appTitle") !== "VoxType"}
        <span class="window-product-name" data-tauri-drag-region>VoxType</span>
      {/if}
      {#if configSaveState !== "idle"}
        {#if configSaveState === "error"}
          <button
            type="button"
            class="save-status error"
            aria-label={t("settingsSaveRetry")}
            title={configSaveError || t("settingsSaveFailed")}
            onclick={onRetrySave}
          >
            <span class="save-dot"></span>
            <span class="save-text">{configSaveStatusText()}</span>
            <RotateCcw size={12} aria-hidden="true" />
          </button>
        {:else}
          <span
            class:pending={configSaveState === "pending"}
            class:saved={configSaveState === "saved"}
            class:saving={configSaveState === "saving"}
            class="save-status"
            aria-live="polite"
            data-tauri-drag-region
          >
            <span class="save-dot" data-tauri-drag-region></span>
            <span class="save-text" data-tauri-drag-region>{configSaveStatusText()}</span>
          </span>
        {/if}
      {/if}
    </div>
    <div class="window-controls">
      <button class="tray-action" aria-label={t("minimizeToTray")} title={t("minimizeToTray")} onclick={onHideToTray}>
        <PanelBottomClose size={15} />
        <span>{t("minimizeToTray")}</span>
      </button>
      <button aria-label={t("windowMinimize")} title={t("windowMinimize")} onclick={onMinimize}><Minus size={13} /></button>
      <button aria-label={t("windowMaximizeRestore")} title={t("windowMaximizeRestore")} onclick={onToggleMaximize}><Maximize2 size={12} /></button>
      <button class="close" aria-label={t("windowClose")} title={t("windowClose")} onclick={onRequestClose}><XIcon size={14} /></button>
    </div>
  </header>

  <main class="shell">
    <aside class="sidebar">
      <nav aria-label={t("mainSections")}>
        {#each navItems as item}
          {@const Icon = item.icon}
          {@const label = t(navLabelKeys[item.id])}
          <button
            aria-current={selectedSection === item.id ? "page" : undefined}
            class:active={selectedSection === item.id}
            title={label}
            onclick={() => onSelectSection(item.id)}
          >
            <span class="nav-icon" aria-hidden="true"><Icon size={17} strokeWidth={2.25} /></span>
            <span class="nav-text">{label}</span>
          </button>
        {/each}
      </nav>

      <label class="language-control">
        <span>{t("language")}</span>
        <select value={language} onchange={(event) => onSetLanguage(event.currentTarget.value)}>
          <option value="zh-CN">简体中文</option>
          <option value="zh-TW">繁體中文</option>
          <option value="en">English</option>
        </select>
      </label>

      {#snippet micStatus()}
        <Mic size={14} />
        <span title={micStatusText()}>{sidebarMicStatusText()}</span>
        {#if recording}
          {#each micBars as bar}
            <i style:height={micBarHeight(bar)} style:opacity={micBarOpacity(bar)}></i>
          {/each}
        {/if}
      {/snippet}
      {#if selectedSection === "Home"}
        <button type="button" class="bridge-card mic-line mic-settings" class:active={recording} title={micStatusText()} onclick={onOpenMicrophoneSettings}>
          {@render micStatus()}
        </button>
      {:else}
        <section class:error={inputStatus === "error"} class:listening={recording || sessionBusy} class="bridge-card">
          <div class="bridge-top">
            <span
              class="pulse"
              class:recording
              class:busy={sessionBusy && !recording && inputStatus !== "error"}
              class:error={inputStatus === "error"}
            ></span>
            <span>{inputStatusLabel}</span>
          </div>
          <div class:active={recording} class="mic-line">
            {@render micStatus()}
          </div>
        </section>
      {/if}
    </aside>

    <section
      class:overview-content={selectedSection === "Home"}
      class:setup-required={requiresAsrAuth}
      class:session-error={inputStatus === "error"}
      class="content"
    >
      {#if selectedSection === "History"}
        <header class="topbar">
          <div>
            <h2>{t(navLabelKeys[selectedSection])}</h2>
            <p>{t("historyPageDescription")}</p>
          </div>
        </header>
      {/if}

      {@render children?.()}
    </section>
  </main>
</div>

<style>
  .app-frame {
    position: relative;
    display: grid;
    grid-template-rows: 46px minmax(0, 1fr);
    width: 100vw;
    height: 100vh;
    overflow: hidden;
    background: var(--bg-page);
  }

  .app-frame.ui-compact {
    grid-template-rows: 42px minmax(0, 1fr);
  }

  .window-titlebar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: 46px;
    padding: 0 18px;
    background: rgba(255, 255, 255, 0.96);
    border-bottom: 1px solid var(--border);
    box-shadow: 0 1px 0 rgba(15, 23, 42, 0.02);
    user-select: none;
    -webkit-app-region: drag;
  }

  .ui-compact .window-titlebar {
    height: 42px;
    padding: 0 16px;
  }

  .window-title {
    display: flex;
    align-items: center;
    gap: 11px;
    min-width: 0;
    overflow: hidden;
    color: var(--text-main);
    font-size: 15px;
    font-weight: 400;
    text-transform: none;
  }

  .window-title strong {
    min-width: 0;
    overflow: hidden;
    font-size: 16px;
    font-weight: 700;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .window-product-name {
    min-width: 0;
    overflow: hidden;
    color: #64758a;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .save-status {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 150px;
    min-height: 24px;
    padding: 0 8px;
    flex: 0 1 auto;
    color: #245b93;
    background: rgba(240, 247, 255, 0.96);
    border: 1px solid rgba(47, 128, 237, 0.22);
    border-radius: 999px;
    font-size: 12px;
    font-weight: 800;
    line-height: 1;
  }

  .save-dot {
    width: 7px;
    height: 7px;
    flex: 0 0 7px;
    background: var(--primary);
    border-radius: 999px;
  }

  .save-text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .save-status.pending {
    color: #854d0e;
    background: rgba(255, 251, 235, 0.96);
    border-color: rgba(245, 158, 11, 0.3);
  }

  .save-status.pending .save-dot {
    background: #f59e0b;
  }

  .save-status.saved {
    color: #047857;
    background: rgba(236, 253, 245, 0.96);
    border-color: rgba(16, 185, 129, 0.26);
  }

  .save-status.saved .save-dot {
    background: #10b981;
  }

  .save-status.saving .save-dot {
    animation: save-pulse 900ms ease-in-out infinite;
  }

  button.save-status.error {
    color: #991b1b;
    background: rgba(254, 242, 242, 0.98);
    border-color: rgba(239, 68, 68, 0.3);
    cursor: pointer;
    -webkit-app-region: no-drag;
  }

  button.save-status.error .save-dot {
    background: var(--danger);
  }

  .window-title-mark {
    display: grid;
    width: 34px;
    height: 34px;
    flex: 0 0 auto;
    place-items: center;
    overflow: hidden;
    background: transparent;
    border-radius: 9px;
  }

  .window-title-mark img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .ui-compact .window-title-mark {
    width: 30px;
    height: 30px;
    border-radius: 8px;
  }

  .window-controls {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: 0 0 auto;
    -webkit-app-region: no-drag;
  }

  .window-controls button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    color: var(--text-main);
    background: #ffffff;
    border: 1px solid transparent;
    border-radius: 10px;
    transition: color 160ms ease, background-color 160ms ease, border-color 160ms ease, box-shadow 160ms ease, opacity 160ms ease;
    -webkit-app-region: no-drag;
  }

  .ui-compact .window-controls button {
    width: 30px;
    height: 30px;
  }

  .ui-compact .window-controls .tray-action {
    width: auto;
    padding: 0 10px;
    font-size: 13px;
  }

  .window-controls button:hover {
    color: var(--text-main);
    background: #f1f5f9;
    border-color: var(--border);
  }

  .window-controls .tray-action {
    display: inline-flex;
    width: auto;
    max-width: 170px;
    gap: 9px;
    padding: 0 12px;
    color: var(--text-secondary);
    background: #fbfdff;
    border-color: var(--border);
    font-size: 14px;
    font-weight: 500;
  }

  .window-controls .tray-action span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .window-controls button.close:hover {
    color: #ffffff;
    background: var(--danger);
    border-color: var(--danger);
  }

  .shell {
    display: grid;
    grid-template-columns: 224px minmax(0, 1fr);
    min-height: 0;
    overflow: hidden;
    background: var(--bg-page);
  }

  .ui-compact .shell {
    grid-template-columns: 208px minmax(0, 1fr);
  }

  .sidebar {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
    min-height: 0;
    padding: 16px 18px;
    overflow-x: hidden;
    overflow-y: auto;
    background: var(--bg-sidebar);
    border-right: 1px solid var(--border);
    scrollbar-color: #cbd8e7 transparent;
    scrollbar-width: thin;
  }

  .sidebar::-webkit-scrollbar {
    width: 8px;
  }

  .sidebar::-webkit-scrollbar-thumb {
    background: #cbd8e7;
    border: 2px solid var(--bg-sidebar);
    border-radius: 999px;
  }

  .ui-compact .sidebar {
    gap: 10px;
    padding: 13px 15px;
  }

  nav {
    display: grid;
    gap: 6px;
  }

  .ui-compact nav {
    gap: 6px;
  }

  nav button {
    position: relative;
    display: flex;
    align-items: center;
    width: 100%;
    min-height: 40px;
    margin: 0;
    padding: 0 11px;
    gap: 10px;
    color: #334155;
    border: 1px solid transparent;
    border-radius: var(--radius-md);
    font-size: 14px;
    font-weight: 700;
    text-align: left;
    transition: color 160ms ease, background-color 160ms ease, border-color 160ms ease, box-shadow 160ms ease, transform 160ms ease;
  }

  .nav-icon {
    display: grid;
    width: 28px;
    height: 28px;
    flex: 0 0 28px;
    place-items: center;
    color: #5b6f88;
    background: rgba(255, 255, 255, 0.62);
    border: 1px solid rgba(203, 216, 231, 0.7);
    border-radius: 9px;
    transition: color 160ms ease, background-color 160ms ease, border-color 160ms ease;
  }

  .nav-icon :global(svg) {
    width: 17px;
    height: 17px;
  }

  .nav-text {
    min-width: 0;
    overflow-wrap: anywhere;
    line-height: 1.2;
  }

  .ui-compact nav button {
    min-height: 38px;
    padding: 0 10px;
    gap: 9px;
    font-size: 14px;
  }

  .ui-compact .nav-icon {
    width: 26px;
    height: 26px;
    flex-basis: 26px;
  }

  nav button:hover {
    color: var(--primary);
    background: rgba(234, 243, 255, 0.78);
    border-color: rgba(47, 128, 237, 0.18);
    transform: translateY(-1px);
  }

  nav button:hover .nav-icon {
    color: var(--primary);
    background: #ffffff;
    border-color: rgba(47, 128, 237, 0.24);
  }

  nav button:focus-visible {
    outline: 2px solid rgba(47, 128, 237, 0.32);
    outline-offset: 2px;
  }

  nav button.active {
    color: #ffffff;
    background: linear-gradient(135deg, var(--primary), #256fe0);
    box-shadow: 0 8px 18px rgba(47, 128, 237, 0.18);
    font-weight: 800;
    transform: none;
  }

  nav button.active .nav-icon {
    color: #ffffff;
    background: rgba(255, 255, 255, 0.18);
    border-color: rgba(255, 255, 255, 0.24);
  }

  .language-control {
    display: grid;
    gap: 8px;
    margin: 6px 0 0;
  }

  .ui-compact .language-control {
    gap: 8px;
    margin-top: 4px;
  }

  .language-control span {
    color: #516b8a;
    font-size: 13px;
    font-weight: 700;
    text-transform: none;
  }

  .language-control select {
    width: 100%;
    min-height: 38px;
    padding: 0 12px;
    color: var(--text-main);
    background: #ffffff;
    border: 1px solid var(--border);
    border-radius: 12px;
    font-size: 15px;
    box-shadow: 0 1px 0 rgba(15, 23, 42, 0.02);
    transition: border-color 160ms ease, box-shadow 160ms ease;
  }

  .language-control select:focus {
    border-color: rgba(47, 128, 237, 0.45);
    outline: 2px solid rgba(47, 128, 237, 0.16);
    outline-offset: 2px;
  }

  .ui-compact .language-control select {
    min-height: 34px;
    font-size: 14px;
  }

  .bridge-card {
    display: grid;
    gap: 7px;
    margin: auto 0 0;
    padding: 13px;
    min-width: 0;
    overflow: hidden;
    background: #ffffff;
    border: 1px solid var(--border);
    border-radius: 12px;
    box-shadow: 0 8px 20px rgba(15, 23, 42, 0.045);
  }

  .ui-compact .bridge-card {
    gap: 6px;
    padding: 10px;
  }

  .bridge-card.listening {
    border-color: rgba(47, 128, 237, 0.28);
  }

  .bridge-card.error {
    border-color: rgba(239, 68, 68, 0.28);
  }

  .bridge-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin: 0;
    min-width: 0;
    color: var(--text-main);
    font-size: 15px;
    font-weight: 800;
  }

  .bridge-top span:last-child {
    order: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .pulse {
    order: 2;
    width: 8px;
    height: 8px;
    flex: 0 0 8px;
    align-self: center;
    margin: 0 6px 0 auto;
    background: var(--success);
    border-radius: 999px;
  }

  .pulse.recording {
    background: var(--primary);
    box-shadow: 0 0 0 6px rgba(47, 128, 237, 0.14);
  }

  .pulse.busy {
    background: #3b82f6;
    box-shadow: 0 0 0 6px rgba(59, 130, 246, 0.18);
    animation: save-pulse 1.1s ease-in-out infinite;
  }

  .pulse.error {
    background: var(--danger);
    box-shadow: 0 0 0 6px rgba(239, 68, 68, 0.12);
  }

  .mic-line {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    min-height: 28px;
    padding-top: 8px;
    color: var(--text-secondary);
    border-top: 1px solid var(--border);
    font-size: 12px;
  }

  .bridge-card.mic-settings {
    display: flex;
    width: 100%;
    min-height: 36px;
    gap: 5px;
    padding: 7px 9px;
    text-align: left;
    border: 1px solid var(--border);
  }

  .mic-settings:hover {
    color: var(--primary);
    border-color: var(--primary);
  }

  .mic-line :global(svg) {
    flex-shrink: 0;
  }

  .mic-line span {
    margin-right: auto;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .mic-line i {
    display: block;
    width: 4px;
    flex-shrink: 0;
    background: var(--success);
    border-radius: 999px;
    transform-origin: bottom center;
    transition: height 90ms ease, opacity 90ms ease, background-color 160ms ease;
  }

  .mic-line.active i {
    background: var(--primary);
  }

  .content {
    min-width: 0;
    min-height: 0;
    padding: 18px 22px;
    overflow: auto;
    overflow-x: hidden;
    background: var(--bg-page);
  }

  .content::-webkit-scrollbar {
    width: 10px;
  }

  .content::-webkit-scrollbar-thumb {
    background: #cbd8e7;
    border: 3px solid var(--bg-page);
    border-radius: 999px;
  }

  .content > header {
    width: min(100%, 1120px);
    margin-right: auto;
  }

  .topbar {
    display: flex;
    align-items: flex-end;
    min-width: 0;
    margin-bottom: 12px;
  }

  .topbar h2 {
    margin: 0;
    color: var(--text-main);
    font-size: 23px;
    font-weight: 800;
    line-height: 1.2;
    letter-spacing: 0;
  }

  .topbar p {
    max-width: 680px;
    margin: 6px 0 0;
    color: var(--text-secondary);
    font-size: 14px;
    line-height: 1.45;
  }

  .ui-compact .topbar {
    margin-bottom: 10px;
  }

  .ui-compact .topbar h2 {
    font-size: 21px;
  }

  .ui-compact .content {
    padding: 14px 16px;
  }

  .content.overview-content {
    display: grid;
    grid-auto-rows: max-content;
    gap: 16px;
    align-content: start;
    overflow-y: auto;
    overflow-x: hidden;
  }

  .ui-compact .content.overview-content {
    gap: 13px;
  }

  @media (max-width: 1040px) {
    .shell,
    .ui-compact .shell {
      grid-template-columns: 184px minmax(0, 1fr);
    }

    .sidebar,
    .ui-compact .sidebar {
      padding-right: 12px;
      padding-left: 12px;
    }

    .window-product-name {
      display: none;
    }

    .window-controls .tray-action,
    .ui-compact .window-controls .tray-action {
      width: 32px;
      padding: 0;
    }

    .window-controls .tray-action span {
      display: none;
    }
  }

  @media (max-width: 920px) {
    .content {
      padding: 16px;
    }

    .content.overview-content {
      overflow: auto;
    }
  }

  @media (max-width: 760px) {
    .save-status {
      max-width: 112px;
    }
  }

  @media (max-width: 640px) {
    .shell,
    .ui-compact .shell {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: auto minmax(0, 1fr);
    }

    .sidebar,
    .ui-compact .sidebar {
      display: grid;
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
      align-items: center;
      padding: 8px 12px;
      border-right: 0;
      border-bottom: 1px solid var(--border);
    }

    nav {
      grid-column: 1 / -1;
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }

    nav button,
    .ui-compact nav button {
      gap: 4px;
      min-height: 34px;
      padding: 3px 4px;
      font-size: 11px;
    }

    .nav-icon,
    .ui-compact .nav-icon {
      width: 21px;
      height: 21px;
      flex-basis: 21px;
    }

    .nav-icon :global(svg) {
      width: 13px;
      height: 13px;
    }

    .language-control,
    .ui-compact .language-control {
      margin-top: 0;
    }
  }

  @keyframes save-pulse {
    0%,
    100% {
      opacity: 0.45;
      transform: scale(0.82);
    }

    50% {
      opacity: 1;
      transform: scale(1);
    }
  }
</style>
