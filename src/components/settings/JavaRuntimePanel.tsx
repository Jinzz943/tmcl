import { useCallback, useEffect, useState } from "react";
import {
  ArrowDown,
  ArrowUp,
  CheckCircle2,
  Download,
  ExternalLink,
  FolderPlus,
  Globe,
  Info,
  RefreshCw,
  ShieldAlert,
  Star,
  Trash2,
  XCircle,
} from "lucide-react";
import { toast } from "sonner";
import type {
  DownloadProgressEvent,
  JavaRuntimeConfig,
  JavaRuntimeEntry,
  ProviderDescriptor,
  VersionMatchResult,
} from "@/types/javaRuntime";
import {
  javaAddManualRuntime,
  javaCancelInstall,
  javaExampleMirrorRules,
  javaGetConfig,
  javaInstallRuntime,
  javaListProviders,
  javaListRuntimes,
  javaMatchMinecraftVersion,
  javaRemoveManualRuntime,
  javaSetGlobalDefault,
  javaUninstallRuntime,
  javaUpdateConfig,
  javaVerifyRuntime,
  listenJavaInstallProgress,
} from "@/services/tauri";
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
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Progress } from "@/components/ui/progress";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Separator } from "@/components/ui/separator";
import { Switch } from "@/components/ui/switch";

interface JavaRuntimePanelProps {
  onRuntimesChanged?: () => void;
}

const TARGET_MAJORS = [8, 17, 21] as const;

