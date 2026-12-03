import { invoke } from "@tauri-apps/api/core";
import { previewCurseForgeConfigured } from "@/services/curseforge";
import { isTauriRuntime } from "@/services/tauri";
import type {
  ImportMarketplaceRequest,
  ImportMarketplaceResult,
  MarketplaceHit,
  MarketplaceSearchRequest,
  MarketplaceSearchResponse,
} from "@/types/marketplace";

const PREVIEW_HITS: MarketplaceHit[] = [
  {
    projectId: "AANobbMI",
    slug: "sodium",
    title: "Sodium",
    description: "现代渲染引擎，显著提高帧率并降低卡顿。",
    author: "jellysquid3",
    projectType: "mod",
    downloads: 68_500_000,
    follows: 4_200,
    iconUrl: null,
    categories: ["optimization", "fabric", "quilt"],
    displayCategories: ["optimization", "fabric"],
    gameVersions: ["1.21.4", "1.21.1", "1.20.1"],
    latestVersion: "1.21.4",
    dateModified: "2026-11-02T00:00:00.000Z",
    source: "modrinth",
  },
  {
    projectId: "P7dR8mSH",
    slug: "fabric-api",
    title: "Fabric API",
    description: "绝大多数 Fabric 模组依赖的基础钩子与核心库。",
    author: "modmuss50",
    projectType: "mod",
    downloads: 92_000_000,
    follows: 3_100,
    iconUrl: null,
    categories: ["library", "fabric"],
    displayCategories: ["library", "fabric"],
    gameVersions: ["1.21.4", "1.21.1", "1.20.1"],
    latestVersion: "1.21.4",
    dateModified: "2026-11-18T00:00:00.000Z",
    source: "modrinth",
  },
  {
    projectId: "YL57xq9U",
    slug: "iris",
    title: "Iris Shaders",
    description: "在 Fabric 上加载光影包，并与 Sodium 协同工作。",
    author: "coderbot",
    projectType: "mod",
    downloads: 41_000_000,
    follows: 2_800,
    iconUrl: null,
    categories: ["decoration", "fabric", "quilt"],
    displayCategories: ["fabric"],
    gameVersions: ["1.21.4", "1.21.1", "1.20.1"],
    latestVersion: "1.21.4",
    dateModified: "2026-10-21T00:00:00.000Z",
    source: "modrinth",
  },
  {
    projectId: "gvQqBUqZ",
    slug: "lithium",
    title: "Lithium",
    description: "优化游戏物理与逻辑，不改变原版特性。",
    author: "jellysquid3",
    projectType: "mod",
    downloads: 55_000_000,
    follows: 2_200,
    iconUrl: null,
    categories: ["optimization", "fabric", "quilt"],
    displayCategories: ["optimization", "fabric"],
    gameVersions: ["1.21.4", "1.21.1", "1.20.1"],
    latestVersion: "1.21.4",
    dateModified: "2026-09-14T00:00:00.000Z",
    source: "modrinth",
  },
  {
    projectId: "u6dRKJwZ",
    slug: "jei",
    title: "Just Enough Items",
    description: "查看合成、用途与物品列表的经典工具模组。",
    author: "mezz",
    projectType: "mod",
    downloads: 120_000_000,
    follows: 5_400,
    iconUrl: null,
    categories: ["utility", "fabric", "forge", "neoforge"],
    displayCategories: ["utility", "neoforge"],
    gameVersions: ["1.21.1", "1.20.1"],
    latestVersion: "1.21.1",
    dateModified: "2026-08-03T00:00:00.000Z",
    source: "modrinth",
  },
  {
    projectId: "HVnmMxH1",
    slug: "complementary-reimagined",
    title: "Complementary Reimagined",
    description: "风格均衡的高兼容光影包，适合生存与建筑。",
    author: "EminGT",
    projectType: "shader",
    downloads: 18_000_000,
    follows: 1_900,
    iconUrl: null,
    categories: ["realistic", "fantasy", "iris"],
    displayCategories: ["realistic"],
    gameVersions: ["1.21.4", "1.21.1", "1.20.1"],
    latestVersion: "1.21.4",
    dateModified: "2026-10-02T00:00:00.000Z",
    source: "modrinth",
  },
  {
    projectId: "Q1vvjJYF",
    slug: "bsl-shaders",
    title: "BSL Shaders",
    description: "注重观感与性能平衡的流行光影包。",
    author: "capttatsu",
    projectType: "shader",
    downloads: 22_000_000,
    follows: 1_600,
    iconUrl: null,
    categories: ["semi-realistic", "iris"],
    displayCategories: ["semi-realistic"],
    gameVersions: ["1.21.4", "1.21.1"],
    latestVersion: "1.21.4",
    dateModified: "2026-07-19T00:00:00.000Z",
    source: "modrinth",
  },
  {
    projectId: "hEtG0lGq",
    slug: "makeup-ultra-fast-shaders",
    title: "MakeUp Ultra Fast",
    description: "偏向性能的轻量光影，适合配置有限的设备。",
    author: "XavierFST",
    projectType: "shader",
    downloads: 9_500_000,
    follows: 800,
    iconUrl: null,
    categories: ["cartoon", "potato", "iris"],
    displayCategories: ["cartoon"],
    gameVersions: ["1.21.1", "1.20.1"],
    latestVersion: "1.21.1",
    dateModified: "2026-05-11T00:00:00.000Z",
    source: "modrinth",
  },
  {
    projectId: "1OeKZnNh",
    slug: "fresh-animations",
    title: "Fresh Animations",
    description: "重做玩家、生物与方块动画的材质包。",
    author: "FreshLX",
    projectType: "resourcepack",
    downloads: 14_000_000,
    follows: 2_100,
    iconUrl: null,
    categories: ["themed", "vanilla-like"],
    displayCategories: ["themed"],
    gameVersions: ["1.21.4", "1.21.1", "1.20.1"],
    latestVersion: "1.21.4",
    dateModified: "2026-09-01T00:00:00.000Z",
    source: "modrinth",
  },
  {
    projectId: "h6WbK4gF",
    slug: "faithful-32x",
    title: "Faithful 32x",
    description: "在原版风格上提高分辨率的经典材质包。",
    author: "Faithful",
    projectType: "resourcepack",
    downloads: 7_800_000,
    follows: 1_100,
    iconUrl: null,
    categories: ["vanilla-like", "32x"],
    displayCategories: ["vanilla-like"],
    gameVersions: ["1.21.1", "1.20.1"],
    latestVersion: "1.21.1",
    dateModified: "2026-04-22T00:00:00.000Z",
    source: "modrinth",
  },
  {
    projectId: "8oi3bsk5",
    slug: "terralith",
    title: "Terralith",
    description: "增加大量主世界生物群系的数据包。",
    author: "Starmute",
    projectType: "datapack",
    downloads: 11_000_000,
    follows: 1_700,
    iconUrl: null,
    categories: ["worldgen"],
    displayCategories: ["worldgen"],
    gameVersions: ["1.21.4", "1.21.1", "1.20.1"],
    latestVersion: "1.21.4",
    dateModified: "2026-06-30T00:00:00.000Z",
    source: "modrinth",
  },
  {
    projectId: "ZQdhfFJQ",
    slug: "fabulously-optimized",
    title: "Fabulously Optimized",
    description: "面向原版手感的 Fabric 性能向整合包。",
    author: "robotkoer",
    projectType: "modpack",
    downloads: 6_400_000,
    follows: 900,
    iconUrl: null,
    categories: ["optimization", "fabric", "quilt"],
    displayCategories: ["optimization", "fabric"],
    gameVersions: ["1.21.4", "1.21.1"],
    latestVersion: "1.21.4",
    dateModified: "2026-11-12T00:00:00.000Z",
    source: "modrinth",
  },
  {
    projectId: "qJtKvNqP",
    slug: "all-the-mods",
    title: "All the Mods",
    description: "内容丰富的大型 NeoForge 整合包示例。",
    author: "ATMTeam",
    projectType: "modpack",
    downloads: 3_200_000,
    follows: 640,
    iconUrl: null,
    categories: ["kitchen-sink", "neoforge"],
    displayCategories: ["neoforge"],
    gameVersions: ["1.21.1"],
    latestVersion: "1.21.1",
    dateModified: "2026-03-08T00:00:00.000Z",
    source: "modrinth",
  },
  {
    projectId: "238222",
    slug: "jei",
    title: "Just Enough Items",
    description: "查看合成与物品用途。CurseForge 上的经典工具模组。",
    author: "mezz",
    projectType: "mod",
    downloads: 180_000_000,
    follows: 12_000,
    iconUrl: null,
    categories: ["utility", "fabric", "forge", "neoforge"],
    displayCategories: ["utility"],
    gameVersions: ["1.21.1", "1.20.1"],
    latestVersion: "1.21.1",
    dateModified: "2026-10-11T00:00:00.000Z",
    source: "curseforge",
  },
  {
    projectId: "32274",
    slug: "journeymap",
    title: "JourneyMap",
    description: "实时地图、路径点与小地图。",
    author: "mysticdrew",
    projectType: "mod",
    downloads: 95_000_000,
    follows: 8_400,
    iconUrl: null,
    categories: ["map", "fabric", "forge", "neoforge"],
    displayCategories: ["map"],
    gameVersions: ["1.21.1", "1.20.1"],
    latestVersion: "1.21.1",
    dateModified: "2026-09-02T00:00:00.000Z",
    source: "curseforge",
  },
  {
    projectId: "627684",
    slug: "complementary-reimagined",
    title: "Complementary Reimagined",
    description: "风格均衡的光影包。",
    author: "EminGT",
    projectType: "shader",
    downloads: 22_000_000,
    follows: 3_200,
    iconUrl: null,
    categories: ["realistic"],
    displayCategories: ["realistic"],
    gameVersions: ["1.21.4", "1.21.1", "1.20.1"],
    latestVersion: "1.21.4",
    dateModified: "2026-08-19T00:00:00.000Z",
    source: "curseforge",
  },
  {
    projectId: "513688",
    slug: "terralith",
    title: "Terralith",
    description: "增加大量主世界生物群系的数据包。",
    author: "Starmute",
    projectType: "datapack",
    downloads: 14_000_000,
    follows: 2_100,
    iconUrl: null,
    categories: ["worldgen"],
    displayCategories: ["worldgen"],
    gameVersions: ["1.21.4", "1.21.1", "1.20.1"],
    latestVersion: "1.21.4",
    dateModified: "2026-07-01T00:00:00.000Z",
    source: "curseforge",
  },
  {
    projectId: "715572",
    slug: "all-the-mods-9",
    title: "All the Mods 9",
    description: "内容丰富的 NeoForge 整合包。",
    author: "ATMTeam",
    projectType: "modpack",
    downloads: 8_000_000,
    follows: 1_500,
    iconUrl: null,
    categories: ["kitchen-sink", "neoforge"],
    displayCategories: ["neoforge"],
    gameVersions: ["1.20.1"],
    latestVersion: "1.20.1",
    dateModified: "2026-04-16T00:00:00.000Z",
    source: "curseforge",
  },
];

