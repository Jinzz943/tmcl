import {
  ArrowRight,
  Blocks,
  Cpu,
  Download,
  FolderOpen,
  Layers,
  Play,
  Plus,
  Rocket,
  Sparkles,
  UserCircle2,
} from "lucide-react";
import { getLoaderMeta, type NavRouteId } from "@/constants/launcher";
import { cn } from "@/lib/utils";
import type { AccountSummary } from "@/types/auth";
import type {
  InstanceProfile,
  JavaRuntimeInfo,
  LauncherInfo,
  MinecraftVersionManifest,
} from "@/types/launcher";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { Progress } from "@/components/ui/progress";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";

interface HomePageProps {
  instances: InstanceProfile[];
  selectedInstance: InstanceProfile | null;
  onSelectInstance: (id: string) => void;
  manifest: MinecraftVersionManifest | null;
  javaRuntimes: JavaRuntimeInfo[];
  launcherInfo: LauncherInfo | null;
  activeAccount: AccountSummary | null;
  isLaunching: boolean;
  onLaunch: () => void;
  onOpenCreateInstance: () => void;
  onNavigate: (route: NavRouteId) => void;
}

export function HomePage({
  instances,
  selectedInstance,
  onSelectInstance,
  manifest,
  javaRuntimes,
  launcherInfo,
  activeAccount,
  isLaunching,
  onLaunch,
  onOpenCreateInstance,
  onNavigate,
}: HomePageProps) {
  const loaderMeta = selectedInstance
    ? getLoaderMeta(selectedInstance.loader)
    : null;

  const accountLabel = !activeAccount
    ? "未登录账号"
    : activeAccount.accountType === "microsoft"
      ? `${activeAccount.username} (微软正版)`
      : activeAccount.accountType === "authlibInjector"
        ? `${activeAccount.username} (${activeAccount.yggdrasilServerName ?? "第三方皮肤站"})`
        : `${activeAccount.username} (离线模式)`;

  const stats = [
    {
      label: "已配置实例",
      value: String(instances.length),
      hint: "独立游戏目录隔离",
      icon: Layers,
      accent: "text-emerald-500",
    },
    {
      label: "Java 运行时",
      value: String(javaRuntimes.length),
      hint: javaRuntimes.length > 0 ? "已探测本地环境" : "启动时自动拉取",
      icon: Cpu,
      accent: "text-sky-500",
    },
    {
      label: "最新正式版",
      value: manifest?.latestRelease ?? "--",
      hint: manifest?.latestSnapshot
        ? `快照 ${manifest.latestSnapshot}`
        : "同步 Mojang 清单",
      icon: Sparkles,
      accent: "text-amber-500",
    },
    {
      label: "核心 Rust 库",
      value: String(launcherInfo?.coreCrates.length ?? 4),
      hint: "Lighty · Daedalus · Ferinth",
      icon: Blocks,
      accent: "text-violet-500",
    },
  ];

  return (
    <div className="space-y-6">
      {/* Hero Launch Card */}
      <Card className="relative overflow-hidden border-primary/20 bg-gradient-to-br from-card via-card to-primary/10">
        <CardContent className="space-y-5">
          <div className="flex flex-col justify-between gap-6 lg:flex-row lg:items-center">
            <div className="space-y-2.5">
              <div className="flex flex-wrap items-center gap-2">
                <Badge
                  variant="outline"
                  className="border-primary/30 bg-primary/10 text-primary"
                >
                  <Rocket className="size-3" />
                  LightyLauncherLib + Daedalus 驱动
                </Badge>
                {loaderMeta && (
                  <Badge variant="outline" className={loaderMeta.badgeClass}>
                    {loaderMeta.label}
                  </Badge>
                )}
              </div>

              <h2 className="text-2xl font-bold tracking-tight sm:text-3xl">
                {selectedInstance
                  ? selectedInstance.name
                  : "准备好开启新世界了吗？"}
              </h2>

              <p className="max-w-xl text-sm text-muted-foreground">
                {selectedInstance
                  ? `Minecraft ${selectedInstance.minecraftVersion} · 分配内存 ${selectedInstance.memoryMb} MB · 当前玩家 ${accountLabel}`
                  : "当前尚未创建游戏实例，点击右侧按钮新建一个 Vanilla / Fabric / Forge / NeoForge 实例。"}
              </p>
            </div>

            <div className="flex flex-wrap items-center gap-3">
              {instances.length > 0 ? (
                <Select
                  value={selectedInstance?.id ?? ""}
                  onValueChange={onSelectInstance}
                >
                  <SelectTrigger className="w-[220px] bg-background/80">
                    <SelectValue placeholder="选择游戏实例" />
                  </SelectTrigger>
                  <SelectContent>
                    {instances.map((inst) => (
                      <SelectItem key={inst.id} value={inst.id}>
                        <span>{inst.name}</span>
                        <span className="ml-1.5 font-mono text-xs text-muted-foreground">
                          ({inst.minecraftVersion})
                        </span>
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              ) : (
                <Button variant="outline" onClick={onOpenCreateInstance}>
                  <Plus className="size-4" />
                  创建首个实例
                </Button>
              )}

              <Button
                size="lg"
                disabled={!selectedInstance || isLaunching}
                onClick={onLaunch}
                className="min-w-[140px] shadow-md shadow-primary/20"
              >
                <Play className="size-4 fill-current" />
                {isLaunching ? "正在启动..." : "启动游戏"}
              </Button>
            </div>
          </div>

          {isLaunching && (
            <div className="space-y-1.5 pt-1">
              <div className="flex items-center justify-between text-xs text-muted-foreground">
                <span>正在校验资源索引并准备启动参数...</span>
                <span>lighty-launcher</span>
              </div>
              <Progress value={68} className="h-1.5" />
            </div>
          )}
        </CardContent>
      </Card>

      {/* Metrics Row */}
      <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-4">
        {stats.map((stat) => {
          const Icon = stat.icon;
          return (
            <Card key={stat.label} className="gap-3 py-5">
              <CardHeader className="pb-0">
                <CardDescription className="flex items-center justify-between text-xs font-medium">
                  <span>{stat.label}</span>
                  <Icon className={cn("size-4", stat.accent)} />
                </CardDescription>
              </CardHeader>
              <CardContent>
                <p className="text-2xl font-bold tracking-tight">
                  {stat.value}
                </p>
                <p className="mt-1 text-xs text-muted-foreground">
                  {stat.hint}
                </p>
              </CardContent>
            </Card>
          );
        })}
      </div>

      {/* Bottom 2-column workspace */}
      <div className="grid grid-cols-1 gap-6 lg:grid-cols-5">
        {/* Recent Instances */}
        <Card className="lg:col-span-3">
          <CardHeader>
            <CardTitle className="text-base">我的游戏实例</CardTitle>
            <CardDescription>点击实例快速设为启动目标</CardDescription>
            <CardAction>
              <Button
                variant="ghost"
                size="sm"
                onClick={() => onNavigate("instances")}
              >
                全部实例
                <ArrowRight className="size-3.5" />
              </Button>
            </CardAction>
          </CardHeader>
          <CardContent className="space-y-2.5">
            {instances.length === 0 ? (
              <div className="flex flex-col items-center justify-center rounded-lg border border-dashed py-10 text-center">
                <Layers className="mb-2 size-8 text-muted-foreground/50" />
                <p className="text-sm font-medium">暂无游戏实例</p>
                <p className="mt-1 text-xs text-muted-foreground">
                  创建你的第一个 Minecraft 配置以开始游玩
                </p>
                <Button
                  size="sm"
                  variant="outline"
                  className="mt-4"
                  onClick={onOpenCreateInstance}
                >
                  <Plus className="size-4" />
                  立即新建
                </Button>
              </div>
            ) : (
              instances.slice(0, 4).map((inst) => {
                const isSelected = inst.id === selectedInstance?.id;
                const meta = getLoaderMeta(inst.loader);
                return (
                  <button
                    key={inst.id}
                    type="button"
                    onClick={() => onSelectInstance(inst.id)}
                    className={cn(
                      "flex w-full items-center justify-between gap-3 rounded-lg border p-3.5 text-left transition cursor-pointer",
                      isSelected
                        ? "border-primary/50 bg-primary/5 ring-1 ring-primary/20"
                        : "bg-background/40 hover:border-foreground/20 hover:bg-accent/40",
                    )}
                  >
                    <div className="min-w-0 space-y-1">
                      <div className="flex items-center gap-2">
                        <span className="truncate text-sm font-semibold">
                          {inst.name}
                        </span>
                        <Badge variant="outline" className={meta.badgeClass}>
                          {meta.label}
                        </Badge>
                      </div>
                      <p className="truncate font-mono text-xs text-muted-foreground">
                        MC {inst.minecraftVersion} · {inst.memoryMb} MB RAM
                      </p>
                    </div>
                    {isSelected ? (
                      <Badge>已选中</Badge>
                    ) : (
                      <span className="text-xs text-muted-foreground">
                        切换
                      </span>
                    )}
                  </button>
                );
              })
            )}
          </CardContent>
        </Card>

        {/* Quick Actions */}
        <Card className="lg:col-span-2">
          <CardHeader>
            <CardTitle className="text-base">快速导航</CardTitle>
            <CardDescription>常用启动器工具与管理入口</CardDescription>
          </CardHeader>
          <CardContent className="space-y-2.5">
            <button
              type="button"
              onClick={() => onNavigate("mods")}
              className="flex w-full items-center justify-between rounded-lg border p-3 text-left transition hover:bg-accent/50 cursor-pointer"
            >
              <div className="flex items-center gap-3">
                <div className="flex size-9 items-center justify-center rounded-lg bg-emerald-500/15 text-emerald-500">
                  <Blocks className="size-4" />
                </div>
                <div>
                  <p className="text-sm font-medium">Modrinth 模组检索</p>
                  <p className="text-xs text-muted-foreground">
                    Sodium、Iris、Lithium 等热门资源
                  </p>
                </div>
              </div>
              <ArrowRight className="size-4 text-muted-foreground" />
            </button>

            <button
              type="button"
              onClick={() => onNavigate("downloads")}
              className="flex w-full items-center justify-between rounded-lg border p-3 text-left transition hover:bg-accent/50 cursor-pointer"
            >
              <div className="flex items-center gap-3">
                <div className="flex size-9 items-center justify-center rounded-lg bg-sky-500/15 text-sky-500">
                  <Download className="size-4" />
                </div>
                <div>
                  <p className="text-sm font-medium">游戏版本中心</p>
                  <p className="text-xs text-muted-foreground">
                    查看 Mojang 正式版与最新快照清单
                  </p>
                </div>
              </div>
              <ArrowRight className="size-4 text-muted-foreground" />
            </button>

            <button
              type="button"
              onClick={() => onNavigate("accounts")}
              className="flex w-full items-center justify-between rounded-lg border p-3 text-left transition hover:bg-accent/50 cursor-pointer"
            >
              <div className="flex items-center gap-3">
                <div className="flex size-9 items-center justify-center rounded-lg bg-amber-500/15 text-amber-500">
                  <UserCircle2 className="size-4" />
                </div>
                <div>
                  <p className="text-sm font-medium">切换玩家账号</p>
                  <p className="text-xs text-muted-foreground">
                    当前角色：{accountLabel}
                  </p>
                </div>
              </div>
              <ArrowRight className="size-4 text-muted-foreground" />
            </button>

            <button
              type="button"
              onClick={() => onNavigate("settings")}
              className="flex w-full items-center justify-between rounded-lg border p-3 text-left transition hover:bg-accent/50 cursor-pointer"
            >
              <div className="flex items-center gap-3">
                <div className="flex size-9 items-center justify-center rounded-lg bg-violet-500/15 text-violet-500">
                  <FolderOpen className="size-4" />
                </div>
                <div>
                  <p className="text-sm font-medium">环境与 Java 设置</p>
                  <p className="text-xs text-muted-foreground">
                    查看目录路径、JVM 探测与核心库信息
                  </p>
                </div>
              </div>
              <ArrowRight className="size-4 text-muted-foreground" />
            </button>
          </CardContent>
        </Card>
      </div>
    </div>
  );
}
