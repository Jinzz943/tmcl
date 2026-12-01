import { Clock } from "lucide-react";
import { formatPlaytime, formatPlaytimeDetailed } from "@/lib/playtime";
import { cn } from "@/lib/utils";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";

interface AppStatusBarProps {
  totalPlaytimeSeconds: number;
  isPlaying?: boolean;
}

export function AppStatusBar({
  totalPlaytimeSeconds,
  isPlaying = false,
}: AppStatusBarProps) {
  return (
    <div
      role="status"
      aria-label="底部状态栏"
      className="flex h-6 w-full shrink-0 select-none items-center justify-between border-t border-sidebar-border bg-sidebar px-1.5 text-[11px] leading-none text-muted-foreground"
    >
      {/* Left status items (VS Code style) */}
      <div className="flex h-full min-w-0 items-center gap-0.5">
        <Tooltip>
          <TooltipTrigger asChild>
            <button
              type="button"
              className={cn(
                "inline-flex h-full cursor-default items-center gap-1.5 px-2 transition-colors hover:bg-sidebar-accent hover:text-sidebar-accent-foreground focus-visible:outline-none",
                isPlaying && "text-primary",
              )}
            >
              <Clock className="size-3 shrink-0" />
              <span className="truncate">
                总游戏时长{" "}
                <span className="font-mono tabular-nums text-foreground/90">
                  {formatPlaytime(totalPlaytimeSeconds)}
                </span>
              </span>
              {isPlaying && (
                <span
                  aria-hidden="true"
                  className="size-1.5 animate-pulse rounded-full bg-primary"
                />
              )}
            </button>
          </TooltipTrigger>
          <TooltipContent side="top" align="start" className="space-y-0.5">
            <p className="font-medium">
              累计游戏时长：{formatPlaytimeDetailed(totalPlaytimeSeconds)}
            </p>
            <p className="text-[11px] opacity-80">
              {isPlaying
                ? "游戏正在运行中，正在实时计时"
                : "每次游玩结束后自动累计保存"}
            </p>
          </TooltipContent>
        </Tooltip>
      </div>

      {/* Right status items slot (reserved for future VS Code-style indicators) */}
      <div className="flex h-full shrink-0 items-center gap-0.5" />
    </div>
  );
}
