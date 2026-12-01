import { useEffect, useState } from "react";
import { ExternalLink, KeyRound, Loader2 } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import {
  clearCurseForgeApiKey,
  getCurseForgeStatus,
  setCurseForgeApiKey,
} from "@/services/curseforge";
import { isTauriRuntime } from "@/services/tauri";
import type { CurseForgeStatus } from "@/types/marketplace";

interface CurseForgeKeyCardProps {
  onChanged?: (status: CurseForgeStatus) => void;
}

export function CurseForgeKeyCard({ onChanged }: CurseForgeKeyCardProps) {
  const [status, setStatus] = useState<CurseForgeStatus | null>(null);
  const [value, setValue] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let cancelled = false;
    void getCurseForgeStatus()
      .then((next) => {
        if (!cancelled) setStatus(next);
      })
      .catch(() => {
        if (!cancelled) setStatus({ configured: false, hint: null });
      });
    return () => {
      cancelled = true;
    };
  }, []);

  async function save() {
    setBusy(true);
    try {
      const next = await setCurseForgeApiKey(value);
      setValue("");
      setStatus(next);
      onChanged?.(next);
      if (isTauriRuntime()) {
        toast.success("已保存 CurseForge API 密钥");
      } else {
        toast.success("已在浏览器预览中记为已填写", {
          description: "预览不会请求 CurseForge，也不会把密钥写入启动器目录。",
        });
      }
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function clear() {
    setBusy(true);
    try {
      const next = await clearCurseForgeApiKey();
      setStatus(next);
      onChanged?.(next);
      toast.success("已清除 CurseForge API 密钥");
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2 text-base">
          <KeyRound className="size-4 text-primary" />
          CurseForge API 密钥
        </CardTitle>
        <CardDescription>
          搜索和导入 CurseForge
          内容需要你自己的密钥。密钥只写在本机，界面只显示末尾四位。
        </CardDescription>
      </CardHeader>
      <CardContent className="space-y-3">
        {status?.configured && (
          <p className="text-sm text-muted-foreground">
            已保存在本机
            {status.hint ? `，末尾 ${status.hint}` : ""}。可以粘贴新密钥替换。
          </p>
        )}
        <div className="flex flex-col gap-2 sm:flex-row">
          <Input
            type="password"
            value={value}
            onChange={(event) => setValue(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") void save();
            }}
            autoComplete="off"
            spellCheck={false}
            placeholder="粘贴 CurseForge API 密钥"
            disabled={busy}
          />
          <Button
            type="button"
            onClick={() => void save()}
            disabled={busy || value.trim().length === 0}
          >
            {busy ? <Loader2 className="size-4 animate-spin" /> : null}
            保存密钥
          </Button>
          {status?.configured && (
            <Button
              type="button"
              variant="outline"
              onClick={() => void clear()}
              disabled={busy}
            >
              清除
            </Button>
          )}
        </div>
        <Button variant="link" size="sm" className="h-auto p-0" asChild>
          <a
            href="https://console.curseforge.com/#/api-keys"
            target="_blank"
            rel="noreferrer"
          >
            在 CurseForge 控制台申请密钥
            <ExternalLink className="size-3" />
          </a>
        </Button>
      </CardContent>
    </Card>
  );
}