function loaderMatches(loader: string, hit: MarketplaceHit): boolean {
  const names = [...hit.categories, ...hit.displayCategories].map((item) =>
    item.toLowerCase(),
  );
  if (names.includes(loader)) return true;
  return loader === "quilt" && names.includes("fabric");
}

function previewSearch(
  request: MarketplaceSearchRequest,
): MarketplaceSearchResponse {
  const query = request.query.trim().toLowerCase();
  const source = request.source || "modrinth";
  let hits = PREVIEW_HITS.filter((hit) => {
    if (hit.source !== source) return false;
    if (request.projectType && hit.projectType !== request.projectType) {
      return false;
    }
    if (
      request.loader &&
      (request.projectType === "mod" ||
        request.projectType === "modpack" ||
        !request.projectType) &&
      !loaderMatches(request.loader, hit)
    ) {
      return false;
    }
    if (
      request.gameVersion &&
      !hit.gameVersions.includes(request.gameVersion)
    ) {
      return false;
    }
    if (!query) return true;
    return (
      hit.title.toLowerCase().includes(query) ||
      hit.description.toLowerCase().includes(query) ||
      hit.slug.toLowerCase().includes(query) ||
      hit.author.toLowerCase().includes(query)
    );
  });

  const relevance = (hit: MarketplaceHit) => {
    if (!query) return 0;
    if (hit.title.toLowerCase().startsWith(query)) return 2;
    if (hit.slug.toLowerCase().includes(query)) return 1;
    return 0;
  };

  hits = [...hits].sort((a, b) => {
    switch (request.sort) {
      case "follows":
        return b.follows - a.follows;
      case "newest":
      case "updated":
        return b.dateModified.localeCompare(a.dateModified);
      case "relevance":
        return relevance(b) - relevance(a) || b.downloads - a.downloads;
      default:
        return b.downloads - a.downloads;
    }
  });

  const totalHits = hits.length;
  const offset = Math.max(0, request.offset);
  const limit = Math.min(48, Math.max(1, request.limit));
  return {
    hits: hits.slice(offset, offset + limit),
    offset,
    limit,
    totalHits,
  };
}

