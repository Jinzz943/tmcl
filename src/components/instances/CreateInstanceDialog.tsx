import { useEffect, useState } from "react";
import { Cpu, Layers, Plus } from "lucide-react";
import { MOD_LOADERS } from "@/constants/launcher";
import { cn } from "@/lib/utils";
import type {
  CreateInstanceRequest,
  MinecraftVersionEntry,
  ModLoader,
} from "@/types/launcher";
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
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Slider } from "@/components/ui/slider";
import { Switch } from "@/components/ui/switch";

interface CreateInstanceDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  versions: MinecraftVersionEntry[];
  defaultVersion: string;
  defaultMemoryMb: number;
  isSubmitting: boolean;
  onSubmit: (request: CreateInstanceRequest) => Promise<void>;
}

export function CreateInstanceDialog({
  open,
  onOpenChange,
  versions,
  defaultVersion,
  defaultMemoryMb,
  isSubmitting,
  onSubmit,
}: CreateInstanceDialogProps) {
  const [name, setName] = useState("");
  const [minecraftVersion, setMinecraftVersion] = useState(defaultVersion);
  const [loader, setLoader] = useState<ModLoader>("fabric");
  const [loaderVersion, setLoaderVersion] = useState("");
  const [memoryMb, setMemoryMb] = useState(defaultMemoryMb);
  const [inheritGameSettings, setInheritGameSettings] = useState(true);
  const [formError, setFormError] = useState<string | null>(null);

  useEffect(() => {
    if (open) {
      setMinecraftVersion(defaultVersion);
      setMemoryMb(defaultMemoryMb);
      setInheritGameSettings(true);
      setFormError(null);
    }
  }, [open, defaultVersion, defaultMemoryMb]);

  async function handleFormSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (!name.trim()) {
      setFormError("请输入实例名称");
      return;
    }
    setFormError(null);
    await onSubmit({
      name: name.trim(),
      minecraftVersion,
      loader,
      loaderVersion:
        loader === "vanilla" ? undefined : loaderVersion.trim() || undefined,
      memoryMb,
      inheritGameSettings,
    });
    setName("");
    setLoaderVersion("");
    onOpenChange(false);
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[min(90vh,820px)] overflow-y-auto sm:max-w-[520px]">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <Layers className="size-4 text-primary" />
            新建 Minecraft 实例
          </DialogTitle>
          <DialogDescription>
            为不同的游戏版本、模组加载器与内存参数创建独立隔离的实例目录。
          </DialogDescription>
        </DialogHeader>

        <form onSubmit={(e) => void handleFormSubmit(e)} className="space-y-4">
          <div className="space-y-2">
            <Label htmlFor="instance-name">实例名称</Label>
            <Input
              id="instance-name"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="例如：Fabric 1.21.4 优化生存"
              autoFocus
            />
            {formError && (
              <p className="text-xs text-destructive">{formError}</p>
            )}
          </div>

          <div className="space-y-2">
            <Label>Minecraft 版本</Label>
            <Select
              value={minecraftVersion}
              onValueChange={setMinecraftVersion}
            >
              <SelectTrigger className="w-full">
                <SelectValue placeholder="选择游戏版本" />
              </SelectTrigger>
              <SelectContent>
                {versions.length > 0 ? (
                  versions.map((ver) => (
                    <SelectItem key={ver.id} value={ver.id}>
                      <span className="font-mono">{ver.id}</span>
                      {ver.type !== "release" && (
                        <span className="ml-2 text-xs text-muted-foreground">
                          ({ver.type})
                        </span>
                      )}
                    </SelectItem>
                  ))
                ) : (
                  <SelectItem value={minecraftVersion}>
                    {minecraftVersion}
                  </SelectItem>
                )}
              </SelectContent>
            </Select>
          </div>

          <div className="space-y-2">
            <Label>模组加载器</Label>
            <div className="grid grid-cols-3 gap-2 sm:grid-cols-5">
              {MOD_LOADERS.map((item) => {
                const selected = loader === item.id;
                return (
                  <button
                    key={item.id}
                    type="button"
                    onClick={() => setLoader(item.id)}
                    className={cn(
                      "rounded-lg border px-2 py-2 text-center text-xs font-medium transition cursor-pointer",
                      selected
                        ? "border-primary bg-primary/15 text-primary ring-1 ring-primary/30"
                        : "border-border bg-card text-muted-foreground hover:border-foreground/20 hover:text-foreground",
                    )}
                  >
                    {item.label}
                  </button>
                );
              })}
            </div>
          </div>

          {loader !== "vanilla" && (
            <div className="space-y-2">
              <Label htmlFor="loader-version">
                Loader 版本
                <span className="text-xs font-normal text-muted-foreground">
                  （留空自动匹配推荐稳定版）
                </span>
              </Label>
              <Input
                id="loader-version"
                value={loaderVersion}
                onChange={(e) => setLoaderVersion(e.target.value)}
                placeholder="例如：0.16.10"
              />
            </div>
          )}

          <div className="space-y-3 rounded-lg border bg-muted/40 p-3.5">
            <div className="flex items-center justify-between">
              <Label className="flex items-center gap-1.5 text-xs">
                <Cpu className="size-3.5 text-primary" />
                最大内存分配 (JVM -Xmx)
              </Label>
              <Badge variant="secondary" className="font-mono">
                {memoryMb} MB ({(memoryMb / 1024).toFixed(1)} GB)
              </Badge>
            </div>
            <Slider
              min={1024}
              max={16384}
              step={512}
              value={[memoryMb]}
              onValueChange={([val]) => setMemoryMb(val)}
            />
            <div className="flex justify-between text-[11px] text-muted-foreground">
              <span>1 GB</span>
              <span>4 GB (推荐)</span>
              <span>8 GB</span>
              <span>16 GB</span>
            </div>
          </div>

          <div className="flex items-center justify-between gap-4 rounded-lg border p-3">
            <div className="space-y-0.5">
              <Label htmlFor="create-inherit-game-settings">
                继承全局游戏设置
              </Label>
              <p className="text-xs text-muted-foreground">
                开启后使用启动器里的语言、画面、声音和界面选项。关闭后会复制当前全局设置，之后可在实例里单独修改。
              </p>
            </div>
            <Switch
              id="create-inherit-game-settings"
              checked={inheritGameSettings}
              onCheckedChange={setInheritGameSettings}
            />
          </div>

          <DialogFooter className="pt-2">
            <Button
              type="button"
              variant="outline"
              onClick={() => onOpenChange(false)}
            >
              取消
            </Button>
            <Button type="submit" disabled={isSubmitting}>
              <Plus className="size-4" />
              {isSubmitting ? "正在创建..." : "创建实例"}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
