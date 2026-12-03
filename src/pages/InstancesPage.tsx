import { useMemo, useState } from "react";
import {
  Check,
  Cpu,
  FolderOpen,
  Layers,
  Play,
  Plus,
  Search,
  SlidersHorizontal,
  Trash2,
} from "lucide-react";
import { InstanceGameSettingsDialog } from "@/components/instances/InstanceGameSettingsDialog";
import { getLoaderMeta, MOD_LOADERS } from "@/constants/launcher";
import { cn } from "@/lib/utils";
import type { InstanceProfile, ModLoader } from "@/types/launcher";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";

interface InstancesPageProps {
  instances: InstanceProfile[];
  selectedId: string;
  isLaunching: boolean;
  onSelectInstance: (id: string) => void;
  onSelectAndPlay: (id: string) => void;
  onDeleteInstance: (id: string) => Promise<void>;
  onOpenCreateInstance: () => void;
  onInstanceUpdated: (instance: InstanceProfile) => void;
}

export function InstancesPage({
  instances,
  selectedId,
  isLaunching,
  onSelectInstance,
  onSelectAndPlay,
  onDeleteInstance,
  onOpenCreateInstance,
  onInstanceUpdated,
}: InstancesPageProps) {
  const [searchQuery, setSearchQuery] = useState("");
  const [loaderFilter, setLoaderFilter] = useState<"all" | ModLoader>("all");
  const [pendingDelete, setPendingDelete] = useState<InstanceProfile | null>(
    null,
  );
  const [settingsInstanceId, setSettingsInstanceId] = useState<string | null>(
    null,
  );
  const [isDeleting, setIsDeleting] = useState(false);

  const settingsInstance =
    instances.find((item) => item.id === settingsInstanceId) ?? null;

  const filteredInstances = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return instances.filter((inst) => {
      if (loaderFilter !== "all" && inst.loader !== loaderFilter) {
        return false;
      }
      if (!q) return true;
      return (
        inst.name.toLowerCase().includes(q) ||
        inst.minecraftVersion.toLowerCase().includes(q) ||
        inst.loader.toLowerCase().includes(q)
      );
    });
  }, [instances, searchQuery, loaderFilter]);

  async function confirmDelete() {
    if (!pendingDelete) return;
    setIsDeleting(true);
    try {
      await onDeleteInstance(pendingDelete.id);
      setPendingDelete(null);
    } finally {
      setIsDeleting(false);
    }
  }

  return (
    <div className="space-y-6">
      {/* Filter Toolbar */}
      <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <div className="relative flex-1 sm:max-w-sm">
          <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground" />
          <Input
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder="搜索实例名称或版本号..."
            className="pl-9"
          />
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <Tabs
            value={loaderFilter}
            onValueChange={(val) => setLoaderFilter(val as "all" | ModLoader)}
          >
            <TabsList>
              <TabsTrigger value="all">全部 ({instances.length})</TabsTrigger>
              {MOD_LOADERS.map((loader) => (
                <TabsTrigger key={loader.id} value={loader.id}>
                  {loader.label}
                </TabsTrigger>
              ))}
            </TabsList>
          </Tabs>

          <Button onClick={onOpenCreateInstance}>
            <Plus className="size-4" />
            新建实例
          </Button>
        </div>
      </div>

      {/* Instances Grid */}
      {filteredInstances.length === 0 ? (
        <Card className="border-dashed py-14">
          <CardContent className="flex flex-col items-center justify-center text-center">
            <Layers className="mb-3 size-10 text-muted-foreground/40" />
            <p className="text-base font-medium">
              {instances.length === 0
                ? "还没有创建任何游戏实例"
                : "没有符合筛选条件的实例"}
            </p>
            <p className="mt-1 max-w-md text-xs text-muted-foreground">
              {instances.length === 0
                ? "点击下方按钮创建你的第一个 Minecraft 实例，支持 Vanilla、Fabric、Quilt、Forge 和 NeoForge。"
                : "尝试清除搜索词或切换模组加载器筛选标签。"}
            </p>
            <div className="mt-5 flex gap-2">
              {instances.length > 0 && (
                <Button
                  variant="outline"
                  onClick={() => {
                    setSearchQuery("");
                    setLoaderFilter("all");
                  }}
                >
                  重置筛选
                </Button>
              )}
              <Button onClick={onOpenCreateInstance}>
                <Plus className="size-4" />
                新建实例
              </Button>
            </div>
          </CardContent>
        </Card>
      ) : (
        <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
          {filteredInstances.map((inst) => {
            const meta = getLoaderMeta(inst.loader);
            const isSelected = inst.id === selectedId;
            return (
              <Card
                key={inst.id}
                className={cn(
                  "gap-4 py-5 transition",
                  isSelected && "border-primary/50 ring-1 ring-primary/20",
                )}
              >
                <CardHeader className="pb-0">
                  <div className="flex items-start justify-between gap-2">
                    <div className="min-w-0 space-y-1.5">
                      <div className="flex flex-wrap items-center gap-2">
                        <CardTitle className="truncate text-base">
                          {inst.name}
                        </CardTitle>
                        {isSelected && (
                          <Badge className="h-5 gap-1 px-1.5 text-[10px]">
                            <Check className="size-3" />
                            当前默认
                          </Badge>
                        )}
                      </div>
                      <CardDescription className="flex flex-wrap items-center gap-2">
                        <Badge
                          variant="outline"
                          className="font-mono text-[11px]"
                        >
                          MC {inst.minecraftVersion}
                        </Badge>
                        <Badge variant="outline" className={meta.badgeClass}>
                          {meta.label}
                          {inst.loaderVersion ? ` ${inst.loaderVersion}` : ""}
                        </Badge>
                      </CardDescription>
                    </div>

                    <Button
                      variant="ghost"
                      size="icon-sm"
                      className="text-muted-foreground hover:bg-destructive/10 hover:text-destructive"
                      onClick={() => setPendingDelete(inst)}
                      aria-label={`删除实例 ${inst.name}`}
                    >
                      <Trash2 className="size-4" />
                    </Button>
                  </div>
                </CardHeader>

                <CardContent className="space-y-1.5 text-xs text-muted-foreground">
                  <div className="flex items-center gap-2">
                    <Cpu className="size-3.5 shrink-0 text-primary" />
                    <span>最大内存：{inst.memoryMb} MB</span>
                  </div>
                  <div className="flex items-center gap-2">
                    <SlidersHorizontal className="size-3.5 shrink-0 text-primary" />
                    <span>
                      {inst.inheritGameSettings === false
                        ? "使用独立游戏设置"
                        : "继承全局游戏设置"}
                    </span>
                  </div>
                  <div className="flex items-center gap-2">
                    <FolderOpen className="size-3.5 shrink-0 text-muted-foreground" />
                    <span className="truncate font-mono">{inst.gameDir}</span>
                  </div>
                </CardContent>

                <CardFooter className="flex-wrap justify-between gap-2 border-t pt-4">
                  <div className="flex flex-wrap gap-2">
                    <Button
                      variant={isSelected ? "secondary" : "outline"}
                      size="sm"
                      onClick={() => onSelectInstance(inst.id)}
                    >
                      {isSelected ? "已设为当前" : "设为当前"}
                    </Button>
                    <Button
                      variant="outline"
                      size="sm"
                      onClick={() => setSettingsInstanceId(inst.id)}
                    >
                      <SlidersHorizontal className="size-3.5" />
                      游戏设置
                    </Button>
                  </div>
                  <Button
                    size="sm"
                    disabled={isLaunching}
                    onClick={() => onSelectAndPlay(inst.id)}
                  >
                    <Play className="size-3.5 fill-current" />
                    启动此实例
                  </Button>
                </CardFooter>
              </Card>
            );
          })}
        </div>
      )}

      <InstanceGameSettingsDialog
        instance={settingsInstance}
        onClose={() => setSettingsInstanceId(null)}
        onUpdated={onInstanceUpdated}
      />

      {/* Delete Confirmation Dialog */}
      <Dialog
        open={Boolean(pendingDelete)}
        onOpenChange={(open) => {
          if (!open) setPendingDelete(null);
        }}
      >
        <DialogContent className="sm:max-w-[420px]">
          <DialogHeader>
            <DialogTitle>确认删除游戏实例？</DialogTitle>
            <DialogDescription>
              即将从配置列表中移除「{pendingDelete?.name}」（Minecraft{" "}
              {pendingDelete?.minecraftVersion}）。此操作不可撤销。
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button
              variant="outline"
              onClick={() => setPendingDelete(null)}
              disabled={isDeleting}
            >
              取消
            </Button>
            <Button
              variant="destructive"
              onClick={() => void confirmDelete()}
              disabled={isDeleting}
            >
              {isDeleting ? "删除中..." : "确认删除"}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}
