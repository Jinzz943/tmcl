import { Moon, Plus, RefreshCw, Sparkles, Sun } from "lucide-react";
import { ALL_NAV_ITEMS, type NavRouteId } from "@/constants/launcher";
import { cn } from "@/lib/utils";
import type { MinecraftVersionManifest } from "@/types/launcher";
import { Badge } from "@/components/ui/badge";
import {
  Breadcrumb,
  BreadcrumbItem,
  BreadcrumbLink,
  BreadcrumbList,
  BreadcrumbPage,
  BreadcrumbSeparator,
} from "@/components/ui/breadcrumb";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import { SidebarTrigger } from "@/components/ui/sidebar";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";

interface AppHeaderProps {
  activeRoute: NavRouteId;
  manifest: MinecraftVersionManifest | null;
  theme: "dark" | "light";
  isRefreshing: boolean;
  onToggleTheme: () => void;
  onRefresh: () => void;
  onOpenCreateInstance: () => void;
  onSelectRoute: (route: NavRouteId) => void;
}

export function AppHeader({
  activeRoute,
  manifest,
  theme,
  isRefreshing,
  onToggleTheme,
  onRefresh,
  onOpenCreateInstance,
  onSelectRoute,
}: AppHeaderProps) {
  const currentNav =
    ALL_NAV_ITEMS.find((item) => item.id === activeRoute) ?? ALL_NAV_ITEMS[0];

  return (
    <header className="flex h-16 shrink-0 items-center gap-2 border-b bg-background/80 px-4 backdrop-blur-sm">
      <SidebarTrigger className="-ml-1" />
      <Separator
        orientation="vertical"
        className="mr-1 data-[orientation=vertical]:h-4"
      />

      <div className="min-w-0 flex-1">
        <Breadcrumb>
          <BreadcrumbList>
            <BreadcrumbItem className="hidden sm:inline-flex">
              <BreadcrumbLink asChild>
                <button type="button" onClick={() => onSelectRoute("home")}>
                  TMCL
                </button>
              </BreadcrumbLink>
            </BreadcrumbItem>
            <BreadcrumbSeparator className="hidden sm:inline-flex" />
            <BreadcrumbItem>
              <BreadcrumbPage className="font-medium">
                {currentNav.label}
              </BreadcrumbPage>
            </BreadcrumbItem>
          </BreadcrumbList>
        </Breadcrumb>
        <p className="truncate text-xs text-muted-foreground">
          {currentNav.description}
        </p>
      </div>

      <div className="flex shrink-0 items-center gap-2">
        {manifest?.latestRelease && (
          <button
            type="button"
            onClick={() => onSelectRoute("downloads")}
            className="hidden cursor-pointer md:inline-flex"
          >
            <Badge
              variant="outline"
              className="gap-1 border-primary/30 bg-primary/10 text-primary hover:bg-primary/15"
            >
              <Sparkles className="size-3" />
              最新 {manifest.latestRelease}
            </Badge>
          </button>
        )}

        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              variant="outline"
              size="icon-sm"
              onClick={onToggleTheme}
              aria-label="切换明暗主题"
            >
              {theme === "dark" ? (
                <Sun className="size-4" />
              ) : (
                <Moon className="size-4" />
              )}
            </Button>
          </TooltipTrigger>
          <TooltipContent>
            切换为{theme === "dark" ? "浅色" : "深色"}模式
          </TooltipContent>
        </Tooltip>

        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              variant="outline"
              size="sm"
              onClick={onRefresh}
              disabled={isRefreshing}
            >
              <RefreshCw
                className={cn("size-3.5", isRefreshing && "animate-spin")}
              />
              <span className="hidden sm:inline">刷新</span>
            </Button>
          </TooltipTrigger>
          <TooltipContent>
            同步 Mojang 版本清单、实例列表与 Java 环境
          </TooltipContent>
        </Tooltip>

        <Button size="sm" onClick={onOpenCreateInstance}>
          <Plus className="size-4" />
          <span className="hidden sm:inline">新建实例</span>
        </Button>
      </div>
    </header>
  );
}