export async function searchMarketplace(
  request: MarketplaceSearchRequest,
): Promise<MarketplaceSearchResponse> {
  if (!isTauriRuntime()) {
    if (
      (request.source || "modrinth") === "curseforge" &&
      !previewCurseForgeConfigured()
    ) {
      throw new Error("需要先填写 CurseForge API 密钥");
    }
    return previewSearch(request);
  }
  return invoke<MarketplaceSearchResponse>("search_mod_marketplace", {
    request,
  });
}

export async function importMarketplaceProject(
  request: ImportMarketplaceRequest,
): Promise<ImportMarketplaceResult> {
  if (!isTauriRuntime()) {
    const hit = PREVIEW_HITS.find(
      (item) =>
        item.projectId === request.projectId &&
        item.source === (request.source || "modrinth"),
    );
    const projectType = hit?.projectType ?? "mod";
    const relativeDir =
      projectType === "shader"
        ? "shaderpacks"
        : projectType === "resourcepack"
          ? "resourcepacks"
          : projectType === "datapack"
            ? "datapacks"
            : "mods";
    return {
      instanceId: request.instanceId,
      instanceName: request.instanceId,
      projectTitle: hit?.title ?? request.projectId,
      installed: [
        {
          projectId: request.projectId,
          title: hit?.title ?? request.projectId,
          projectType,
          versionNumber: "preview",
          filename: `${hit?.slug ?? "project"}.jar`,
          relativeDir,
          skippedExisting: false,
        },
      ],
      warnings: [
        request.source === "curseforge"
          ? "当前是浏览器预览，文件没有写入实例目录。桌面端会从 CurseForge 下载兼容文件。"
          : "当前是浏览器预览，文件没有写入实例目录。桌面端会下载兼容版本并放到对应文件夹。",
      ],
    };
  }
  return invoke<ImportMarketplaceResult>("import_marketplace_project", {
    request,
  });
}
