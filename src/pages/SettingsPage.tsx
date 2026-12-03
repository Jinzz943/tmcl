import {
  Blocks,
  Cpu,
  ExternalLink,
  FolderOpen,
  Monitor,
  Moon,
  SlidersHorizontal,
} from "lucide-react";
import { GlobalGameSettingsPanel } from "@/components/settings/GlobalGameSettingsPanel";
import { JavaRuntimePanel } from "@/components/settings/JavaRuntimePanel";
import type { JavaRuntimeInfo, LauncherInfo } from "@/types/launcher";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { Label } from "@/components/ui/label";
import { Separator } from "@/components/ui/separator";
import { Slider } from "@/components/ui/slider";
import { Switch } from "@/components/ui/switch";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";

interface SettingsPageProps {
  launcherInfo: LauncherInfo | null;
  javaRuntimes: JavaRuntimeInfo[];
  theme: "dark" | "light";
  sidebarCollapsed: boolean;
  defaultMemoryMb: number;
  instanceCount: number;
  inheritingInstanceCount: number;
  isRefreshing: boolean;
  onToggleTheme: () => void;
  onToggleSidebar: () => void;
  onChangeDefaultMemory: (mb: number) => void;
  onRefresh: () => void;
}

export function SettingsPage({
  launcherInfo,
  javaRuntimes,
  theme,
  sidebarCollapsed,
  defaultMemoryMb,
  instanceCount,
  inheritingInstanceCount,
  isRefreshing: _isRefreshing,
  onToggleTheme,
  onToggleSidebar,
  onChangeDefaultMemory,
  onRefresh,
}: SettingsPageProps) {
  return (
    <Tabs defaultValue="general" className="space-y-6">
      <TabsList className="max-w-full overflow-x-auto">
        <TabsTrigger value="general" className="gap-1.5">
          <SlidersHorizontal className="size-3.5" />
          通用与外观
        </TabsTrigger>
        <TabsTrigger value="game" className="gap-1.5">
          <Monitor className="size-3.5" />
          游戏设置
        </TabsTrigger>
        <TabsTrigger value="java" className="gap-1.5">
          <Cpu className="size-3.5" />
          Java 运行时 ({javaRuntimes.length})
        </TabsTrigger>
        <TabsTrigger value="core" className="gap-1.5">
          <Blocks className="size-3.5" />
          核心依赖与关于
        </TabsTrigger>
      </TabsList>

      {/* General & Appearance */}
      <TabsContent value="general" className="space-y-6">
        <Card>
          <CardHeader>
            <CardTitle className="text-base">界面与偏好</CardTitle>
            <CardDescription>
              自定义 TMCL 启动器的主题外观与新实例默认参数
            </CardDescription>
          </CardHeader>
          <CardContent className="space-y-5">
            <div className="flex items-center justify-between gap-4">
              <div className="space-y-0.5">
                <Label
                  htmlFor="switch-dark-mode"
                  className="flex items-center gap-2"
                >
                  <Moon className="size-4 text-primary" />
                  深色外观模式
                </Label>
                <p className="text-xs text-muted-foreground">
                  在深色与浅色主题之间实时切换
                </p>
              </div>
              <Switch
                id="switch-dark-mode"
                checked={theme === "dark"}
                onCheckedChange={onToggleTheme}
              />
            </div>

            <Separator />

            <div className="flex items-center justify-between gap-4">
              <div className="space-y-0.5">
                <Label htmlFor="switch-sidebar-compact">紧凑侧边栏模式</Label>
                <p className="text-xs text-muted-foreground">
                  收起导航文字仅保留图标，扩大内容展示区域
                </p>
              </div>
              <Switch
                id="switch-sidebar-compact"
                checked={sidebarCollapsed}
                onCheckedChange={onToggleSidebar}
              />
            </div>

            <Separator />

            <div className="space-y-3">
              <div className="flex items-center justify-between">
                <div className="space-y-0.5">
                  <Label>新建实例默认最大内存</Label>
                  <p className="text-xs text-muted-foreground">
                    创建新 Minecraft 实例时预设的 JVM 堆内存上限
                  </p>
                </div>
                <Badge variant="secondary" className="font-mono">
                  {defaultMemoryMb} MB
                </Badge>
              </div>
              <Slider
                min={1024}
                max={16384}
                step={512}
                value={[defaultMemoryMb]}
                onValueChange={([val]) => onChangeDefaultMemory(val)}
              />
            </div>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2 text-base">
              <FolderOpen className="size-4 text-primary" />
              存储路径
            </CardTitle>
            <CardDescription>
              启动器配置与 Minecraft 客户端文件的本地目录位置
            </CardDescription>
          </CardHeader>
          <CardContent className="space-y-3 text-sm">
            <div className="flex flex-col justify-between gap-1 rounded-lg border bg-muted/40 p-3 sm:flex-row sm:items-center">
              <span className="text-xs font-medium text-muted-foreground">
                启动器数据目录
              </span>
              <code className="font-mono text-xs">
                {launcherInfo?.dataDir ?? "-"}
              </code>
            </div>
            <div className="flex flex-col justify-between gap-1 rounded-lg border bg-muted/40 p-3 sm:flex-row sm:items-center">
              <span className="text-xs font-medium text-muted-foreground">
                Minecraft 游戏目录
              </span>
              <code className="font-mono text-xs">
                {launcherInfo?.minecraftDir ?? "-"}
              </code>
            </div>
          </CardContent>
        </Card>
      </TabsContent>

      <TabsContent value="game" className="space-y-6">
        <GlobalGameSettingsPanel
          instanceCount={instanceCount}
          inheritingInstanceCount={inheritingInstanceCount}
        />
      </TabsContent>

      {/* Java Runtimes */}
      <TabsContent value="java" className="space-y-6">
        <JavaRuntimePanel onRuntimesChanged={onRefresh} />
      </TabsContent>

      {/* Core Crates & About */}
      <TabsContent value="core" className="space-y-6">
        <Card>
          <CardHeader>
            <CardTitle className="text-base">
              权威 Minecraft Rust 核心依赖
            </CardTitle>
            <CardDescription>
              TMCL 后端由以下开源 Rust 生态库驱动（运行环境：
              {launcherInfo?.os ?? "-"} / {launcherInfo?.arch ?? "-"}）
            </CardDescription>
          </CardHeader>
          <CardContent>
            <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
              {(launcherInfo?.coreCrates ?? []).map((crate) => (
                <div
                  key={crate.name}
                  className="flex flex-col justify-between rounded-lg border bg-muted/30 p-4"
                >
                  <div>
                    <div className="flex items-center justify-between gap-2">
                      <span className="font-mono text-sm font-semibold text-primary">
                        {crate.name}
                      </span>
                      <Badge
                        variant="secondary"
                        className="font-mono text-[11px]"
                      >
                        v{crate.version}
                      </Badge>
                    </div>
                    <p className="mt-2 text-xs leading-relaxed text-muted-foreground">
                      {crate.role}
                    </p>
                  </div>

                  <div className="mt-3">
                    <Button
                      variant="link"
                      size="sm"
                      className="h-auto p-0"
                      asChild
                    >
                      <a
                        href={crate.repository}
                        target="_blank"
                        rel="noreferrer"
                      >
                        查看 GitHub 仓库
                        <ExternalLink className="size-3" />
                      </a>
                    </Button>
                  </div>
                </div>
              ))}
            </div>
          </CardContent>
        </Card>
      </TabsContent>
    </Tabs>
  );
}
