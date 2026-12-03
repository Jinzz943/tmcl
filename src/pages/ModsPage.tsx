import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  Blocks,
  ChevronLeft,
  ChevronRight,
  Database,
  Download,
  ExternalLink,
  Layers,
  Loader2,
  Package,
  Palette,
  Search,
  Sparkles,
} from "lucide-react";
import { toast } from "sonner";
import { CurseForgeKeyCard } from "@/components/mods/CurseForgeKeyCard";
import {
  describeInstanceFit,
  ImportInstanceDialog,
} from "@/components/mods/ImportInstanceDialog";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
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
import { Input } from "@/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { MOD_LOADERS } from "@/constants/launcher";
import { cn } from "@/lib/utils";
import { getCurseForgeStatus } from "@/services/curseforge";
import {
  importMarketplaceProject,
  searchMarketplace,
} from "@/services/marketplace";
import { isTauriRuntime } from "@/services/tauri";
import type { InstanceProfile } from "@/types/launcher";
import type {
  MarketplaceHit,
  MarketplaceProjectType,
  MarketplaceSearchResponse,
  MarketplaceSort,
  MarketplaceSource,
} from "@/types/marketplace";
import {
  loaderFilterApplies,
  MARKETPLACE_PROJECT_TYPES,
  MARKETPLACE_SORTS,
  MARKETPLACE_SOURCES,
  marketplaceProjectHref,
  marketplaceProjectLabel,
  marketplaceSourceLabel,
} from "@/types/marketplace";

const PAGE_SIZE = 12;

interface ModsPageProps {
  instances: InstanceProfile[];
  selectedInstanceId: string;
  versionIds: string[];
  onOpenCreateInstance: () => void;
}

function formatCount(value: number): string {
  return value.toLocaleString("zh-CN");
}

function formatDate(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "";
  return date.toLocaleDateString("zh-CN");
}

function ProjectMark({
  projectType,
  iconUrl,
  title,
}: {
  projectType: string;
  iconUrl: string | null;
  title: string;
}) {
  const [failed, setFailed] = useState(false);
  if (iconUrl && !failed) {
    return (
      <img
        src={iconUrl}
        alt=""
        className="size-12 rounded-md object-cover"
        onError={() => setFailed(true)}
      />
    );
  }
  const Icon =
    projectType === "shader"
      ? Sparkles
      : projectType === "resourcepack"
        ? Palette
        : projectType === "datapack"
          ? Database
          : projectType === "modpack"
            ? Package
            : Blocks;
  return (
    <div
      className="flex size-12 items-center justify-center rounded-md bg-muted text-muted-foreground"
      aria-label={title}
    >
      <Icon className="size-5" />
    </div>
  );
}

