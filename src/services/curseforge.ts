import { invoke } from "@tauri-apps/api/core";
import { isTauriRuntime } from "@/services/tauri";
import type { CurseForgeStatus } from "@/types/marketplace";

const PREVIEW_STORAGE = "tmcl.curseforge.preview";

function emptyStatus(): CurseForgeStatus {
  return { configured: false, hint: null };
}

function readPreviewStatus(): CurseForgeStatus {
  try {
    const raw = localStorage.getItem(PREVIEW_STORAGE);
    if (!raw) return emptyStatus();
    const parsed = JSON.parse(raw) as { hint?: string | null };
    return { configured: true, hint: parsed.hint ?? null };
  } catch {
    return emptyStatus();
  }
}

export function previewCurseForgeConfigured(): boolean {
  return readPreviewStatus().configured;
}

function assertKeyShape(apiKey: string): string {
  const key = apiKey.trim();
  if (!key) throw new Error("请填写 CurseForge API 密钥");
  if (
    key.length < 20 ||
    key.length > 200 ||
    /\s/.test(key) ||
    !/^[\x21-\x7E]+$/.test(key)
  ) {
    throw new Error("CurseForge API 密钥格式不正确");
  }
  return key;
}

export async function getCurseForgeStatus(): Promise<CurseForgeStatus> {
  if (!isTauriRuntime()) return readPreviewStatus();
  return invoke<CurseForgeStatus>("curseforge_get_status");
}

export async function setCurseForgeApiKey(
  apiKey: string,
): Promise<CurseForgeStatus> {
  const key = assertKeyShape(apiKey);
  if (!isTauriRuntime()) {
    const status = { configured: true, hint: key.slice(-4) };
    localStorage.setItem(
      PREVIEW_STORAGE,
      JSON.stringify({ configured: true, hint: status.hint }),
    );
    return status;
  }
  return invoke<CurseForgeStatus>("curseforge_set_api_key", { apiKey: key });
}

export async function clearCurseForgeApiKey(): Promise<CurseForgeStatus> {
  if (!isTauriRuntime()) {
    localStorage.removeItem(PREVIEW_STORAGE);
    return emptyStatus();
  }
  return invoke<CurseForgeStatus>("curseforge_clear_api_key");
}
