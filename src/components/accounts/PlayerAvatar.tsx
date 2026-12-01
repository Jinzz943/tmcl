import { useEffect, useRef, useState } from "react";
import { cn } from "@/lib/utils";
import type { AccountType } from "@/types/auth";

interface PlayerAvatarProps {
  username: string;
  accountType: AccountType;
  skinUrl?: string | null;
  size?: "sm" | "md" | "lg";
  className?: string;
}

const SIZE_CLASSES: Record<NonNullable<PlayerAvatarProps["size"]>, string> = {
  sm: "size-8 rounded-lg text-xs",
  md: "size-9 rounded-lg text-sm",
  lg: "size-11 rounded-xl text-base",
};

const TYPE_FALLBACK_CLASSES: Record<AccountType, string> = {
  offline: "bg-primary/15 text-primary ring-1 ring-primary/25",
  microsoft: "bg-sky-500/15 text-sky-500 ring-1 ring-sky-500/30",
  authlibInjector: "bg-violet-500/15 text-violet-500 ring-1 ring-violet-500/30",
};

export function PlayerAvatar({
  username,
  accountType,
  skinUrl,
  size = "md",
  className,
}: PlayerAvatarProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [skinLoaded, setSkinLoaded] = useState(false);

  useEffect(() => {
    setSkinLoaded(false);
    if (!skinUrl) {
      return;
    }

    let cancelled = false;
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => {
      if (cancelled || !canvasRef.current) return;
      const ctx = canvasRef.current.getContext("2d");
      if (!ctx) return;

      ctx.clearRect(0, 0, 64, 64);
      ctx.imageSmoothingEnabled = false;
      // Minecraft 皮肤面部区域位于 (8, 8, 8, 8)，帽子/外层位于 (40, 8, 8, 8)
      const scale = img.width / 64;
      const headSize = 8 * scale;
      ctx.drawImage(
        img,
        8 * scale,
        8 * scale,
        headSize,
        headSize,
        0,
        0,
        64,
        64,
      );
      if (img.width >= 48 * scale && img.height >= 16 * scale) {
        ctx.drawImage(
          img,
          40 * scale,
          8 * scale,
          headSize,
          headSize,
          0,
          0,
          64,
          64,
        );
      }
      setSkinLoaded(true);
    };
    img.onerror = () => {
      if (!cancelled) {
        setSkinLoaded(false);
      }
    };
    img.src = skinUrl;

    return () => {
      cancelled = true;
    };
  }, [skinUrl]);

  const initial = (username.trim()[0] ?? "P").toUpperCase();

  return (
    <div
      className={cn(
        "relative flex shrink-0 items-center justify-center overflow-hidden font-semibold select-none",
        SIZE_CLASSES[size],
        !skinLoaded && TYPE_FALLBACK_CLASSES[accountType],
        skinLoaded && "bg-muted ring-1 ring-border",
        className,
      )}
    >
      <canvas
        ref={canvasRef}
        width={64}
        height={64}
        className={cn(
          "size-full [image-rendering:pixelated]",
          skinLoaded ? "block" : "hidden",
        )}
      />
      {!skinLoaded && <span>{initial}</span>}
    </div>
  );
}