export function ModsPage({
  instances,
  selectedInstanceId,
  versionIds,
  onOpenCreateInstance,
}: ModsPageProps) {
  const selectedInstance =
    instances.find((item) => item.id === selectedInstanceId) ?? null;
  const [source, setSource] = useState<MarketplaceSource>("modrinth");
  const [cfReady, setCfReady] = useState(false);
  const [cfHint, setCfHint] = useState<string | null>(null);
  const [cfKnown, setCfKnown] = useState(false);
  const [draftQuery, setDraftQuery] = useState("");
  const [query, setQuery] = useState("");
  const [projectType, setProjectType] = useState<
    MarketplaceProjectType | "all"
  >("mod");
  const [loader, setLoader] = useState("any");
  const [gameVersion, setGameVersion] = useState("any");
  const [sort, setSort] = useState<MarketplaceSort>("downloads");
  const [page, setPage] = useState(0);
  const [nonce, setNonce] = useState(0);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<MarketplaceSearchResponse | null>(null);
  const [importTarget, setImportTarget] = useState<MarketplaceHit | null>(null);
  const [importingInstanceId, setImportingInstanceId] = useState<string | null>(
    null,
  );
  const [importingProjectId, setImportingProjectId] = useState<string | null>(
    null,
  );
  const importingRef = useRef(false);

  const loaderApplies = loaderFilterApplies(projectType);
  const needsCurseForgeKey = source === "curseforge" && cfKnown && !cfReady;

  useEffect(() => {
    let cancelled = false;
    void getCurseForgeStatus()
      .then((status) => {
        if (cancelled) return;
        setCfReady(status.configured);
        setCfHint(status.hint);
        setCfKnown(true);
      })
      .catch(() => {
        if (!cancelled) setCfKnown(true);
      });
    return () => {
      cancelled = true;
    };
  }, []);
  const versionOptions = useMemo(() => {
    const ids: string[] = [];
    const seen = new Set<string>();
    for (const id of versionIds) {
      if (!seen.has(id)) {
        seen.add(id);
        ids.push(id);
      }
    }
    for (const instance of instances) {
      if (!seen.has(instance.minecraftVersion)) {
        seen.add(instance.minecraftVersion);
        ids.push(instance.minecraftVersion);
      }
    }
    return ids;
  }, [versionIds, instances]);

  useEffect(() => {
    if (source === "curseforge" && !cfKnown) {
      setLoading(true);
      setResult(null);
      return;
    }
    if (source === "curseforge" && !cfReady) {
      setLoading(false);
      setError(null);
      setResult(null);
      return;
    }
    let cancelled = false;
    setLoading(true);
    setError(null);
    void searchMarketplace({
      query,
      projectType: projectType === "all" ? null : projectType,
      loader: loaderApplies && loader !== "any" ? loader : null,
      gameVersion: gameVersion === "any" ? null : gameVersion,
      sort,
      offset: page * PAGE_SIZE,
      limit: PAGE_SIZE,
      source,
    })
      .then((response) => {
        if (!cancelled) setResult(response);
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setResult(null);
          setError(err instanceof Error ? err.message : String(err));
        }
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [
    query,
    projectType,
    loader,
    gameVersion,
    sort,
    page,
    nonce,
    loaderApplies,
    source,
    cfKnown,
    cfReady,
  ]);

  function submitSearch() {
    setPage(0);
    setQuery(draftQuery.trim());
    setNonce((current) => current + 1);
  }

  function applySelectedInstance() {
    if (!selectedInstance) return;
    setGameVersion(selectedInstance.minecraftVersion);
    setLoader(
      selectedInstance.loader === "vanilla" ? "any" : selectedInstance.loader,
    );
    setPage(0);
    setNonce((current) => current + 1);
  }

  async function handleImport(instanceId: string, project: MarketplaceHit) {
    if (importingRef.current) return;
    const instance = instances.find((item) => item.id === instanceId);
    importingRef.current = true;
    setImportingInstanceId(instanceId);
    setImportingProjectId(project.projectId);
    try {
      const imported = await importMarketplaceProject({
        instanceId,
        projectId: project.projectId,
        source: project.source || source,
      });
      const instanceName = instance?.name ?? imported.instanceName;
      const written = imported.installed.filter(
        (file) => !file.skippedExisting,
      );
      const skipped = imported.installed.length - written.length;
      const summary = [
        imported.installed.length > 0
          ? `共 ${imported.installed.length} 个文件${skipped > 0 ? `，其中 ${skipped} 个已存在` : ""}`
          : null,
        written
          .slice(0, 3)
          .map((file) =>
            file.relativeDir
              ? `${file.relativeDir}/${file.filename}`
              : file.filename,
          )
          .join("、") || null,
        ...imported.warnings,
      ]
        .filter((line): line is string => Boolean(line))
        .join("\n");
      toast.success(`已将「${imported.projectTitle}」导入「${instanceName}」`, {
        description: summary || undefined,
      });
      setImportTarget(null);
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
    } finally {
      importingRef.current = false;
      setImportingInstanceId(null);
      setImportingProjectId(null);
    }
  }

  const total = result?.totalHits ?? 0;
  const from = total === 0 ? 0 : page * PAGE_SIZE + 1;
  const to = Math.min(total, (page + 1) * PAGE_SIZE);
  const hits = result?.hits ?? [];

  return (
    <div className="space-y-6">
      <Card>
        <CardHeader>
          <CardTitle className="flex items-center gap-2 text-base">
            <Blocks className="size-4 text-primary" />
            模组市场
          </CardTitle>
          <CardDescription>
            在 Modrinth 与 CurseForge
            之间切换。可按模组、光影、材质包、数据包或整合包筛选，并限定游戏版本与加载器。
            选中实例后会下载兼容文件；模组会一并安装必需依赖。
          </CardDescription>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="flex flex-col gap-2 sm:flex-row">
            <div className="relative flex-1">
              <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground" />
              <Input
                value={draftQuery}
                onChange={(event) => setDraftQuery(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter") submitSearch();
                }}
                placeholder="搜索名称或简介，例如 sodium、complementary"
                className="pl-9"
              />
            </div>
            <Button onClick={submitSearch} disabled={loading}>
              {loading ? (
                <Loader2 className="size-4 animate-spin" />
              ) : (
                <Search className="size-4" />
              )}
              搜索
            </Button>
          </div>

          <div className="flex flex-wrap gap-1.5">
            {MARKETPLACE_SOURCES.map((item) => (
              <Button
                key={item.id}
                type="button"
                size="sm"
                variant={source === item.id ? "default" : "outline"}
                onClick={() => {
                  setSource(item.id);
                  setPage(0);
                }}
              >
                {item.label}
              </Button>
            ))}
          </div>

          <div className="flex flex-wrap gap-1.5">
            {MARKETPLACE_PROJECT_TYPES.map((item) => (
              <Button
                key={item.id}
                type="button"
                size="sm"
                variant={projectType === item.id ? "default" : "outline"}
                onClick={() => {
                  setProjectType(item.id);
                  setPage(0);
                }}
              >
                {item.label}
              </Button>
            ))}
          </div>

          <div className="flex flex-wrap items-end gap-3">
            <label className="space-y-1.5">
              <span className="text-xs text-muted-foreground">加载器</span>
              <Select
                value={loaderApplies ? loader : "any"}
                onValueChange={(value) => {
                  setLoader(value);
                  setPage(0);
                }}
                disabled={!loaderApplies}
              >
                <SelectTrigger className="w-[148px]">
                  <SelectValue placeholder="不限" />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="any">不限</SelectItem>
                  {MOD_LOADERS.filter((item) => item.id !== "vanilla").map(
                    (item) => (
                      <SelectItem key={item.id} value={item.id}>
                        {item.label}
                      </SelectItem>
                    ),
                  )}
                </SelectContent>
              </Select>
            </label>

            <label className="space-y-1.5">
              <span className="text-xs text-muted-foreground">游戏版本</span>
              <Select
                value={gameVersion}
                onValueChange={(value) => {
                  setGameVersion(value);
                  setPage(0);
                }}
              >
                <SelectTrigger className="w-[148px]">
                  <SelectValue placeholder="不限" />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="any">不限</SelectItem>
                  {versionOptions.map((id) => (
                    <SelectItem key={id} value={id}>
                      <span className="font-mono">{id}</span>
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </label>

            <label className="space-y-1.5">
              <span className="text-xs text-muted-foreground">排序</span>
              <Select
                value={sort}
                onValueChange={(value) => {
                  setSort(value as MarketplaceSort);
                  setPage(0);
                }}
              >
                <SelectTrigger className="w-[148px]">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {MARKETPLACE_SORTS.map((item) => (
                    <SelectItem key={item.id} value={item.id}>
                      {item.id === "follows" && source === "curseforge"
                        ? "热度"
                        : item.label}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </label>

            <Button
              type="button"
              variant="outline"
              disabled={!selectedInstance}
              onClick={applySelectedInstance}
            >
              <Layers className="size-4" />
              {selectedInstance
                ? `按「${selectedInstance.name}」筛选`
                : "按当前实例筛选"}
            </Button>
          </div>

          <p className="text-xs text-muted-foreground">
            {loaderApplies
              ? loader === "quilt"
                ? source === "curseforge"
                  ? "CurseForge 的 Quilt 筛选使用 Quilt 标签。安装到 Quilt 实例时，仍会接受标为 Fabric 的文件。"
                  : "Quilt 筛选会同时包含可在 Quilt 上运行的 Fabric 项目。"
                : "加载器条件作用于模组和整合包。"
              : "光影、材质包和数据包按游戏版本筛选，不按模组加载器过滤。"}
            {source === "curseforge" && cfReady
              ? ` 已使用本机保存的 CurseForge API 密钥${cfHint ? `（末尾 ${cfHint}）` : ""}。`
              : ""}
            {!isTauriRuntime() &&
              (source === "curseforge"
                ? " 浏览器预览使用内置样例，不会把密钥发给 CurseForge。"
                : " 浏览器预览使用内置样例；桌面端会连接 Modrinth 实时结果。")}
          </p>
        </CardContent>
      </Card>

      {needsCurseForgeKey ? (
        <CurseForgeKeyCard
          onChanged={(status) => {
            setCfReady(status.configured);
            setCfHint(status.hint);
            setCfKnown(true);
            setPage(0);
          }}
        />
      ) : null}

      {!needsCurseForgeKey && error && (
        <Alert variant="destructive">
          <AlertTriangle />
          <AlertTitle>检索失败</AlertTitle>
          <AlertDescription className="flex flex-wrap items-center gap-3">
            <span>{error}</span>
            <Button
              size="sm"
              variant="outline"
              onClick={() => setNonce((current) => current + 1)}
            >
              重试
            </Button>
          </AlertDescription>
        </Alert>
      )}

      {!needsCurseForgeKey && (
        <>
          <div className="flex flex-wrap items-center justify-between gap-3">
            <p className="text-sm text-muted-foreground">
              {source === "curseforge" && !cfKnown
                ? "正在读取 CurseForge 密钥状态..."
                : loading && !result
                  ? `正在检索 ${marketplaceSourceLabel(source)}...`
                  : total === 0
                    ? "没有符合条件的项目"
                    : `第 ${from}–${to} 条，共 ${formatCount(total)} 条`}
            </p>
            <div className="flex items-center gap-2">
              <Button
                variant="outline"
                size="sm"
                disabled={page === 0 || loading}
                onClick={() => setPage((current) => Math.max(0, current - 1))}
              >
                <ChevronLeft className="size-4" />
                上一页
              </Button>
              <Button
                variant="outline"
                size="sm"
                disabled={loading || (page + 1) * PAGE_SIZE >= total}
                onClick={() => setPage((current) => current + 1)}
              >
                下一页
                <ChevronRight className="size-4" />
              </Button>
            </div>
          </div>

          {loading && hits.length === 0 ? (
            <Card>
              <CardContent className="flex items-center gap-2 py-8 text-sm text-muted-foreground">
                <Loader2 className="size-4 animate-spin" />
                正在加载市场项目
              </CardContent>
            </Card>
          ) : hits.length === 0 ? (
            <Card>
              <CardContent className="space-y-2 py-8 text-sm text-muted-foreground">
                <p>没有找到符合当前条件的项目。</p>
                <p>可以清空关键词，或放宽游戏版本与加载器。</p>
              </CardContent>
            </Card>
          ) : (
            <div
              className={cn(
                "grid grid-cols-1 gap-4 md:grid-cols-2 xl:grid-cols-3",
                loading && "opacity-70",
              )}
            >
              {hits.map((hit) => {
                const tags = (
                  hit.displayCategories.length > 0
                    ? hit.displayCategories
                    : hit.categories
                ).slice(0, 3);
                const updated = formatDate(hit.dateModified);
                const directInstance =
                  selectedInstance &&
                  describeInstanceFit(selectedInstance, hit).tone === "ok"
                    ? selectedInstance
                    : null;
                const importingThis = importingProjectId === hit.projectId;
                return (
                  <Card key={hit.projectId} className="gap-3 py-5">
                    <CardHeader className="pb-0">
                      <div className="flex items-start gap-3">
                        <ProjectMark
                          projectType={hit.projectType}
                          iconUrl={hit.iconUrl}
                          title={hit.title}
                        />
                        <div className="min-w-0 space-y-1">
                          <CardTitle className="truncate text-base">
                            {hit.title}
                          </CardTitle>
                          <CardDescription className="truncate">
                            {hit.author || "未知作者"}
                            {updated ? ` · ${updated}` : ""}
                          </CardDescription>
                        </div>
                      </div>
                    </CardHeader>
                    <CardContent className="flex flex-1 flex-col gap-3">
                      <p className="line-clamp-2 text-xs leading-relaxed text-muted-foreground">
                        {hit.description || "这个项目没有简介。"}
                      </p>
                      <div className="flex flex-wrap gap-1.5">
                        <Badge variant="secondary">
                          {marketplaceProjectLabel(hit.projectType)}
                        </Badge>
                        <Badge variant="outline">
                          {marketplaceSourceLabel(hit.source)}
                        </Badge>
                        {hit.latestVersion && (
                          <Badge variant="outline" className="font-mono">
                            {hit.latestVersion}
                          </Badge>
                        )}
                        {tags.map((tag) => (
                          <Badge key={tag} variant="outline">
                            {tag}
                          </Badge>
                        ))}
                      </div>
                      <p className="text-xs text-muted-foreground">
                        {formatCount(hit.downloads)} 次下载 ·{" "}
                        {formatCount(hit.follows)}{" "}
                        {hit.source === "curseforge" ? "次点赞" : "关注"}
                        {hit.gameVersions.length > 0
                          ? ` · ${hit.gameVersions.length} 个游戏版本`
                          : ""}
                      </p>
                    </CardContent>
                    <CardFooter className="gap-2">
                      <Button
                        size="sm"
                        className="min-w-0 flex-1"
                        disabled={importingInstanceId !== null}
                        onClick={() => {
                          if (directInstance) {
                            void handleImport(directInstance.id, hit);
                            return;
                          }
                          setImportTarget(hit);
                        }}
                      >
                        {importingThis ? (
                          <Loader2 className="size-4 animate-spin" />
                        ) : (
                          <Download className="size-4" />
                        )}
                        <span className="truncate">
                          {directInstance
                            ? `导入到「${directInstance.name}」`
                            : "选择实例导入"}
                        </span>
                      </Button>
                      {directInstance && (
                        <Button
                          type="button"
                          variant="outline"
                          size="sm"
                          disabled={importingInstanceId !== null}
                          onClick={() => setImportTarget(hit)}
                        >
                          其他
                        </Button>
                      )}
                      <Button variant="outline" size="sm" asChild>
                        <a
                          href={marketplaceProjectHref(
                            hit.source,
                            hit.projectType,
                            hit.slug,
                          )}
                          target="_blank"
                          rel="noreferrer"
                        >
                          页面
                          <ExternalLink className="size-3.5" />
                        </a>
                      </Button>
                    </CardFooter>
                  </Card>
                );
              })}
            </div>
          )}
        </>
      )}

      <ImportInstanceDialog
        project={importTarget}
        instances={instances}
        selectedInstanceId={selectedInstanceId}
        importingInstanceId={importingInstanceId}
        onOpenChange={(open) => {
          if (!open && !importingInstanceId) setImportTarget(null);
        }}
        onImport={(instanceId) => {
          if (importTarget) void handleImport(instanceId, importTarget);
        }}
        onCreateInstance={onOpenCreateInstance}
      />
    </div>
  );
}
