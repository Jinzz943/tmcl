import { Box, PanelLeftClose, PanelLeftOpen, ShieldCheck } from "lucide-react";
import { NAV_GROUPS, type NavRouteId } from "@/constants/launcher";
import { cn } from "@/lib/utils";
import { Avatar, AvatarFallback } from "@/components/ui/avatar";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";

interface AppSidebarProps {
  activeRoute: NavRouteId;
  onSelectRoute: (route: NavRouteId) => void;
  collapsed: boolean;
  onToggleCollapse: () => void;
  playerName: string;
  instanceCount: number;
  version: string;
  isDesktopRuntime: boolean;
}

export function AppSidebar({
  activeRoute,
  onSelectRoute,
  collapsed,
  onToggleCollapse,
  playerName,
  instanceCount,
  version,
  isDesktopRuntime,
}: AppSidebarProps) {
  const playerInitial = (playerName.trim()[0] ?? "S").toUpperCase();

  return (
    <aside
      className={cn(
        "flex h-full shrink-0 flex-col border-r border-sidebar-border bg-sidebar text-sidebar-foreground transition-[width] duration-200 ease-out",
        collapsed ? "w-[72px]" : "w-64",
      )}
    >
      {/* Brand header */}
      <div
        className={cn(
          "flex h-16 items-center border-b border-sidebar-border px-3",
          collapsed ? "justify-center" : "justify-between px-4",
        )}
      >
        <button
          type="button"
          onClick={() => onSelectRoute("home")}
          className="flex items-center gap-3 text-left outline-none"
        >
          <div className="flex size-9 shrink-0 items-center justify-center rounded-xl bg-primary/15 text-primary ring-1 ring-primary/30">
            <Box className="size-5" />
          </div>
          {!collapsed && (
            <div className="min-w-0">
              <div className="flex items-center gap-2">
                <span className="text-base font-bold tracking-tight">TMCL</span>
                <Badge variant="secondary" className="h-4.5 px-1.5 text-[10px]">
                  v{version}
                </Badge>
              </div>
              <p className="truncate text-[11px] text-muted-foreground">
                Minecraft Launcher
              </p>
            </div>
          )}
        </button>

        {!collapsed && (
          <Tooltip>
            <TooltipTrigger asChild>
              <Button
                variant="ghost"
                size="icon-sm"
                onClick={onToggleCollapse}
                aria-label="收起侧边栏"
              >
                <PanelLeftClose className="size-4 text-muted-foreground" />
              </Button>
            </TooltipTrigger>
            <TooltipContent side="right">收起侧边栏</TooltipContent>
          </Tooltip>
        )}
      </div>

      {/* Navigation groups */}
      <div className="flex-1 overflow-y-auto px-2.5 py-3">
        <div className="space-y-5">
          {NAV_GROUPS.map((group) => (
            <div key={group.title} className="space-y-1">
              {!collapsed ? (
                <p className="px-2.5 pb-1 text-[11px] font-medium tracking-wider text-muted-foreground uppercase">
                  {group.title}
                </p>
              ) : (
                <Separator className="my-2 opacity-60" />
              )}

              {group.items.map((item) => {
                const Icon = item.icon;
                const active = activeRoute === item.id;
                const showBadge = item.id === "instances" && instanceCount > 0;

                const navButton = (
                  <button
                    key={item.id}
                    type="button"
                    onClick={() => onSelectRoute(item.id)}
                    className={cn(
                      "group flex w-full items-center gap-3 rounded-lg text-sm font-medium transition-colors cursor-pointer",
                      collapsed
                        ? "justify-center p-2.5"
                        : "justify-between px-3 py-2",
                      active
                        ? "bg-primary/15 text-primary ring-1 ring-primary/25"
                        : "text-muted-foreground hover:bg-sidebar-accent hover:text-sidebar-accent-foreground",
                    )}
                  >
                    <span className="flex items-center gap-3 truncate">
                      <Icon
                        className={cn(
                          "size-4 shrink-0 transition-transform",
                          active
                            ? "text-primary"
                            : "text-muted-foreground group-hover:text-foreground",
                        )}
                      />
                      {!collapsed && (
                        <span className="truncate">{item.label}</span>
                      )}
                    </span>

                    {!collapsed && showBadge && (
                      <Badge
                        variant={active ? "default" : "secondary"}
                        className="h-5 min-w-5 justify-center px-1.5 text-[11px]"
                      >
                        {instanceCount}
                      </Badge>
                    )}
                  </button>
                );

                if (collapsed) {
                  return (
                    <Tooltip key={item.id}>
                      <TooltipTrigger asChild>{navButton}</TooltipTrigger>
                      <TooltipContent side="right">
                        <p className="font-medium">{item.label}</p>
                      </TooltipContent>
                    </Tooltip>
                  );
                }

                return navButton;
              })}
            </div>
          ))}
        </div>
      </div>

      {/* Footer account & collapse trigger */}
      <div className="border-t border-sidebar-border p-2.5">
        {collapsed ? (
          <div className="flex flex-col items-center gap-2">
            <Tooltip>
              <TooltipTrigger asChild>
                <button
                  type="button"
                  onClick={() => onSelectRoute("accounts")}
                  className="rounded-full p-0.5 ring-1 ring-border transition hover:ring-primary cursor-pointer"
                >
                  <Avatar className="size-8">
                    <AvatarFallback className="bg-primary/15 font-semibold text-primary">
                      {playerInitial}
                    </AvatarFallback>
                  </Avatar>
                </button>
              </TooltipTrigger>
              <TooltipContent side="right">
                当前玩家：{playerName || "未设置"}
              </TooltipContent>
            </Tooltip>

            <Tooltip>
              <TooltipTrigger asChild>
                <Button
                  variant="ghost"
                  size="icon-sm"
                  onClick={onToggleCollapse}
                  aria-label="展开侧边栏"
                >
                  <PanelLeftOpen className="size-4 text-muted-foreground" />
                </Button>
              </TooltipTrigger>
              <TooltipContent side="right">展开侧边栏</TooltipContent>
            </Tooltip>
          </div>
        ) : (
          <div className="space-y-2.5">
            <button
              type="button"
              onClick={() => onSelectRoute("accounts")}
              className="flex w-full items-center gap-3 rounded-lg border border-sidebar-border bg-background/60 p-2.5 text-left transition hover:border-primary/40 hover:bg-sidebar-accent/70 cursor-pointer"
            >
              <Avatar className="size-9 rounded-lg">
                <AvatarFallback className="rounded-lg bg-primary/15 text-sm font-semibold text-primary">
                  {playerInitial}
                </AvatarFallback>
              </Avatar>
              <div className="min-w-0 flex-1">
                <p className="truncate text-sm font-medium">
                  {playerName || "未设置玩家名"}
                </p>
                <p className="flex items-center gap-1 text-[11px] text-muted-foreground">
                  <ShieldCheck className="size-3 text-primary" />
                  离线账号 · 点击切换
                </p>
              </div>
            </button>

            <div className="flex items-center justify-between px-1 text-[11px] text-muted-foreground">
              <span className="flex items-center gap-1.5">
                <span
                  className={cn(
                    "size-1.5 rounded-full",
                    isDesktopRuntime ? "bg-emerald-500" : "bg-amber-500",
                  )}
                />
                {isDesktopRuntime ? "Tauri 桌面端" : "浏览器预览"}
              </span>
              <span className="font-mono">Tauri 2</span>
            </div>
          </div>
        )}
      </div>
    </aside>
  );
}
