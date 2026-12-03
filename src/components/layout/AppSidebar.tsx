import { Box } from "lucide-react";
import { NAV_GROUPS, type NavRouteId } from "@/constants/launcher";
import { cn } from "@/lib/utils";
import { Avatar, AvatarFallback } from "@/components/ui/avatar";
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupContent,
  SidebarGroupLabel,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuBadge,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarRail,
} from "@/components/ui/sidebar";

interface AppSidebarProps {
  activeRoute: NavRouteId;
  onSelectRoute: (route: NavRouteId) => void;
  playerName: string;
  instanceCount: number;
  version: string;
  isDesktopRuntime: boolean;
}

export function AppSidebar({
  activeRoute,
  onSelectRoute,
  playerName,
  instanceCount,
  version,
  isDesktopRuntime,
}: AppSidebarProps) {
  const playerInitial = (playerName.trim()[0] ?? "S").toUpperCase();

  return (
    <Sidebar collapsible="icon">
      <SidebarHeader>
        <SidebarMenu>
          <SidebarMenuItem>
            <SidebarMenuButton
              size="lg"
              tooltip="TMCL"
              onClick={() => onSelectRoute("home")}
            >
              <div className="flex aspect-square size-8 items-center justify-center rounded-lg bg-primary text-primary-foreground">
                <Box className="size-4" />
              </div>
              <div className="grid flex-1 text-left text-sm leading-tight">
                <span className="truncate font-semibold">TMCL</span>
                <span className="truncate text-xs text-muted-foreground">
                  v{version}
                </span>
              </div>
            </SidebarMenuButton>
          </SidebarMenuItem>
        </SidebarMenu>
      </SidebarHeader>

      <SidebarContent>
        {NAV_GROUPS.map((group) => (
          <SidebarGroup key={group.title}>
            <SidebarGroupLabel>{group.title}</SidebarGroupLabel>
            <SidebarGroupContent>
              <SidebarMenu>
                {group.items.map((item) => {
                  const Icon = item.icon;
                  const active = activeRoute === item.id;
                  const showBadge =
                    item.id === "instances" && instanceCount > 0;

                  return (
                    <SidebarMenuItem key={item.id}>
                      <SidebarMenuButton
                        isActive={active}
                        tooltip={item.label}
                        className={cn(
                          "data-[active=true]:bg-primary/15 data-[active=true]:text-primary",
                          showBadge && "pr-8",
                        )}
                        onClick={() => onSelectRoute(item.id)}
                      >
                        <Icon />
                        <span>{item.label}</span>
                      </SidebarMenuButton>
                      {showBadge && (
                        <SidebarMenuBadge>{instanceCount}</SidebarMenuBadge>
                      )}
                    </SidebarMenuItem>
                  );
                })}
              </SidebarMenu>
            </SidebarGroupContent>
          </SidebarGroup>
        ))}
      </SidebarContent>

      <SidebarFooter>
        <SidebarMenu>
          <SidebarMenuItem>
            <SidebarMenuButton
              size="lg"
              tooltip={`当前玩家：${playerName || "未设置"}`}
              onClick={() => onSelectRoute("accounts")}
            >
              <Avatar className="size-8 rounded-lg">
                <AvatarFallback className="rounded-lg bg-primary/15 text-sm font-semibold text-primary">
                  {playerInitial}
                </AvatarFallback>
              </Avatar>
              <div className="grid flex-1 text-left text-sm leading-tight">
                <span className="truncate font-medium">
                  {playerName || "未设置玩家名"}
                </span>
                <span className="truncate text-xs text-muted-foreground">
                  离线账号 · 点击切换
                </span>
              </div>
            </SidebarMenuButton>
          </SidebarMenuItem>
        </SidebarMenu>
        <div className="flex items-center gap-1.5 px-2 text-[11px] text-muted-foreground group-data-[collapsible=icon]:hidden">
          <span
            className={cn(
              "size-1.5 rounded-full",
              isDesktopRuntime ? "bg-emerald-500" : "bg-amber-500",
            )}
          />
          {isDesktopRuntime ? "Tauri 桌面端" : "浏览器预览"}
        </div>
      </SidebarFooter>
      <SidebarRail />
    </Sidebar>
  );
}
