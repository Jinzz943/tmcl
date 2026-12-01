import { useMemo } from "react";
import { Download, Loader2, Plus } from "lucide-react";
import { getLoaderMeta } from "@/constants/launcher";
import { cn } from "@/lib/utils";
import type { InstanceProfile, ModLoader } from "@/types/launcher";
import type { MarketplaceHit } from "@/types/marketplace";
import { marketplaceProjectLabel } from "@/types/marketplace";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";

interface ImportInstanceDialogProps {
  project: MarketplaceHit | null;
  instances: InstanceProfile[];
  selectedInstanceId: string;
  importingInstanceId: string | null;
  onOpenChange: (open: boolean) => void;
  onImport: (instanceId: string) => void;
  onCreateInstance: () => void;
}

type FitTone = "ok" | "warn" | "block";

function loaderListed(loader: ModLoader, hit: MarketplaceHit): boolean {
  const names = [...hit.categories, ...hit.displayCategories].map((item) =>
    item.toLowerCase(),
  );
  if (names.includes(loader)) return true;
  if (loader === "quilt" && names.includes("fabric")) return true;
  const known = ["fabric", "quilt", "forge", "neoforge"];
  return !names.some((name) => known.includes(name));
}

export function describeInstanceFit(
  instance: InstanceProfile,
  hit: MarketplaceHit,
): { label: string; tone: FitTone } {
  const versionOk = hit.gameVersions.includes(instance.minecraftVersion);
  if (hit.projectType === "mod" && instance.loader === "vanilla") {
    return { label: "原版实例不能安装模组", tone: "block" };
  }
  if (
    (hit.projectType === "mod" || hit.projectType === "modpack") &&
    instance.loader !== "vanilla" &&
    !loaderListed(instance.loader, hit)
  ) {
    return {
      label: versionOk ? "加载器可能不一致" : "版本和加载器可能不一致",
      tone: "warn",
    };
  }
  if (!versionOk) {
    return { label: "游戏版本可能不一致", tone: "warn" };
  }
  return { label: "条件匹配", tone: "ok" };
}

export function ImportInstanceDialog({
  project,
  instances,
  selectedInstanceId,
  importingInstanceId,
  onOpenChange,
  onImport,
  onCreateInstance,
}: ImportInstanceDialogProps) {
  const ordered = useMemo(() => {
    return [...instances].sort((a, b) => {
      if (a.id === selectedInstanceId) return -1;
      if (b.id === selectedInstanceId) return 1;
      return b.createdAt - a.createdAt;
    });
  }, [instances, selectedInstanceId]);

  const busy = importingInstanceId !== null;

  return (
    <Dialog open={project !== null} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>导入到实例</DialogTitle>
          <DialogDescription>
            {project
              ? `选择一个实例，立即把「${project.title}」安装进去。模组会同时安装必需依赖。`
              : "选择实例"}
          </DialogDescription>
        </DialogHeader>

        {project && (
          <div className="flex items-center gap-2 text-xs text-muted-foreground">
            <Badge variant="secondary">
              {marketplaceProjectLabel(project.projectType)}
            </Badge>
            <span className="font-mono">{project.slug}</span>
            {project.latestVersion && (
              <span>最新支持 {project.latestVersion}</span>
            )}
          </div>
        )}

        {ordered.length === 0 ? (
          <div className="space-y-3 rounded-lg border border-dashed p-4 text-sm text-muted-foreground">
            <p>还没有游戏实例。先创建一个实例，再回来导入。</p>
            <Button
              onClick={() => {
                onOpenChange(false);
                onCreateInstance();
              }}
            >
              <Plus className="size-4" />
              新建实例
            </Button>
          </div>
        ) : (
          <div className="max-h-80 space-y-2 overflow-y-auto pr-1">
            {ordered.map((instance) => {
              const meta = getLoaderMeta(instance.loader);
              const fit = project
                ? describeInstanceFit(instance, project)
                : { label: "", tone: "ok" as const };
              const blocked = fit.tone === "block";
              const importing = importingInstanceId === instance.id;
              const isCurrent = instance.id === selectedInstanceId;
              return (
                <button
                  key={instance.id}
                  type="button"
                  disabled={busy || blocked || !project}
                  onClick={() => onImport(instance.id)}
                  className={cn(
                    "flex w-full items-center justify-between gap-3 rounded-lg border px-3 py-3 text-left transition",
                    "hover:border-primary/40 hover:bg-accent/40 disabled:cursor-not-allowed disabled:opacity-60",
                    isCurrent && "border-primary/50 bg-primary/5",
                  )}
                >
                  <div className="min-w-0 space-y-1.5">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="truncate text-sm font-medium">
                        {instance.name}
                      </span>
                      {isCurrent && (
                        <Badge className="h-5 px-1.5 text-[10px]">
                          当前实例
                        </Badge>
                      )}
                    </div>
                    <div className="flex flex-wrap items-center gap-1.5">
                      <Badge
                        variant="outline"
                        className="font-mono text-[11px]"
                      >
                        MC {instance.minecraftVersion}
                      </Badge>
                      <Badge variant="outline" className={meta.badgeClass}>
                        {meta.label}
                      </Badge>
                      {fit.label && (
                        <Badge
                          variant={fit.tone === "ok" ? "secondary" : "outline"}
                          className={cn(
                            fit.tone === "warn" &&
                              "border-amber-500/40 text-amber-700 dark:text-amber-300",
                            fit.tone === "block" && "text-destructive",
                          )}
                        >
                          {fit.label}
                        </Badge>
                      )}
                    </div>
                  </div>
                  <span className="inline-flex shrink-0 items-center gap-1 text-xs font-medium text-primary">
                    {importing ? (
                      <Loader2 className="size-4 animate-spin" />
                    ) : (
                      <Download className="size-4" />
                    )}
                    {importing ? "导入中" : "导入"}
                  </span>
                </button>
              );
            })}
          </div>
        )}
      </DialogContent>
    </Dialog>
  );
}
