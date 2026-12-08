<script lang="ts">
  import { focusTrap } from "$lib/utils/focusTrap";
  import type { ConfirmTone } from "$lib/app/confirmController.svelte";

  type Props = {
    visible: boolean;
    requestId?: number;
    title: string;
    body: string;
    confirmLabel: string;
    cancelLabel: string;
    tone?: ConfirmTone;
    onConfirm: () => void;
    onCancel: () => void;
  };

  let {
    visible,
    requestId = 0,
    title,
    body,
    confirmLabel,
    cancelLabel,
    tone = "primary",
    onConfirm,
    onCancel,
  }: Props = $props();
</script>

{#if visible}
  <div class="modal-backdrop" role="presentation">
    <div
      class="confirm-dialog"
      role="dialog"
      aria-modal="true"
      aria-labelledby="confirm-dialog-title"
      aria-describedby="confirm-dialog-body"
      tabindex="-1"
      use:focusTrap={{
        initialFocus: tone === "danger" ? ".cancel-action" : ".confirm-action",
        onEscape: onCancel,
        focusKey: requestId,
      }}
    >
      <div>
        <h3 id="confirm-dialog-title">{title}</h3>
        <p id="confirm-dialog-body">{body}</p>
      </div>
      <div class="dialog-actions">
        <button type="button" class="cancel-action" onclick={onCancel}>{cancelLabel}</button>
        <button
          type="button"
          class="confirm-action"
          class:primary={tone !== "danger"}
          class:danger={tone === "danger"}
          onclick={onConfirm}
        >
          {confirmLabel}
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  .modal-backdrop {
    position: fixed;
    inset: 0;
    z-index: 45;
    display: grid;
    place-items: center;
    padding: 24px;
    background: rgba(15, 23, 42, 0.28);
  }

  .confirm-dialog {
    display: grid;
    gap: 18px;
    width: min(440px, 100%);
    padding: 20px;
    background: #ffffff;
    border: 1px solid var(--border);
    border-radius: 16px;
    box-shadow: 0 20px 60px rgba(15, 23, 42, 0.2);
  }

  h3 {
    margin: 0 0 8px;
    color: var(--text-main);
    font-size: 18px;
    font-weight: 800;
  }

  p {
    margin: 0;
    color: var(--text-secondary);
    font-size: 14px;
    line-height: 1.55;
    white-space: pre-line;
    overflow-wrap: anywhere;
  }

  .dialog-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 10px;
  }

  button {
    min-height: 36px;
    padding: 0 13px;
    color: var(--text-main);
    background: #ffffff;
    border: 1px solid var(--border);
    border-radius: 10px;
    font-weight: 700;
    cursor: pointer;
  }

  button:hover {
    background: #f8fafc;
  }

  button.primary {
    color: #ffffff;
    background: var(--primary);
    border-color: var(--primary);
  }

  button.primary:hover {
    background: #256fe0;
  }

  button.danger {
    color: #b91c1c;
    background: #fff5f5;
    border-color: rgba(239, 68, 68, 0.28);
  }

  button.danger:hover {
    background: #fee2e2;
  }
</style>