export function JavaRuntimePanel({ onRuntimesChanged }: JavaRuntimePanelProps) {
  const [runtimes, setRuntimes] = useState<JavaRuntimeEntry[]>([]);
  const [config, setConfig] = useState<JavaRuntimeConfig | null>(null);
  const [providers, setProviders] = useState<ProviderDescriptor[]>([]);
  const [loading, setLoading] = useState(false);

  // Manual path input
  const [manualPath, setManualPath] = useState("");
  const [addingManual, setAddingManual] = useState(false);

  // Managed directory edit
  const [managedDirInput, setManagedDirInput] = useState("");

  // Active download state
  const [activeTaskId, setActiveTaskId] = useState<string | null>(null);
  const [progress, setProgress] = useState<DownloadProgressEvent | null>(null);
  const [preferredProvider, setPreferredProvider] = useState<string>("auto");

  // Version rule tester
  const [testMcVersion, setTestMcVersion] = useState("1.21.4");
  const [matchResult, setMatchResult] = useState<VersionMatchResult | null>(
    null,
  );

  const loadAll = useCallback(async () => {
    setLoading(true);
    try {
      const [rtList, cfg, provList] = await Promise.all([
        javaListRuntimes(),
        javaGetConfig(),
        javaListProviders(),
      ]);
      setRuntimes(rtList);
      setConfig(cfg);
      setManagedDirInput(cfg.managedInstallDir);
      setProviders(provList);
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  useEffect(() => {
    let unlisten: (() => void) | null = null;
    void listenJavaInstallProgress((evt) => {
      setProgress(evt);
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    const trimmed = testMcVersion.trim();
    if (!trimmed) {
      setMatchResult(null);
      return;
    }
    void javaMatchMinecraftVersion(trimmed)
      .then(setMatchResult)
      .catch(() => setMatchResult(null));
  }, [testMcVersion]);

  async function handleInstall(major: number) {
    const taskId = `ui-java${major}-${Date.now()}`;
    setActiveTaskId(taskId);
    setProgress({
      taskId,
      majorVersion: major,
      providerId: preferredProvider,
      providerName:
        preferredProvider === "auto" ? "按优先级自动选择" : preferredProvider,
      stage: "queryMetadata",
      downloadedBytes: 0,
      totalBytes: null,
      percent: 2,
      message: `正在查询 Java ${major} 构建元数据...`,
    });

    try {
      const installed = await javaInstallRuntime(
        major,
        preferredProvider === "auto" ? null : preferredProvider,
        taskId,
      );
      toast.success(
        `Java ${installed.majorVersion ?? major}（${installed.fullVersion}）安装并验证成功`,
      );
      await loadAll();
      onRuntimesChanged?.();
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
    } finally {
      setActiveTaskId(null);
    }
  }

  async function handleCancelInstall() {
    if (!activeTaskId) return;
    await javaCancelInstall(activeTaskId);
    toast.info("已发送取消下载请求");
  }

  async function handleUninstall(rt: JavaRuntimeEntry) {
    try {
      await javaUninstallRuntime(rt.id);
      toast.success(`已卸载托管运行时 Java ${rt.majorVersion ?? ""}`);
      await loadAll();
      onRuntimesChanged?.();
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleVerify(rt: JavaRuntimeEntry) {
    try {
      const res = await javaVerifyRuntime(rt.id);
      if (res.verificationStatus === "verified") {
        toast.success(
          `校验通过：Java ${res.majorVersion} (${res.fullVersion}, ${res.arch})`,
        );
      } else {
        toast.warning(`未通过校验：${res.verificationError ?? "未知原因"}`);
      }
      await loadAll();
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleSetDefault(rt: JavaRuntimeEntry | null) {
    try {
      const selection =
        rt === null
          ? null
          : rt.isManaged
            ? { type: "managedId" as const, value: rt.id }
            : { type: "manualPath" as const, value: rt.path };
      const updated = await javaSetGlobalDefault(selection);
      setConfig(updated);
      toast.success(
        rt
          ? `已将 Java ${rt.majorVersion ?? ""} 设为全局默认`
          : "已恢复按 Minecraft 版本自动匹配",
      );
      await loadAll();
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleAddManual() {
    const trimmed = manualPath.trim();
    if (!trimmed) {
      toast.warning("请输入 java.exe 的完整路径");
      return;
    }
    setAddingManual(true);
    try {
      const added = await javaAddManualRuntime(trimmed);
      setManualPath("");
      toast.success(
        `已识别并添加 Java ${added.majorVersion}（${added.vendor} · ${added.arch}）`,
      );
      await loadAll();
      onRuntimesChanged?.();
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
    } finally {
      setAddingManual(false);
    }
  }

  async function handleRemoveManual(path: string) {
    try {
      await javaRemoveManualRuntime(path);
      toast.success("已从列表移除手动路径（不会删除磁盘文件）");
      await loadAll();
      onRuntimesChanged?.();
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
    }
  }

  async function saveConfigPatch(patch: Partial<JavaRuntimeConfig>) {
    if (!config) return;
    try {
      const updated = await javaUpdateConfig({ ...config, ...patch });
      setConfig(updated);
      toast.success("已保存 Java 运行时配置");
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
    }
  }

  async function toggleProvider(id: string, enabled: boolean) {
    if (!config) return;
    const nextProviders = config.providers.map((p) =>
      p.id === id ? { ...p, enabled } : p,
    );
    await saveConfigPatch({ providers: nextProviders });
  }

  async function moveProvider(id: string, direction: -1 | 1) {
    if (!config) return;
    const sorted = [...config.providers].sort(
      (a, b) => a.priority - b.priority,
    );
    const idx = sorted.findIndex((p) => p.id === id);
    const target = idx + direction;
    if (idx < 0 || target < 0 || target >= sorted.length) return;
    [sorted[idx], sorted[target]] = [sorted[target], sorted[idx]];
    const normalized = sorted.map((p, i) => ({ ...p, priority: i + 1 }));
    await saveConfigPatch({ providers: normalized });
  }

  async function handleLoadMirrorExamples() {
    if (!config) return;
    try {
      const examples = await javaExampleMirrorRules();
      await saveConfigPatch({
        mirror: {
          ...config.mirror,
          rules: examples,
        },
      });
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
    }
  }

  const sortedProviderConfigs = [...(config?.providers ?? [])].sort(
    (a, b) => a.priority - b.priority,
  );

  return (
    <div className="space-y-6">
      {/* 1. 按需下载 8 / 17 / 21 并存 */}
      <Card>
        <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-4">
          <div>
            <CardTitle className="text-base">
              托管运行时下载（8 / 17 / 21 多版本并存）
            </CardTitle>
            <CardDescription>
              下载到启动器独立托管目录，自动进行 HTTPS 与 SHA-256 / SHA-1
              校验，主来源失败时自动回退
            </CardDescription>
          </div>
          <div className="flex items-center gap-2">
            <Select
              value={preferredProvider}
              onValueChange={setPreferredProvider}
            >
              <SelectTrigger className="w-[190px]">
                <SelectValue placeholder="下载来源策略" />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="auto">按配置优先级自动回退</SelectItem>
                {providers.map((p) => (
                  <SelectItem key={p.id} value={p.id}>
                    优先：{p.displayName}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="flex flex-wrap items-center gap-2.5">
            {TARGET_MAJORS.map((major) => {
              const hasInstalled = runtimes.some(
                (r) =>
                  r.verificationStatus === "verified" &&
                  r.majorVersion === major &&
                  r.is64bit,
              );
              return (
                <Button
                  key={major}
                  variant={hasInstalled ? "outline" : "default"}
                  size="sm"
                  disabled={Boolean(activeTaskId)}
                  onClick={() => void handleInstall(major)}
                >
                  <Download className="size-3.5" />
                  下载 Java {major}
                  {hasInstalled ? "（已有可用）" : ""}
                </Button>
              );
            })}
            {activeTaskId && (
              <Button
                variant="destructive"
                size="sm"
                onClick={() => void handleCancelInstall()}
              >
                <XCircle className="size-3.5" />
                取消下载
              </Button>
            )}
          </div>

          {progress && activeTaskId && (
            <div className="space-y-2 rounded-lg border bg-muted/40 p-3">
              <div className="flex items-center justify-between gap-2 text-xs">
                <span className="font-medium">{progress.message}</span>
                <span className="font-mono text-muted-foreground">
                  {Math.round(progress.percent)}%
                </span>
              </div>
              <Progress value={progress.percent} className="h-1.5" />
            </div>
          )}
        </CardContent>
      </Card>

      {/* 2. 已发现与托管运行时列表 */}
      <Card>
        <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-4">
          <div>
            <CardTitle className="text-base">
              已识别的 Java 运行时（{runtimes.length}）
            </CardTitle>
            <CardDescription>
              自动扫描
              JAVA_HOME、PATH、主流发行商目录、托管目录与手动路径并去重；未验证项绝不自动选用
            </CardDescription>
          </div>
          <div className="flex items-center gap-2">
            {config?.globalDefault && (
              <Button
                variant="ghost"
                size="sm"
                onClick={() => void handleSetDefault(null)}
              >
                清除全局默认
              </Button>
            )}
            <Button
              variant="outline"
              size="sm"
              disabled={loading}
              onClick={() => void loadAll()}
            >
              <RefreshCw className="size-3.5" />
              重新扫描
            </Button>
          </div>
        </CardHeader>
        <CardContent className="space-y-4">
          {/* 手动指定路径 */}
          <div className="flex flex-col gap-2 sm:flex-row">
            <Input
              value={manualPath}
              onChange={(e) => setManualPath(e.target.value)}
              placeholder="手动指定 java.exe 完整路径，如 C:\Program Files\Java\jdk-21\bin\java.exe"
              className="font-mono text-xs"
            />
            <Button
              variant="secondary"
              size="sm"
              disabled={addingManual}
              onClick={() => void handleAddManual()}
              className="shrink-0"
            >
              <FolderPlus className="size-3.5" />
              {addingManual ? "验证中..." : "添加手动路径"}
            </Button>
          </div>

          {runtimes.length === 0 ? (
            <Alert>
              <Info className="size-4" />
              <AlertTitle>未检测到可用 Java</AlertTitle>
              <AlertDescription>
                可点击上方按钮按需下载 Java 8 / 17 / 21，或手动指定本机 java.exe
                路径。
              </AlertDescription>
            </Alert>
          ) : (
            <div className="space-y-2.5">
              {runtimes.map((rt) => {
                const verified = rt.verificationStatus === "verified";
                return (
                  <div
                    key={rt.id}
                    className="rounded-lg border bg-muted/25 p-3.5 space-y-2"
                  >
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <Badge variant={verified ? "default" : "destructive"}>
                          {verified ? (
                            <CheckCircle2 className="mr-1 size-3" />
                          ) : (
                            <ShieldAlert className="mr-1 size-3" />
                          )}
                          {rt.majorVersion
                            ? `Java ${rt.majorVersion}`
                            : "未验证"}
                        </Badge>
                        <Badge
                          variant="outline"
                          className="font-mono text-[11px]"
                        >
                          {rt.runtimeKind.toUpperCase()} · {rt.arch}
                          {rt.is64bit ? " (64-bit)" : " (32-bit)"}
                        </Badge>
                        <Badge variant="secondary">{rt.sourceDetail}</Badge>
                        {rt.isDefault && (
                          <Badge className="bg-amber-500/20 text-amber-500 border-amber-500/40">
                            <Star className="mr-1 size-3" />
                            全局默认
                          </Badge>
                        )}
                      </div>

                      <div className="flex flex-wrap items-center gap-1.5">
                        {verified && rt.is64bit && !rt.isDefault && (
                          <Button
                            variant="outline"
                            size="sm"
                            className="h-7 text-xs"
                            onClick={() => void handleSetDefault(rt)}
                          >
                            设为默认
                          </Button>
                        )}
                        <Button
                          variant="ghost"
                          size="sm"
                          className="h-7 text-xs"
                          onClick={() => void handleVerify(rt)}
                        >
                          校验
                        </Button>
                        {rt.isManaged ? (
                          <Button
                            variant="ghost"
                            size="sm"
                            className="h-7 text-xs text-destructive hover:text-destructive"
                            onClick={() => void handleUninstall(rt)}
                          >
                            <Trash2 className="size-3" />
                            卸载
                          </Button>
                        ) : rt.origin === "manual" ? (
                          <Button
                            variant="ghost"
                            size="sm"
                            className="h-7 text-xs text-muted-foreground"
                            onClick={() => void handleRemoveManual(rt.path)}
                          >
                            移除记录
                          </Button>
                        ) : null}
                      </div>
                    </div>

                    <code className="block text-xs text-foreground/90 break-all">
                      {rt.path}
                    </code>
                    <p className="text-xs text-muted-foreground">
                      {verified
                        ? `${rt.vendor} · ${rt.fullVersion}`
                        : `验证失败：${rt.verificationError ?? "无法识别"}`}
                    </p>
                  </div>
                );
              })}
            </div>
          )}
        </CardContent>
      </Card>

      {/* 3. 来源优先级、自动下载、托管目录与镜像加速 */}
      {config && (
        <Card>
          <CardHeader>
            <CardTitle className="text-base">
              来源优先级、自动下载与镜像加速配置
            </CardTitle>
            <CardDescription>
              可自由启停与调整下载来源顺序；镜像作为官方来源的下载加速层，不写死特定服务商
            </CardDescription>
          </CardHeader>
          <CardContent className="space-y-5">
            <div className="flex items-center justify-between gap-4">
              <div className="space-y-0.5">
                <Label>缺失兼容 Java 时自动下载</Label>
                <p className="text-xs text-muted-foreground">
                  若本机已有兼容版本将优先复用，仅在缺失时按下方来源优先级自动下载
                </p>
              </div>
              <Switch
                checked={config.autoDownload}
                onCheckedChange={(checked) =>
                  void saveConfigPatch({ autoDownload: checked })
                }
              />
            </div>

            <Separator />

            <div className="space-y-2.5">
              <Label>可插拔下载来源（按优先级从上到下依次尝试）</Label>
              <div className="space-y-2">
                {sortedProviderConfigs.map((pCfg, idx) => {
                  const meta = providers.find((p) => p.id === pCfg.id);
                  return (
                    <div
                      key={pCfg.id}
                      className="flex flex-wrap items-center justify-between gap-3 rounded-lg border bg-muted/20 p-3"
                    >
                      <div className="space-y-0.5 min-w-0 flex-1">
                        <div className="flex flex-wrap items-center gap-2">
                          <Badge
                            variant="outline"
                            className="font-mono text-[11px]"
                          >
                            #{idx + 1}
                          </Badge>
                          <span className="text-sm font-medium">
                            {meta?.displayName ?? pCfg.id}
                          </span>
                          {meta?.optional && (
                            <Badge variant="secondary" className="text-[10px]">
                              可选来源
                            </Badge>
                          )}
                        </div>
                        <p className="text-xs text-muted-foreground">
                          {meta?.description}
                        </p>
                      </div>

                      <div className="flex items-center gap-1.5">
                        {meta?.documentationUrl && (
                          <Button variant="ghost" size="icon-sm" asChild>
                            <a
                              href={meta.documentationUrl}
                              target="_blank"
                              rel="noreferrer"
                              title="查看官方 API 文档"
                            >
                              <ExternalLink className="size-3.5" />
                            </a>
                          </Button>
                        )}
                        <Button
                          variant="outline"
                          size="icon-sm"
                          disabled={idx === 0}
                          onClick={() => void moveProvider(pCfg.id, -1)}
                          aria-label="提高优先级"
                        >
                          <ArrowUp className="size-3.5" />
                        </Button>
                        <Button
                          variant="outline"
                          size="icon-sm"
                          disabled={idx === sortedProviderConfigs.length - 1}
                          onClick={() => void moveProvider(pCfg.id, 1)}
                          aria-label="降低优先级"
                        >
                          <ArrowDown className="size-3.5" />
                        </Button>
                        <Switch
                          checked={pCfg.enabled}
                          onCheckedChange={(checked) =>
                            void toggleProvider(pCfg.id, checked)
                          }
                        />
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>

            <Separator />

            {/* 托管安装目录 */}
            <div className="space-y-2">
              <Label>托管运行时安装目录</Label>
              <div className="flex flex-col gap-2 sm:flex-row">
                <Input
                  value={managedDirInput}
                  onChange={(e) => setManagedDirInput(e.target.value)}
                  className="font-mono text-xs"
                />
                <Button
                  variant="outline"
                  size="sm"
                  className="shrink-0"
                  onClick={() =>
                    void saveConfigPatch({ managedInstallDir: managedDirInput })
                  }
                >
                  保存目录
                </Button>
              </div>
            </div>

            <Separator />

            {/* 镜像加速层 */}
            <div className="space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div className="space-y-0.5">
                  <Label className="flex items-center gap-1.5">
                    <Globe className="size-4 text-primary" />
                    镜像下载加速层（可选）
                  </Label>
                  <p className="text-xs text-muted-foreground">
                    已配置 {config.mirror.rules.length} 条 URL
                    替换/镜像根规则；支持官方失败后回退或镜像优先
                  </p>
                </div>
                <div className="flex items-center gap-2">
                  <Select
                    value={config.mirror.mode}
                    onValueChange={(val) =>
                      void saveConfigPatch({
                        mirror: {
                          ...config.mirror,
                          mode: val as "fallbackOnly" | "preferMirror",
                        },
                      })
                    }
                  >
                    <SelectTrigger className="w-[165px]">
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="fallbackOnly">
                        官方失败时走镜像
                      </SelectItem>
                      <SelectItem value="preferMirror">
                        优先走镜像加速
                      </SelectItem>
                    </SelectContent>
                  </Select>
                  <Switch
                    checked={config.mirror.enabled}
                    onCheckedChange={(checked) =>
                      void saveConfigPatch({
                        mirror: { ...config.mirror, enabled: checked },
                      })
                    }
                  />
                </div>
              </div>

              {config.mirror.rules.length === 0 && (
                <Button
                  variant="outline"
                  size="sm"
                  onClick={() => void handleLoadMirrorExamples()}
                >
                  载入镜像规则配置模板（默认禁用，可在配置文件中填入实际镜像域名）
                </Button>
              )}
            </div>
          </CardContent>
        </Card>
      )}

      {/* 4. 版本匹配规则预览 */}
      <Card>
        <CardHeader>
          <CardTitle className="text-base">
            Minecraft → Java 版本匹配规则（可配置）
          </CardTitle>
          <CardDescription>
            输入任意 Minecraft 版本号（如
            1.12.2、1.17.1、1.20.1、1.21.4、24w14a）测试当前规则表
          </CardDescription>
        </CardHeader>
        <CardContent className="space-y-3">
          <div className="flex flex-wrap items-center gap-3">
            <Input
              value={testMcVersion}
              onChange={(e) => setTestMcVersion(e.target.value)}
              placeholder="例如 1.21.4 / 1.20.1 / 1.12.2"
              className="max-w-xs font-mono text-xs"
            />
            {matchResult && (
              <div className="flex flex-wrap items-center gap-2 text-xs">
                <Badge>推荐 Java {matchResult.recommendedMajor}</Badge>
                <span className="text-muted-foreground">
                  兼容：{matchResult.compatibleMajors.join(" / ")} ·{" "}
                  {matchResult.ruleDescription}
                </span>
              </div>
            )}
          </div>
          {matchResult && (
            <p className="text-[11px] text-muted-foreground">
              规则依据：{matchResult.referenceSource}
            </p>
          )}
        </CardContent>
      </Card>
    </div>
  );
}
