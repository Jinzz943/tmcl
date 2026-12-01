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
  totalPlaytimeSeconds: number;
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
  playtimeSeconds?: number;
}

export interface CreateInstanceRequest {
  name: string;
  minecraftVersion: string;
  loader: ModLoader;
  loaderVersion?: string;
  memoryMb?: number;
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
