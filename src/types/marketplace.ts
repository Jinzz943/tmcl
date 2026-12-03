export type MarketplaceProjectType =
  "mod" | "shader" | "resourcepack" | "datapack" | "modpack";

export type MarketplaceSort =
  "relevance" | "downloads" | "follows" | "newest" | "updated";

export type MarketplaceSource = "modrinth" | "curseforge";

export interface MarketplaceSearchRequest {
  query: string;
  projectType: string | null;
  loader: string | null;
  gameVersion: string | null;
  sort: MarketplaceSort | string;
  offset: number;
  limit: number;
  source: MarketplaceSource | string;
}

export interface MarketplaceHit {
  projectId: string;
  slug: string;
  title: string;
  description: string;
  author: string;
  projectType: string;
  downloads: number;
  follows: number;
  iconUrl: string | null;
  categories: string[];
  displayCategories: string[];
  gameVersions: string[];
  latestVersion: string;
  dateModified: string;
  source: string;
}

export interface MarketplaceSearchResponse {
  hits: MarketplaceHit[];
  offset: number;
  limit: number;
  totalHits: number;
}

export interface ImportMarketplaceRequest {
  instanceId: string;
  projectId: string;
  source: MarketplaceSource | string;
}

export interface CurseForgeStatus {
  configured: boolean;
  hint: string | null;
}

export interface InstalledMarketplaceFile {
  projectId: string;
  title: string;
  projectType: string;
  versionNumber: string;
  filename: string;
  relativeDir: string;
  skippedExisting: boolean;
}

export interface ImportMarketplaceResult {
  instanceId: string;
  instanceName: string;
  projectTitle: string;
  installed: InstalledMarketplaceFile[];
  warnings: string[];
}

export const MARKETPLACE_PROJECT_TYPES: {
  id: MarketplaceProjectType | "all";
  label: string;
}[] = [
  { id: "all", label: "全部" },
  { id: "mod", label: "模组" },
  { id: "shader", label: "光影" },
  { id: "resourcepack", label: "材质包" },
  { id: "datapack", label: "数据包" },
  { id: "modpack", label: "整合包" },
];

export const MARKETPLACE_SOURCES: {
  id: MarketplaceSource;
  label: string;
}[] = [
  { id: "modrinth", label: "Modrinth" },
  { id: "curseforge", label: "CurseForge" },
];

export const MARKETPLACE_SORTS: { id: MarketplaceSort; label: string }[] = [
  { id: "relevance", label: "相关度" },
  { id: "downloads", label: "下载量" },
  { id: "follows", label: "关注数" },
  { id: "newest", label: "最新发布" },
  { id: "updated", label: "最近更新" },
];

export function marketplaceProjectLabel(projectType: string): string {
  return (
    MARKETPLACE_PROJECT_TYPES.find((item) => item.id === projectType)?.label ??
    "项目"
  );
}

export function marketplaceSourceLabel(source: string): string {
  return source === "curseforge" ? "CurseForge" : "Modrinth";
}

export function marketplaceProjectHref(
  source: string,
  projectType: string,
  slug: string,
): string {
  if (source === "curseforge") {
    const section =
      projectType === "modpack"
        ? "modpacks"
        : projectType === "resourcepack"
          ? "texture-packs"
          : projectType === "shader"
            ? "shaders"
            : projectType === "datapack"
              ? "data-packs"
              : "mc-mods";
    return `https://www.curseforge.com/minecraft/${section}/${slug}`;
  }
  const section =
    projectType === "shader" ||
    projectType === "resourcepack" ||
    projectType === "datapack" ||
    projectType === "modpack"
      ? projectType
      : "mod";
  return `https://modrinth.com/${section}/${slug}`;
}

export function loaderFilterApplies(projectType: string): boolean {
  return (
    projectType === "all" || projectType === "mod" || projectType === "modpack"
  );
}
