import { useEffect, useMemo, useState } from "react";
import { Download, Globe, Plus, Search, Sparkles, XCircle } from "lucide-react";
import { toast } from "sonner";
import type {
  ClientDownloadConfig,
  ClientDownloadProgress,
  DownloadProviderKind,
  InstalledClient,
} from "@/types/clientDownload";
import type { MinecraftVersionManifest } from "@/types/launcher";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import {
  Empty,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@/components/ui/empty";
import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
} from "@/components/ui/input-group";
import { Label } from "@/components/ui/label";
import { Progress } from "@/components/ui/progress";
import { Skeleton } from "@/components/ui/skeleton";
import { Switch } from "@/components/ui/switch";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { cn } from "@/lib/utils";
import {
  cancelClientDownload,
  downloadMinecraftClient,
  fetchMinecraftVersions,
  getClientDownloadConfig,
  isTauriRuntime,
  listenClientDownloadProgress,
  listInstalledClients,
  updateClientDownloadConfig,
} from "@/services/tauri";

interface DownloadsPageProps {
  manifest: MinecraftVersionManifest | null;
  minecraftDir?: string | null;
  isRefreshing: boolean;
  onManifestUpdated: (manifest: MinecraftVersionManifest) => void;
  onCreateWithVersion: (versionId: string) => void;
}

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  if (bytes < 1024) return `${Math.round(bytes)} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) {
    return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
  }
  return `${(bytes / 1024 / 1024 / 1024).toFixed(2)} GB`;
}

function errorText(error: unknown): string {
  if (error instanceof Error) return error.message;
  return String(error);
}

function sourceName(source: string): string {
  return source === "bmclapi" ? "镜像" : "官方源";
}

function progressTitle(progress: ClientDownloadProgress): string {
  const id = progress.versionId;
  switch (progress.stage) {
    case "completed":
      return id ? `已完成 ${id}` : "下载完成";
    case "failed":
      return id ? `${id} 下载失败` : "下载失败";
    case "cancelled":
      return id ? `已取消 ${id}` : "已取消下载";
    default:
      return id ? `正在下载 ${id}` : "下载进度";
  }
}

export function DownloadsPage({
  manifest,
  minecraftDir,
  isRefreshing,
  onManifestUpdated,
  onCreateWithVersion,
}: DownloadsPageProps) {
  const [filterType, setFilterType] = useState<"release" | "snapshot" | "all">(
    "release",
  );
  const [search, setSearch] = useState("");
  const [config, setConfig] = useState<ClientDownloadConfig | null>(null);
  const [installed, setInstalled] = useState<InstalledClient[]>([]);
  const [savingSource, setSavingSource] = useState(false);
  const [activeTaskId, setActiveTaskId] = useState<string | null>(null);
  const [progress, setProgress] = useState<ClientDownloadProgress | null>(null);

  const installedById = useMemo(
    () => new Map(installed.map((item) => [item.id, item])),
    [installed],
  );

  const filteredVersions = useMemo(() => {
    const list = manifest?.versions ?? [];
    const query = search.trim().toLowerCase();
    return list
      .filter((entry) => {
        if (filterType !== "all" && entry.type !== filterType) {
          return false;
        }
        if (!query) return true;
        return entry.id.toLowerCase().includes(query);
      })
      .slice(0, 60);
  }, [manifest, filterType, search]);

  useEffect(() => {
    let active = true;
    void (async () => {
      try {
        const [nextConfig, nextInstalled] = await Promise.all([
          getClientDownloadConfig(),
          listInstalledClients(),
        ]);
        if (!active) return;
        setConfig(nextConfig);
        setInstalled(nextInstalled);
      } catch (error) {
        if (active) toast.error(errorText(error));
      }
    })();
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    void listenClientDownloadProgress((event) => {
      if (active) setProgress(event);
    }).then((stop) => {
      if (active) unlisten = stop;
      else stop();
    });
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  const releaseLabel = manifest
    ? manifest.latestRelease
    : isRefreshing
      ? "加载中..."
      : "暂无数据";
  const snapshotLabel = manifest
    ? manifest.latestSnapshot
    : isRefreshing
      ? "加载中..."
      : "暂无数据";
  const downloadBusy = Boolean(activeTaskId) || savingSource;

  async function saveConfig(next: ClientDownloadConfig) {
    setSavingSource(true);
    try {
      const saved = await updateClientDownloadConfig(next);
      setConfig(saved);
      const nextManifest = await fetchMinecraftVersions();
      onManifestUpdated(nextManifest);
      toast.success(
        saved.provider === "bmclapi"
          ? "已切换到 BMCLAPI 镜像"
          : "已切换到官方下载源",
      );
    } catch (error) {
      toast.error(errorText(error));
    } finally {
      setSavingSource(false);
    }
  }

  async function handleProvider(provider: DownloadProviderKind) {
    if (!config || config.provider === provider || downloadBusy) return;
    await saveConfig({ ...config, provider });
  }

  async function handleDownload(versionId: string) {
    if (activeTaskId) return;
    const taskId = `client-${versionId}-${Date.now()}`;
    setActiveTaskId(taskId);
    setProgress({
      taskId,
      versionId,
      stage: "preparing",
      currentFile: "",
      completedFiles: 0,
      totalFiles: 0,
      downloadedBytes: 0,
      totalBytes: 0,
      percent: 0,
      message: `正在准备下载 ${versionId}`,
    });
    try {
      const result = await downloadMinecraftClient(versionId, taskId);
      setInstalled((current) => [
        result,
        ...current.filter((item) => item.id !== result.id),
      ]);
      toast.success(`已安装 Minecraft ${result.id}`);
    } catch (error) {
      const message = errorText(error);
      if (message.includes("已取消")) {
        toast.info("已取消客户端下载");
      } else {
        toast.error(message);
      }
    } finally {
      setActiveTaskId(null);
    }
  }

  async function handleCancel() {
    if (!activeTaskId) return;
    try {
      await cancelClientDownload(activeTaskId);
    } catch (error) {
      toast.error(errorText(error));
    }
  }

  function renderDownloadButton(versionId: string, prominent = false) {
    const current = progress?.versionId === versionId && activeTaskId;
    return (
      <Button
        size="sm"
        variant={
          prominent || !installedById.has(versionId) ? "default" : "outline"
        }
        disabled={downloadBusy}
        onClick={() => void handleDownload(versionId)}
      >
        <Download className="size-3.5" />
        {current
          ? "下载中"
          : installedById.has(versionId)
            ? "重新下载"
            : "下载"}
      </Button>
    );
  }

  return (
    <div className="space-y-6">
      {!isTauriRuntime() && (
        <Alert>
          <Globe className="size-4" />
          <AlertTitle>浏览器预览</AlertTitle>
          <AlertDescription>
            下载只会模拟进度，并记在本地预览状态里。桌面端会把客户端、依赖库和资源写入
            Minecraft 目录。
          </AlertDescription>
        </Alert>
      )}

      <Card>
        <CardHeader>
          <CardTitle className="flex items-center gap-2 text-base">
            <Globe className="size-4 text-primary" />
            下载源
          </CardTitle>
          <CardDescription>
            官方源直接访问 Mojang。镜像源使用 BMCLAPI
            获取同一批文件，失败后可以回退官方源。
          </CardDescription>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
            <button
              type="button"
              disabled={!config || downloadBusy}
              aria-pressed={config?.provider === "official"}
              onClick={() => void handleProvider("official")}
              className={cn(
                "rounded-lg border p-3 text-left transition hover:bg-accent/40 disabled:cursor-not-allowed disabled:opacity-60",
                config?.provider === "official" &&
                  "border-primary bg-primary/5",
              )}
            >
              <p className="text-sm font-medium">官方下载源</p>
              <p className="mt-1 text-xs leading-relaxed text-muted-foreground">
                piston-meta、piston-data、libraries.minecraft.net 与
                resources.download.minecraft.net
              </p>
            </button>
            <button
              type="button"
              disabled={!config || downloadBusy}
              aria-pressed={config?.provider === "bmclapi"}
              onClick={() => void handleProvider("bmclapi")}
              className={cn(
                "rounded-lg border p-3 text-left transition hover:bg-accent/40 disabled:cursor-not-allowed disabled:opacity-60",
                config?.provider === "bmclapi" && "border-primary bg-primary/5",
              )}
            >
              <p className="text-sm font-medium">镜像下载源</p>
              <p className="mt-1 text-xs leading-relaxed text-muted-foreground">
                BMCLAPI（bmclapi2.bangbang93.com）。镜像没有的第三方地址仍使用原链接。
              </p>
            </button>
          </div>

          {config?.provider === "bmclapi" && (
            <div className="flex items-center justify-between gap-4 rounded-lg border px-3 py-2.5">
              <div className="space-y-0.5">
                <Label htmlFor="mirror-fallback">镜像失败时改用官方源</Label>
                <p className="text-xs text-muted-foreground">
                  关闭后，BMCLAPI 失败就不会再请求对应的 Mojang 地址。
                </p>
              </div>
              <Switch
                id="mirror-fallback"
                checked={config.fallbackToOfficial}
                disabled={downloadBusy}
                onCheckedChange={(checked) =>
                  void saveConfig({ ...config, fallbackToOfficial: checked })
                }
              />
            </div>
          )}

          <p className="text-xs text-muted-foreground">
            客户端、依赖库和游戏资源会安装到
            {minecraftDir ? ` ${minecraftDir} ` : " Minecraft 目录 "}
            下的 versions、libraries 与 assets。已校验过的文件会直接跳过。
          </p>
        </CardContent>
      </Card>

      {progress && (
        <Card>
          <CardHeader className="gap-3 sm:flex-row sm:items-center sm:justify-between">
            <div>
              <CardTitle className="text-base">
                {progressTitle(progress)}
              </CardTitle>
              <CardDescription>{progress.message}</CardDescription>
            </div>
            {activeTaskId && (
              <Button
                variant="destructive"
                size="sm"
                onClick={() => void handleCancel()}
              >
                <XCircle className="size-3.5" />
                取消
              </Button>
            )}
          </CardHeader>
          <CardContent className="space-y-2">
            <div className="flex items-center justify-between gap-3 text-xs text-muted-foreground">
              <span>
                {progress.totalFiles > 0
                  ? `${progress.completedFiles} / ${progress.totalFiles} 个文件`
                  : "正在准备文件列表"}
              </span>
              <span className="font-mono">
                {formatBytes(progress.downloadedBytes)}
                {progress.totalBytes > 0
                  ? ` / ${formatBytes(progress.totalBytes)}`
                  : ""}
                {" · "}
                {Math.round(progress.percent)}%
              </span>
            </div>
            <Progress value={progress.percent} />
            {progress.currentFile && (
              <p className="truncate text-xs text-muted-foreground">
                {progress.currentFile}
              </p>
            )}
          </CardContent>
        </Card>
      )}

      <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
        <Card className="border-primary/25 bg-primary/5 py-5">
          <CardHeader>
            <CardDescription className="flex items-center gap-1.5 text-primary">
              <Sparkles className="size-3.5" />
              最新正式版
            </CardDescription>
            <div className="flex flex-wrap items-center justify-between gap-3 pt-1">
              <CardTitle className="font-mono text-2xl">
                {releaseLabel}
              </CardTitle>
              {manifest?.latestRelease && (
                <div className="flex flex-wrap gap-2">
                  {renderDownloadButton(manifest.latestRelease, true)}
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={() => onCreateWithVersion(manifest.latestRelease)}
                  >
                    <Plus className="size-3.5" />
                    创建实例
                  </Button>
                </div>
              )}
            </div>
          </CardHeader>
        </Card>

        <Card className="py-5">
          <CardHeader>
            <CardDescription className="flex items-center gap-1.5">
              <Download className="size-3.5" />
              最新快照版
            </CardDescription>
            <div className="flex flex-wrap items-center justify-between gap-3 pt-1">
              <CardTitle className="font-mono text-2xl">
                {snapshotLabel}
              </CardTitle>
              {manifest?.latestSnapshot && (
                <div className="flex flex-wrap gap-2">
                  {renderDownloadButton(manifest.latestSnapshot)}
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={() => onCreateWithVersion(manifest.latestSnapshot)}
                  >
                    <Plus className="size-3.5" />
                    尝鲜建档
                  </Button>
                </div>
              )}
            </div>
          </CardHeader>
        </Card>
      </div>

      <Card>
        <CardHeader className="gap-4 sm:flex-row sm:items-center sm:justify-between">
          <div>
            <CardTitle className="text-base">版本清单</CardTitle>
            <CardDescription>
              下载所选版本的客户端、依赖库和游戏资源，或直接创建实例。已安装{" "}
              {installed.length} 个版本。
            </CardDescription>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <InputGroup className="w-48">
              <InputGroupAddon>
                <Search />
              </InputGroupAddon>
              <InputGroupInput
                value={search}
                onChange={(event) => setSearch(event.target.value)}
                placeholder="筛选版本号..."
              />
            </InputGroup>
            <Tabs
              value={filterType}
              onValueChange={(value) =>
                setFilterType(value as "release" | "snapshot" | "all")
              }
            >
              <TabsList>
                <TabsTrigger value="release">正式版</TabsTrigger>
                <TabsTrigger value="snapshot">快照版</TabsTrigger>
                <TabsTrigger value="all">全部</TabsTrigger>
              </TabsList>
            </Tabs>
          </div>
        </CardHeader>

        <CardContent>
          {!manifest && isRefreshing ? (
            <div className="space-y-2">
              {Array.from({ length: 6 }).map((_, index) => (
                <Skeleton key={index} className="h-10 w-full" />
              ))}
            </div>
          ) : filteredVersions.length === 0 ? (
            <Empty className="border-0">
              <EmptyHeader>
                <EmptyMedia variant="icon">
                  <Search />
                </EmptyMedia>
                <EmptyTitle>未找到匹配的 Minecraft 版本</EmptyTitle>
                <EmptyDescription>
                  换一个版本号，或切换正式版、快照和全部。
                </EmptyDescription>
              </EmptyHeader>
            </Empty>
          ) : (
            <div className="overflow-hidden rounded-lg border">
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>版本</TableHead>
                    <TableHead>类型</TableHead>
                    <TableHead className="hidden sm:table-cell">
                      发布日期
                    </TableHead>
                    <TableHead className="text-right">操作</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {filteredVersions.map((version) => {
                    const installedVersion = installedById.get(version.id);
                    return (
                      <TableRow key={version.id}>
                        <TableCell className="font-mono font-medium">
                          <div className="flex flex-wrap items-center gap-2">
                            <span>{version.id}</span>
                            {installedVersion && (
                              <Badge variant="secondary">
                                已安装 · {sourceName(installedVersion.source)}
                              </Badge>
                            )}
                          </div>
                        </TableCell>
                        <TableCell>
                          <Badge
                            variant={
                              version.type === "release"
                                ? "default"
                                : "secondary"
                            }
                          >
                            {version.type === "release"
                              ? "正式版"
                              : version.type === "snapshot"
                                ? "快照版"
                                : version.type}
                          </Badge>
                        </TableCell>
                        <TableCell className="hidden text-muted-foreground sm:table-cell">
                          {version.releaseTime?.slice(0, 10) ?? "—"}
                        </TableCell>
                        <TableCell className="text-right">
                          <div className="flex flex-wrap justify-end gap-2">
                            {renderDownloadButton(version.id)}
                            <Button
                              variant="outline"
                              size="sm"
                              onClick={() => onCreateWithVersion(version.id)}
                            >
                              <Plus className="size-3.5" />
                              建档
                            </Button>
                          </div>
                        </TableCell>
                      </TableRow>
                    );
                  })}
                </TableBody>
              </Table>
            </div>
          )}
        </CardContent>
      </Card>
    </div>
  );
}
