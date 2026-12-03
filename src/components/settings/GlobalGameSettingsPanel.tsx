import { useCallback, useEffect, useState } from "react";
import { RotateCcw, Save } from "lucide-react";
import { toast } from "sonner";
import { GameSettingsForm } from "@/components/settings/GameSettingsForm";
import { Badge } from "@/components/ui/badge";
import { Skeleton } from "@/components/ui/skeleton";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import {
  DEFAULT_GAME_SETTINGS,
  gameSettingsEqual,
  normalizeGameSettings,
} from "@/lib/gameSettings";
import {
  getGlobalGameSettings,
  isTauriRuntime,
  updateGlobalGameSettings,
} from "@/services/tauri";
import type { GameUserSettings } from "@/types/gameSettings";

interface GlobalGameSettingsPanelProps {
  instanceCount: number;
  inheritingInstanceCount: number;
}

export function GlobalGameSettingsPanel({
  instanceCount,
  inheritingInstanceCount,
}: GlobalGameSettingsPanelProps) {
  const [saved, setSaved] = useState<GameUserSettings | null>(null);
  const [draft, setDraft] = useState<GameUserSettings | null>(null);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setLoadError(null);
    try {
      const settings = normalizeGameSettings(await getGlobalGameSettings());
      setSaved(settings);
      setDraft(settings);
    } catch (err) {
      setLoadError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const dirty =
    saved !== null && draft !== null && !gameSettingsEqual(saved, draft);

  async function save() {
    if (!draft) return;
    setSaving(true);
    try {
      const result = await updateGlobalGameSettings(draft);
      const settings = normalizeGameSettings(result.settings);
      setSaved(settings);
      setDraft(settings);
      if (!isTauriRuntime()) {
        toast.success("已保存全局游戏设置");
        return;
      }
      if (result.failedInstances.length > 0) {
        toast.warning(
          `已保存全局设置，但有 ${result.failedInstances.length} 个实例写入失败：${result.failedInstances[0]}`,
        );
        return;
      }
      toast.success(
        instanceCount === 0
          ? "已保存全局游戏设置"
          : `已保存，并写入 ${result.appliedInstanceCount} 个继承实例的 options.txt`,
      );
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  }

  if (loading && !draft) {
    return (
      <Card>
        <CardHeader>
          <Skeleton className="h-5 w-40" />
          <Skeleton className="h-4 w-72" />
        </CardHeader>
        <CardContent className="space-y-3">
          <Skeleton className="h-10 w-full" />
          <Skeleton className="h-10 w-full" />
          <Skeleton className="h-24 w-full" />
        </CardContent>
      </Card>
    );
  }

  if (loadError || !draft) {
    return (
      <Card>
        <CardHeader>
          <CardTitle className="text-base">无法读取全局游戏设置</CardTitle>
          <CardDescription>{loadError ?? "没有读到设置内容。"}</CardDescription>
        </CardHeader>
        <CardContent>
          <Button onClick={() => void load()}>重试</Button>
        </CardContent>
      </Card>
    );
  }

  return (
    <div className="space-y-6">
      <Card>
        <CardHeader>
          <div className="flex flex-wrap items-start justify-between gap-3">
            <div className="space-y-1.5">
              <CardTitle className="text-base">全局游戏设置</CardTitle>
              <CardDescription>
                统一管理各实例的基础游戏内选项。实例默认继承这里的设置；某个实例也可以关闭继承，改用自己的一份。
                桌面端会在保存和启动前把这些项目写入实例目录的
                options.txt，按键、资源包等未列出的内容会原样保留。
              </CardDescription>
            </div>
            {dirty && <Badge variant="secondary">未保存</Badge>}
          </div>
        </CardHeader>
        <CardContent className="flex flex-col gap-4">
          <p className="text-sm text-muted-foreground">
            {instanceCount === 0
              ? "还没有游戏实例。之后新建的实例会默认继承这些设置。"
              : `当前 ${inheritingInstanceCount} / ${instanceCount} 个实例正在继承这些设置。`}
          </p>
          <div className="flex flex-wrap gap-2">
            <Button onClick={() => void save()} disabled={!dirty || saving}>
              <Save className="size-4" />
              {saving ? "正在保存..." : "保存全局设置"}
            </Button>
            <Button
              variant="outline"
              disabled={!dirty || saving}
              onClick={() => {
                if (saved) setDraft(saved);
              }}
            >
              放弃修改
            </Button>
            <Button
              variant="outline"
              disabled={saving}
              onClick={() => setDraft(structuredClone(DEFAULT_GAME_SETTINGS))}
            >
              <RotateCcw className="size-4" />
              恢复默认
            </Button>
          </div>
        </CardContent>
      </Card>

      <GameSettingsForm
        idPrefix="global-game"
        settings={draft}
        disabled={saving}
        onChange={setDraft}
      />
    </div>
  );
}
