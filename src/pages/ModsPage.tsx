import { useState } from "react";
import { Blocks, Download, ExternalLink, Search, Sparkles } from "lucide-react";
import { FEATURED_MODRINTH_MODS } from "@/constants/launcher";
import type { ModrinthProjectSummary } from "@/types/launcher";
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

interface ModsPageProps {
  modResult: ModrinthProjectSummary | null;
  isQuerying: boolean;
  onLookupModrinth: (slug: string) => Promise<void>;
}

export function ModsPage({
  modResult,
  isQuerying,
  onLookupModrinth,
}: ModsPageProps) {
  const [query, setQuery] = useState("sodium");
  const [hasSearched, setHasSearched] = useState(false);

  function handleSearch(target?: string) {
    const slug = (target ?? query).trim();
    if (!slug) return;
    setQuery(slug);
    setHasSearched(true);
    void onLookupModrinth(slug);
  }

  return (
    <div className="space-y-6">
      <Card>
        <CardHeader>
          <CardTitle className="flex items-center gap-2 text-base">
            <Blocks className="size-4 text-primary" />
            Modrinth 项目检索
          </CardTitle>
          <CardDescription>
            由 Rust <code className="font-mono text-foreground">ferinth</code>{" "}
            客户端直连 Modrinth API v2，输入 Slug 或 Project ID 即可查询详情。
          </CardDescription>
        </CardHeader>
        <CardContent className="space-y-3">
          <div className="flex flex-col gap-2 sm:flex-row">
            <InputGroup>
              <InputGroupAddon>
                <Search />
              </InputGroupAddon>
              <InputGroupInput
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    handleSearch();
                  }
                }}
                placeholder="输入 Modrinth 项目 slug，例如 sodium、iris、lithium..."
              />
            </InputGroup>
            <Button disabled={isQuerying} onClick={() => handleSearch()}>
              <Search className="size-4" />
              {isQuerying ? "查询中..." : "查询项目"}
            </Button>
          </div>

          <div className="flex flex-wrap items-center gap-1.5">
            <span className="text-xs text-muted-foreground">快捷检索</span>
            {FEATURED_MODRINTH_MODS.map((mod) => (
              <Button
                key={mod.slug}
                variant="secondary"
                size="xs"
                onClick={() => handleSearch(mod.slug)}
              >
                {mod.slug}
              </Button>
            ))}
          </div>
        </CardContent>
      </Card>

      {modResult ? (
        <Card className="border-primary/30 bg-primary/5">
          <CardHeader>
            <div className="flex flex-wrap items-start justify-between gap-4">
              <div className="space-y-1.5">
                <div className="flex flex-wrap items-center gap-2">
                  <CardTitle className="text-xl">{modResult.title}</CardTitle>
                  <Badge variant="outline" className="font-mono">
                    {modResult.id}
                  </Badge>
                  <Badge variant="secondary" className="font-mono">
                    {modResult.slug}
                  </Badge>
                </div>
                <CardDescription className="text-sm text-foreground/80">
                  {modResult.description}
                </CardDescription>
              </div>

              <div className="flex flex-wrap items-center gap-2">
                <Badge className="gap-1.5 px-2.5 py-1">
                  <Download className="size-3.5" />
                  {modResult.downloads.toLocaleString()} 次下载
                </Badge>
                <Button variant="outline" size="sm" asChild>
                  <a
                    href={`https://modrinth.com/mod/${modResult.slug}`}
                    target="_blank"
                    rel="noreferrer"
                  >
                    Modrinth 页面
                    <ExternalLink className="size-3.5" />
                  </a>
                </Button>
              </div>
            </div>
          </CardHeader>
        </Card>
      ) : (
        hasSearched &&
        !isQuerying && (
          <Empty className="border bg-card">
            <EmptyHeader>
              <EmptyMedia variant="icon">
                <Blocks />
              </EmptyMedia>
              <EmptyTitle>没有查到这个项目</EmptyTitle>
              <EmptyDescription>
                确认 slug 是否正确，或从下方推荐里选一个再试。
              </EmptyDescription>
            </EmptyHeader>
          </Empty>
        )
      )}

      <div className="space-y-3">
        <div className="flex items-center gap-2">
          <Sparkles className="size-4 text-primary" />
          <h2 className="text-sm font-semibold">热门优化与基础模组推荐</h2>
        </div>

        <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3">
          {FEATURED_MODRINTH_MODS.map((mod) => (
            <Card key={mod.slug} className="gap-3 py-5">
              <CardHeader className="pb-0">
                <div className="flex items-center justify-between gap-2">
                  <CardTitle className="text-base">{mod.name}</CardTitle>
                  <Badge variant="secondary">{mod.category}</Badge>
                </div>
                <CardDescription className="font-mono text-xs">
                  {mod.slug}
                </CardDescription>
              </CardHeader>
              <CardContent className="flex flex-1 flex-col justify-between gap-4">
                <p className="text-sm leading-relaxed text-muted-foreground">
                  {mod.summary}
                </p>
                <Button
                  variant="outline"
                  size="sm"
                  className="w-full"
                  disabled={isQuerying}
                  onClick={() => handleSearch(mod.slug)}
                >
                  查看 Modrinth 详情
                </Button>
              </CardContent>
            </Card>
          ))}
        </div>
      </div>
    </div>
  );
}
