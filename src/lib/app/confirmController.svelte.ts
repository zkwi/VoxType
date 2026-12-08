export type ConfirmTone = "primary" | "danger";

export type ConfirmRequest = {
  title: string;
  body: string;
  confirmLabel: string;
  cancelLabel: string;
  tone?: ConfirmTone;
};

type QueuedConfirm = {
  id: number;
  request: ConfirmRequest;
  resolve: (confirmed: boolean) => void;
};

export function createConfirmController() {
  let active = $state<QueuedConfirm | null>(null);
  let nextRequestId = 0;
  const queue: QueuedConfirm[] = [];

  function promoteNext() {
    if (active || queue.length === 0) return;
    active = queue.shift() ?? null;
  }

  function ask(request: ConfirmRequest): Promise<boolean> {
    return new Promise<boolean>((resolve) => {
      nextRequestId += 1;
      queue.push({ id: nextRequestId, request, resolve });
      promoteNext();
    });
  }

  function settle(confirmed: boolean) {
    const current = active;
    if (!current) return;
    active = null;
    current.resolve(confirmed);
    promoteNext();
  }

  function confirm() {
    settle(true);
  }

  function cancel() {
    settle(false);
  }

  function dispose() {
    if (active) {
      const current = active;
      active = null;
      current.resolve(false);
    }
    while (queue.length > 0) {
      queue.shift()?.resolve(false);
    }
  }

  return {
    get visible() { return active !== null; },
    get requestId() { return active?.id ?? 0; },
    get title() { return active?.request.title ?? ""; },
    get body() { return active?.request.body ?? ""; },
    get confirmLabel() { return active?.request.confirmLabel ?? ""; },
    get cancelLabel() { return active?.request.cancelLabel ?? ""; },
    get tone(): ConfirmTone { return active?.request.tone ?? "primary"; },
    ask,
    confirm,
    cancel,
    dispose,
  };
}
