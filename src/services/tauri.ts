import { invoke } from "@tauri-apps/api/core";
import type {
  CreateInstanceRequest,
  InstanceProfile,
  JavaRuntimeInfo,
  LauncherInfo,
  MinecraftVersionManifest,
  ModrinthProjectSummary,
} from "../types/launcher";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

const PREVIEW_CRATES = [
  {
    name: "lighty-launcher",
    version: "26.9.3",
    role: "Minecraft 启动核心、Mod Loader 安装、Java 运行时与认证引擎",
    repository: "https://github.com/Lighty-Launcher/LightyLauncherLib",
  },
  {
    name: "daedalus",
    version: "0.2.3",
    role: "Modrinth 官方 Minecraft 与 Mod Loader 元数据模型标准库",
    repository: "https://github.com/modrinth/daedalus",
  },
  {
    name: "ferinth",
    version: "2.13.1",
    role: "Modrinth API v2 权威 Rust 客户端（Mod / 整合包 / 光影）",
    repository: "https://github.com/gorilla-devs/ferinth",
  },
  {
    name: "furse",
    version: "1.6.1",
    role: "CurseForge REST API 权威 Rust 客户端",
    repository: "https://github.com/gorilla-devs/furse",
  },
];

const STORAGE_KEY = "tmcl_preview_instances";

function loadPreviewInstances(): InstanceProfile[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) {
      return JSON.parse(raw) as InstanceProfile[];
    }
  } catch {
    // ignore storage errors in preview mode
  }
  return [
    {
      id: "fabric-1-21-4",
      name: "Fabric 优化整合",
      minecraftVersion: "1.21.4",
      loader: "fabric",
      loaderVersion: "0.16.10",
      memoryMb: 4096,
      javaPath: null,
      gameDir: "~/tmcl/minecraft/instances/fabric-1-21-4",
      createdAt: Math.floor(Date.now() / 1000),
    },
  ];
}

function savePreviewInstances(instances: InstanceProfile[]): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(instances));
  } catch {
    // ignore storage errors
  }
}

export async function getLauncherInfo(): Promise<LauncherInfo> {
  if (!isTauriRuntime()) {
    return {
      name: "TMCL",
      version: "0.1.0",
      os: "browser-preview",
      arch: "web",
      dataDir: "%APPDATA%/tmcl",
      minecraftDir: "%APPDATA%/tmcl/minecraft",
      coreCrates: PREVIEW_CRATES,
    };
  }
  return invoke<LauncherInfo>("get_launcher_info");
}

export async function listInstances(): Promise<InstanceProfile[]> {
  if (!isTauriRuntime()) {
    return loadPreviewInstances();
  }
  return invoke<InstanceProfile[]>("list_instances");
}

export async function createInstance(
  request: CreateInstanceRequest,
): Promise<InstanceProfile> {
  if (!isTauriRuntime()) {
    const list = loadPreviewInstances();
    const now = Math.floor(Date.now() / 1000);
    const created: InstanceProfile = {
      id: `${request.name.toLowerCase().replace(/[^a-z0-9_-]/g, "-")}-${now}`,
      name: request.name.trim(),
      minecraftVersion: request.minecraftVersion,
      loader: request.loader,
      loaderVersion: request.loaderVersion ?? "",
      memoryMb: request.memoryMb ?? 4096,
      javaPath: null,
      gameDir: `%APPDATA%/tmcl/minecraft/instances/${now}`,
      createdAt: now,
    };
    const next = [...list, created];
    savePreviewInstances(next);
    return created;
  }
  return invoke<InstanceProfile>("create_instance", { request });
}

export async function deleteInstance(instanceId: string): Promise<void> {
  if (!isTauriRuntime()) {
    const next = loadPreviewInstances().filter((i) => i.id !== instanceId);
    savePreviewInstances(next);
    return;
  }
  return invoke<void>("delete_instance", { instanceId });
}

export async function fetchMinecraftVersions(): Promise<MinecraftVersionManifest> {
  if (!isTauriRuntime()) {
    return {
      latestRelease: "1.21.4",
      latestSnapshot: "25w10a",
      versions: [
        { id: "1.21.4", type: "release", url: "", releaseTime: "2024-12-03" },
        { id: "1.21.1", type: "release", url: "", releaseTime: "2024-08-08" },
        { id: "1.20.4", type: "release", url: "", releaseTime: "2023-12-07" },
        { id: "1.20.1", type: "release", url: "", releaseTime: "2023-06-12" },
        { id: "1.19.4", type: "release", url: "", releaseTime: "2023-03-14" },
        { id: "1.12.2", type: "release", url: "", releaseTime: "2017-09-18" },
      ],
    };
  }
  return invoke<MinecraftVersionManifest>("fetch_minecraft_versions");
}

export async function detectJavaRuntimes(): Promise<JavaRuntimeInfo[]> {
  if (!isTauriRuntime()) {
    return [
      {
        path: "C:\\Program Files\\Microsoft\\jdk-21\\bin\\java.exe",
        version: 'openjdk version "21.0.3" (浏览器预览模式)',
        source: "PREVIEW",
      },
    ];
  }
  return invoke<JavaRuntimeInfo[]>("detect_java_runtimes");
}

export async function getModrinthProject(
  idOrSlug: string,
): Promise<ModrinthProjectSummary> {
  if (!isTauriRuntime()) {
    return {
      id: "AANobbMI",
      slug: idOrSlug || "sodium",
      title: `${idOrSlug || "Sodium"} (需在 Tauri 桌面端调用 ferinth 实时查询)`,
      description:
        "当前处于浏览器预览模式；运行 `pnpm tauri dev` 后将通过 Rust 后端的 ferinth 客户端直连 Modrinth API v2。",
      downloads: 68500000,
      iconUrl: null,
    };
  }
  return invoke<ModrinthProjectSummary>("get_modrinth_project", { idOrSlug });
}

export async function launchInstance(
  instanceId: string,
  playerName: string,
): Promise<string> {
  if (!isTauriRuntime()) {
    throw new Error(
      "浏览器预览模式无法启动本地 JVM，请安装 Rust 后使用 `pnpm tauri dev` 运行桌面端。",
    );
  }
  return invoke<string>("launch_instance", { instanceId, playerName });
}
