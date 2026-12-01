import { useMemo, useState } from "react";
import { Calendar, Download, Plus, Search, Sparkles } from "lucide-react";
import type { MinecraftVersionManifest } from "@/types/launcher";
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
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";

interface DownloadsPageProps {
  manifest: MinecraftVersionManifest | null;
  onCreateWithVersion: (versionId: string) => void;
}

export function DownloadsPage({
  manifest,
  onCreateWithVersion,
}: DownloadsPageProps) {
  const [filterType, setFilterType] = useState<"release" | "snapshot" | "all">(
    "release",
  );
  const [search, setSearch] = useState("");

  const filteredVersions = useMemo(() => {
    const list = manifest?.versions ?? [];
    const q = search.trim().toLowerCase();
    return list
      .filter((entry) => {
        if (filterType !== "all" && entry.type !== filterType) {
          return false;
        }
        if (!q) return true;
        return entry.id.toLowerCase().includes(q);
      })
      .slice(0, 60);
  }, [manifest, filterType, search]);

  return (
    <div className="space-y-6">
      {/* Latest Version Highlights */}
      <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
        <Card className="border-primary/25 bg-primary/5 py-5">
          <CardHeader>
            <CardDescription className="flex items-center gap-1.5 text-primary">
              <Sparkles className="size-3.5" />
              最新正式版 (Latest Release)
            </CardDescription>
            <div className="flex items-center justify-between gap-3 pt-1">
              <CardTitle className="font-mono text-2xl">
                {manifest?.latestRelease ?? "加载中..."}
              </CardTitle>
              {manifest?.latestRelease && (
                <Button
                  size="sm"
                  onClick={() => onCreateWithVersion(manifest.latestRelease)}
                >
                  <Plus className="size-3.5" />
                  创建实例
                </Button>
              )}
            </div>
          </CardHeader>
        </Card>

        <Card className="py-5">
          <CardHeader>
            <CardDescription className="flex items-center gap-1.5">
              <Download className="size-3.5" />
              最新快照版 (Latest Snapshot)
            </CardDescription>
            <div className="flex items-center justify-between gap-3 pt-1">
              <CardTitle className="font-mono text-2xl">
                {manifest?.latestSnapshot ?? "加载中..."}
              </CardTitle>
              {manifest?.latestSnapshot && (
                <Button
                  variant="outline"
                  size="sm"
                  onClick={() => onCreateWithVersion(manifest.latestSnapshot)}
                >
                  <Plus className="size-3.5" />
                  尝鲜建档
                </Button>
              )}
            </div>
          </CardHeader>
        </Card>
      </div>

      {/* Filter & List */}
      <Card>
        <CardHeader className="gap-4 sm:flex sm:flex-row sm:items-center sm:justify-between">
          <div>
            <CardTitle className="text-base">Mojang 版本清单</CardTitle>
            <CardDescription>
              选择一个 Minecraft 版本并直接创建对应的启动器实例
            </CardDescription>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <div className="relative w-48">
              <Search className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground" />
              <Input
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="筛选版本号..."
                className="h-8 pl-8 text-xs"
              />
            </div>
            <Tabs
              value={filterType}
              onValueChange={(v) =>
                setFilterType(v as "release" | "snapshot" | "all")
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
          {filteredVersions.length === 0 ? (
            <div className="rounded-lg border border-dashed py-10 text-center text-sm text-muted-foreground">
              未找到匹配的 Minecraft 版本
            </div>
          ) : (
            <div className="divide-y rounded-lg border">
              {filteredVersions.map((ver) => (
                <div
                  key={ver.id}
                  className="flex items-center justify-between gap-3 px-4 py-3 transition hover:bg-accent/40"
                >
                  <div className="flex items-center gap-3">
                    <span className="font-mono text-sm font-semibold">
                      {ver.id}
                    </span>
                    <Badge
                      variant={ver.type === "release" ? "default" : "secondary"}
                      className="text-[11px]"
                    >
                      {ver.type === "release" ? "正式版" : ver.type}
                    </Badge>
                    {ver.releaseTime && (
                      <span className="hidden items-center gap-1 text-xs text-muted-foreground sm:inline-flex">
                        <Calendar className="size-3" />
                        {ver.releaseTime.slice(0, 10)}
                      </span>
                    )}
                  </div>

                  <Button
                    variant="outline"
                    size="sm"
                    onClick={() => onCreateWithVersion(ver.id)}
                  >
                    <Plus className="size-3.5" />
                    基于此版本建档
                  </Button>
                </div>
              ))}
            </div>
          )}
        </CardContent>
      </Card>
    </div>
  );
}
