export async function copyRecoveryTextWithFallback(params: {
  text: string;
  tryBackendCopy?: () => Promise<boolean>;
  tryBrowserCopy?: (text: string) => Promise<void>;
  onError?: (stage: "backend" | "browser", error: unknown) => void;
}): Promise<boolean> {
  if (!params.text) return false;
  if (params.tryBackendCopy) {
    try {
      if (await params.tryBackendCopy()) return true;
    } catch (error) {
      params.onError?.("backend", error);
    }
  }
  if (params.tryBrowserCopy) {
    try {
      await params.tryBrowserCopy(params.text);
      return true;
    } catch (error) {
      params.onError?.("browser", error);
    }
  }
  return false;
}
