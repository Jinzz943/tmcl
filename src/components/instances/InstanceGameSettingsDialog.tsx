import { useEffect, useState } from "react";
import { toast } from "sonner";
import { GameSettingsForm } from "@/components/settings/GameSettingsForm";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import {
  DEFAULT_GAME_SETTINGS,
  describeGameSettings,
  gameSettingsEqual,
  normalizeGameSettings,
} from "@/lib/gameSettings";
import {
  getGlobalGameSettings,
  getInstanceGameSettings,
  isTauriRuntime,
  updateInstanceGameSettings,
} from "@/services/tauri";
import type { GameUserSettings } from "@/types/gameSettings";
import type { InstanceProfile } from "@/types/launcher";

interface InstanceGameSettingsDialogProps {
  instance: InstanceProfile | null;
  onClose: () => void;
  onUpdated: (instance: InstanceProfile) => void;
}

interface SettingsBaseline {
  inherit: boolean;
  custom: GameUserSettings | null;
  effective: GameUserSettings;
}

export function InstanceGameSettingsDialog({
  instance,
  onClose,
  onUpdated,
}: InstanceGameSettingsDialogProps) {
  const instanceId = instance?.id ?? null;
  const [activeId, setActiveId] = useState(instanceId);
  const [inherit, setInherit] = useState(true);
  const [draft, setDraft] = useState<GameUserSettings>(DEFAULT_GAME_SETTINGS);
  const [baseline, setBaseline] = useState<SettingsBaseline | null>(null);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [copying, setCopying] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [reloadToken, setReloadToken] = useState(0);

  if (instanceId !== activeId) {
    setActiveId(instanceId);
    setBaseline(null);
    setLoadError(null);
    setLoading(instanceId !== null);
    setInherit(true);
  }

  function applyView(view: {
    inherit: boolean;
    effective: GameUserSettings;
    custom: GameUserSettings | null;
  }) {
    const effective = normalizeGameSettings(view.effective);
    const custom = view.custom ? normalizeGameSettings(view.custom) : null;
    setInherit(view.inherit);
    setDraft(view.inherit ? effective : (custom ?? effective));
    setBaseline({ inherit: view.inherit, custom, effective });
  }

  useEffect(() => {
    if (!instanceId) return;
    let cancelled = false;
    setLoading(true);
    setLoadError(null);
    void getInstanceGameSettings(instanceId)
      .then((view) => {
        if (!cancelled) applyView(view);
      })
      .catch((err: unknown) => {
        if (cancelled) return;
        setLoadError(err instanceof Error ? err.message : String(err));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [instanceId, reloadToken]);

  const originalCustom = baseline?.custom ?? baseline?.effective ?? null;
  const dirty =
    baseline !== null &&
    (inherit !== baseline.inherit ||
      (!inherit &&
        originalCustom !== null &&
        !gameSettingsEqual(draft, originalCustom)));

  async function copyGlobal() {
    setCopying(true);
    try {
      const globalSettings = normalizeGameSettings(
        await getGlobalGameSettings(),
      );
      setDraft(globalSettings);
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
    } finally {
      setCopying(false);
    }
  }

  async function save() {
    if (!instance) return;
    setSaving(true);
    try {
      const result = await updateInstanceGameSettings({
        instanceId: instance.id,
        inherit,
        settings: inherit ? null : draft,
      });
      applyView(result.view);
      onUpdated(result.instance);
      toast.success(
        isTauriRuntime()
          ? inherit
            ? `「${instance.name}」已改回继承全局设置，并写入 options.txt`
            : `已保存「${instance.name}」的独立游戏设置，并写入 options.txt`
          : inherit
            ? `「${instance.name}」已改回继承全局设置`
            : `已保存「${instance.name}」的独立游戏设置`,
      );
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  }

  const summary = baseline ? describeGameSettings(baseline.effective) : [];

  return (
    <Dialog
      open={instance !== null}
      onOpenChange={(open) => {
        if (!open && !saving) onClose();
      }}
    >
      <DialogContent className="flex max-h-[min(880px,calc(100vh-2rem))] flex-col gap-4 overflow-hidden sm:max-w-3xl">
        <DialogHeader>
          <DialogTitle>游戏设置 · {instance?.name ?? ""}</DialogTitle>
          <DialogDescription>
            默认跟随全局游戏设置。关闭继承后，这个实例单独保存语言、画面、声音和界面选项。
          </DialogDescription>
        </DialogHeader>

        {loading || (!baseline && !loadError) ? (
          <p className="text-sm text-muted-foreground">正在读取实例设置...</p>
        ) : loadError ? (
          <div className="space-y-3">
            <p className="text-sm text-destructive">{loadError}</p>
            <Button
              variant="outline"
              onClick={() => setReloadToken((value) => value + 1)}
            >
              重试
            </Button>
          </div>
        ) : (
          <div className="min-h-0 flex-1 space-y-4 overflow-y-auto pr-1">
            <div className="flex items-center justify-between gap-4 rounded-lg border p-3">
              <div className="space-y-0.5">
                <Label htmlFor="instance-inherit-game-settings">
                  继承全局游戏设置
                </Label>
                <p className="text-xs text-muted-foreground">
                  {inherit
                    ? "当前使用全局设置。全局变更会在保存或下次启动前覆盖这个实例的对应选项。"
                    : "当前使用下面的独立设置，不再跟随全局设置变化。"}
                </p>
              </div>
              <Switch
                id="instance-inherit-game-settings"
                checked={inherit}
                disabled={saving}
                onCheckedChange={setInherit}
              />
            </div>

            {inherit ? (
              <div className="space-y-3">
                <div className="flex items-center gap-2">
                  <Badge variant="secondary">正在使用全局设置</Badge>
                </div>
                <dl className="grid grid-cols-2 gap-2 sm:grid-cols-3">
                  {summary.map((item) => (
                    <div
                      key={item.label}
                      className="rounded-lg border px-3 py-2"
                    >
                      <dt className="text-[11px] text-muted-foreground">
                        {item.label}
                      </dt>
                      <dd className="text-sm font-medium">{item.value}</dd>
                    </div>
                  ))}
                </dl>
                <p className="text-xs text-muted-foreground">
                  要修改这些选项，请打开「核心与设置 →
                  游戏设置」。关闭上方开关后，可以基于当前全局设置继续编辑一份独立副本。
                </p>
              </div>
            ) : (
              <GameSettingsForm
                idPrefix={`instance-${instanceId ?? "game"}`}
                settings={draft}
                disabled={saving}
                onChange={setDraft}
              />
            )}
          </div>
        )}

        <DialogFooter className="flex-col gap-2 sm:flex-row sm:justify-between">
          <div className="flex flex-wrap gap-2">
            {!inherit && baseline && (
              <>
                <Button
                  type="button"
                  variant="outline"
                  disabled={saving || copying}
                  onClick={() => void copyGlobal()}
                >
                  {copying ? "正在读取..." : "填入当前全局设置"}
                </Button>
                <Button
                  type="button"
                  variant="outline"
                  disabled={saving}
                  onClick={() =>
                    setDraft(structuredClone(DEFAULT_GAME_SETTINGS))
                  }
                >
                  恢复默认值
                </Button>
              </>
            )}
          </div>
          <div className="flex gap-2">
            <Button variant="outline" onClick={onClose} disabled={saving}>
              关闭
            </Button>
            <Button
              onClick={() => void save()}
              disabled={!dirty || saving || loading}
            >
              {saving ? "正在保存..." : "保存"}
            </Button>
          </div>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
