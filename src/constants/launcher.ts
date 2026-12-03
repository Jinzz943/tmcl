import {
  Blocks,
  Download,
  Gamepad2,
  Layers,
  Settings,
  UserCircle2,
  type LucideIcon,
} from "lucide-react";
import type { ModLoader } from "@/types/launcher";

export type NavRouteId =
  "home" | "instances" | "mods" | "downloads" | "accounts" | "settings";

export interface NavItemConfig {
  id: NavRouteId;
  label: string;
  description: string;
  icon: LucideIcon;
}

export interface NavGroupConfig {
  title: string;
  items: NavItemConfig[];
}

export const NAV_GROUPS: NavGroupConfig[] = [
  {
    title: "游戏中心",
    items: [
      {
        id: "home",
        label: "开始游戏",
        description: "快速启动当前实例并查看运行状态概览",
        icon: Gamepad2,
      },
      {
        id: "instances",
        label: "实例管理",
        description: "管理不同游戏版本与 Mod 加载器的独立实例",
        icon: Layers,
      },
    ],
  },
  {
    title: "资源与版本",
    items: [
      {
        id: "mods",
        label: "模组市场",
        description:
          "按类型筛选 Modrinth 与 CurseForge 的模组、光影与材质包，并导入到实例",
        icon: Blocks,
      },
      {
        id: "downloads",
        label: "版本下载",
        description: "浏览 Mojang 正式版与快照版本清单并快速建档",
        icon: Download,
      },
    ],
  },
  {
    title: "系统与账号",
    items: [
      {
        id: "accounts",
        label: "账号管理",
        description:
          "管理离线模式、微软正版与第三方皮肤站（Authlib-Injector）账号",
        icon: UserCircle2,
      },
      {
        id: "settings",
        label: "核心与设置",
        description: "配置外观主题、默认内存、Java 运行时与引擎依赖",
        icon: Settings,
      },
    ],
  },
];

export const ALL_NAV_ITEMS: NavItemConfig[] = NAV_GROUPS.flatMap(
  (group) => group.items,
);

export const MOD_LOADERS: {
  id: ModLoader;
  label: string;
  shortDesc: string;
  badgeClass: string;
}[] = [
  {
    id: "vanilla",
    label: "Vanilla",
    shortDesc: "纯净原版体验",
    badgeClass:
      "border-zinc-500/30 bg-zinc-500/15 text-zinc-700 dark:text-zinc-300",
  },
  {
    id: "fabric",
    label: "Fabric",
    shortDesc: "轻量高速现代模组加载器",
    badgeClass:
      "border-amber-500/30 bg-amber-500/15 text-amber-700 dark:text-amber-300",
  },
  {
    id: "quilt",
    label: "Quilt",
    shortDesc: "兼容 Fabric 生态的分支加载器",
    badgeClass:
      "border-fuchsia-500/30 bg-fuchsia-500/15 text-fuchsia-700 dark:text-fuchsia-300",
  },
  {
    id: "forge",
    label: "Forge",
    shortDesc: "经典大型整合包常用加载器",
    badgeClass:
      "border-sky-500/30 bg-sky-500/15 text-sky-700 dark:text-sky-300",
  },
  {
    id: "neoforge",
    label: "NeoForge",
    shortDesc: "新一代社区维护 Forge 分支",
    badgeClass:
      "border-orange-500/30 bg-orange-500/15 text-orange-700 dark:text-orange-300",
  },
];

export function getLoaderMeta(loader: ModLoader) {
  return MOD_LOADERS.find((item) => item.id === loader) ?? MOD_LOADERS[0];
}
