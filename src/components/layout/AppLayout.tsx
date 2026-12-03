import type { ReactNode } from "react";
import { Play } from "lucide-react";
import { getLoaderMeta, type NavRouteId } from "@/constants/launcher";
import type {
  InstanceProfile,
  MinecraftVersionManifest,
} from "@/types/launcher";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ScrollArea } from "@/components/ui/scroll-area";
import { SidebarInset, SidebarProvider } from "@/components/ui/sidebar";
import { AppHeader } from "@/components/layout/AppHeader";
import { AppSidebar } from "@/components/layout/AppSidebar";

interface AppLayoutProps {
  activeRoute: NavRouteId;
  onSelectRoute: (route: NavRouteId) => void;
  sidebarCollapsed: boolean;
  onToggleSidebar: () => void;
  theme: "dark" | "light";
  onToggleTheme: () => void;
  playerName: string;
  instancesCount: number;
  selectedInstance: InstanceProfile | null;
  manifest: MinecraftVersionManifest | null;
  version: string;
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
  playerName,
  instancesCount,
  selectedInstance,
  manifest,
  version,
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
    <SidebarProvider
      open={!sidebarCollapsed}
      onOpenChange={(open) => {
        if (open === sidebarCollapsed) {
          onToggleSidebar();
        }
      }}
      className="h-svh overflow-hidden"
    >
      <AppSidebar
        activeRoute={activeRoute}
        onSelectRoute={onSelectRoute}
        playerName={playerName}
        instanceCount={instancesCount}
        version={version}
        isDesktopRuntime={isDesktopRuntime}
      />

      <SidebarInset className="min-h-0 min-w-0 overflow-hidden">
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
          <div className="mx-auto w-full max-w-6xl p-4 md:p-6">{children}</div>
        </ScrollArea>

        {activeRoute !== "home" && (
          <footer className="flex h-14 shrink-0 items-center justify-between gap-4 border-t bg-card/80 px-4 backdrop-blur-sm md:px-6">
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
                    <Badge variant="outline" className={loaderMeta.badgeClass}>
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
      </SidebarInset>
    </SidebarProvider>
  );
}
