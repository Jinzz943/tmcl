import type { ReactNode } from "react";
import { Play } from "lucide-react";
import { getLoaderMeta, type NavRouteId } from "@/constants/launcher";
import type { AccountSummary } from "@/types/auth";
import type {
  InstanceProfile,
  MinecraftVersionManifest,
} from "@/types/launcher";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ScrollArea } from "@/components/ui/scroll-area";
import { AppHeader } from "@/components/layout/AppHeader";
import { AppSidebar } from "@/components/layout/AppSidebar";
import { AppStatusBar } from "@/components/layout/AppStatusBar";

interface AppLayoutProps {
  activeRoute: NavRouteId;
  onSelectRoute: (route: NavRouteId) => void;
  sidebarCollapsed: boolean;
  onToggleSidebar: () => void;
  theme: "dark" | "light";
  onToggleTheme: () => void;
  activeAccount: AccountSummary | null;
  instancesCount: number;
  selectedInstance: InstanceProfile | null;
  manifest: MinecraftVersionManifest | null;
  version: string;
  totalPlaytimeSeconds: number;
  isDesktopRuntime: boolean;
  isRefreshing: boolean;
  isLaunching: boolean;
  onRefresh: () => void;
  onLaunch: () => void;
  onOpenCreateInstance: () => void;
  children: ReactNode;
}

export function AppLayout({
  activeRoute,
  onSelectRoute,
  sidebarCollapsed,
  onToggleSidebar,
  theme,
  onToggleTheme,
  activeAccount,
  instancesCount,
  selectedInstance,
  manifest,
  version,
  totalPlaytimeSeconds,
  isDesktopRuntime,
  isRefreshing,
  isLaunching,
  onRefresh,
  onLaunch,
  onOpenCreateInstance,
  children,
}: AppLayoutProps) {
  const loaderMeta = selectedInstance
    ? getLoaderMeta(selectedInstance.loader)
    : null;

  return (
    <div className="flex h-screen w-screen flex-col overflow-hidden bg-background text-foreground">
      <div className="flex min-h-0 flex-1 overflow-hidden">
        <AppSidebar
          activeRoute={activeRoute}
          onSelectRoute={onSelectRoute}
          collapsed={sidebarCollapsed}
          onToggleCollapse={onToggleSidebar}
          activeAccount={activeAccount}
          instanceCount={instancesCount}
          version={version}
          isDesktopRuntime={isDesktopRuntime}
        />

        <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
          <AppHeader
            activeRoute={activeRoute}
            manifest={manifest}
            theme={theme}
            isRefreshing={isRefreshing}
            onToggleTheme={onToggleTheme}
            onRefresh={onRefresh}
            onOpenCreateInstance={onOpenCreateInstance}
            onSelectRoute={onSelectRoute}
          />

          <ScrollArea className="min-h-0 flex-1">
            <main className="mx-auto w-full max-w-6xl p-6">{children}</main>
          </ScrollArea>

          {/* Persistent mini quick-launch bar on secondary pages */}
          {activeRoute !== "home" && (
            <footer className="flex h-13 shrink-0 items-center justify-between gap-4 border-t bg-card/80 px-6 backdrop-blur-sm">
              <div className="flex min-w-0 items-center gap-2.5 text-xs">
                <span className="text-muted-foreground">当前就绪实例：</span>
                {selectedInstance ? (
                  <>
                    <span className="truncate font-medium text-foreground">
                      {selectedInstance.name}
                    </span>
                    <Badge variant="outline" className="font-mono text-[11px]">
                      {selectedInstance.minecraftVersion}
                    </Badge>
                    {loaderMeta && (
                      <Badge
                        variant="outline"
                        className={loaderMeta.badgeClass}
                      >
                        {loaderMeta.label}
                      </Badge>
                    )}
                  </>
                ) : (
                  <span className="text-muted-foreground">尚未选择实例</span>
                )}
              </div>

              <Button
                size="sm"
                disabled={!selectedInstance || isLaunching}
                onClick={onLaunch}
              >
                <Play className="size-3.5 fill-current" />
                {isLaunching ? "启动中..." : "快速启动"}
              </Button>
            </footer>
          )}
        </div>
      </div>

      <AppStatusBar
        totalPlaytimeSeconds={totalPlaytimeSeconds}
        isPlaying={isLaunching}
      />
    </div>
  );
}
