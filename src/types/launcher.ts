import type { GameUserSettings } from "@/types/gameSettings";

export type ModLoader = "vanilla" | "fabric" | "quilt" | "forge" | "neoforge";

export interface CrateDependencyInfo {
  name: string;
  version: string;
  role: string;
  repository: string;
}

export interface LauncherInfo {
  name: string;
  version: string;
  os: string;
  arch: string;
  dataDir: string;
  minecraftDir: string;
  coreCrates: CrateDependencyInfo[];
}

export interface InstanceProfile {
  id: string;
  name: string;
  minecraftVersion: string;
  loader: ModLoader;
  loaderVersion: string;
  memoryMb: number;
  javaPath?: string | null;
  gameDir: string;
  createdAt: number;
  /** 为 true 时使用全局游戏设置。旧数据缺省视为继承。 */
  inheritGameSettings: boolean;
  /** 关闭继承后的独立副本；继承开启时可能仍保留上一份副本。 */
  gameSettings: GameUserSettings | null;
}

export interface CreateInstanceRequest {
  name: string;
  minecraftVersion: string;
  loader: ModLoader;
  loaderVersion?: string;
  memoryMb?: number;
  /** 缺省为 true。 */
  inheritGameSettings?: boolean;
}

export interface MinecraftVersionEntry {
  id: string;
  type: string;
  url: string;
  releaseTime: string;
}

export interface MinecraftVersionManifest {
  latestRelease: string;
  latestSnapshot: string;
  versions: MinecraftVersionEntry[];
}

export interface JavaRuntimeInfo {
  path: string;
  version: string;
  source: string;
}

export interface ModrinthProjectSummary {
  id: string;
  slug: string;
  title: string;
  description: string;
  downloads: number;
  iconUrl?: string | null;
}
