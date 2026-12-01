import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { generateOfflineUuid } from "../utils/offlineUuid";
import type {
  AccountListResponse,
  AccountView,
  AuthlibInjectorStatus,
  CreateInstanceRequest,
  DeviceCodeSession,
  InstanceProfile,
  JavaRuntimeInfo,
  LauncherInfo,
  MicrosoftAuthProgressEvent,
  MinecraftVersionManifest,
  ModrinthProjectSummary,
  YggdrasilLoginOutcome,
  YggdrasilServerInfo,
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

const INSTANCES_STORAGE_KEY = "tmcl_preview_instances";
const ACCOUNTS_STORAGE_KEY = "tmcl_preview_accounts_v1";
const DEFAULT_MS_CLIENT_ID = "c36a9fb6-4f2a-41ff-90bd-ae7cc92031eb";

interface PreviewAccountStore {
  accounts: AccountView[];
  activeAccountId: string | null;
  msClientId: string;
  authlibInjector: AuthlibInjectorStatus;
}

function loadPreviewInstances(): InstanceProfile[] {
  try {
    const raw = localStorage.getItem(INSTANCES_STORAGE_KEY);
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
    localStorage.setItem(INSTANCES_STORAGE_KEY, JSON.stringify(instances));
  } catch {
    // ignore storage errors
  }
}

function loadPreviewAccountStore(): PreviewAccountStore {
  try {
    const raw = localStorage.getItem(ACCOUNTS_STORAGE_KEY);
    if (raw) {
      return JSON.parse(raw) as PreviewAccountStore;
    }
  } catch {
    // ignore storage errors
  }
  const now = Math.floor(Date.now() / 1000);
  const defaultOffline: AccountView = {
    id: "offline-preview-steve",
    kind: "offline",
    username: "Steve",
    uuid: generateOfflineUuid("Steve"),
    userType: "legacy",
    tokenPreview: "000000...0000",
    xuid: null,
    apiUrl: null,
    serverName: null,
    hasPrefetchedMeta: false,
    skin: null,
    cape: null,
    hasGameOwnership: false,
    expiresAt: null,
    isExpired: false,
    canRefresh: false,
    createdAt: now,
    lastUsedAt: now,
  };
  return {
    accounts: [defaultOffline],
    activeAccountId: defaultOffline.id,
    msClientId: DEFAULT_MS_CLIENT_ID,
    authlibInjector: {
      installed: false,
      jarPath: "%APPDATA%/tmcl/authlib-injector/authlib-injector.jar",
      version: null,
      sha256: null,
    },
  };
}

function savePreviewAccountStore(store: PreviewAccountStore): void {
  try {
    localStorage.setItem(ACCOUNTS_STORAGE_KEY, JSON.stringify(store));
  } catch {
    // ignore storage errors
  }
}

export async function openExternalUrl(url: string): Promise<void> {
  if (isTauriRuntime()) {
    await openUrl(url);
    return;
  }
  window.open(url, "_blank", "noopener,noreferrer");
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

// ============================================================================
// Authentication & Account Management IPC
// ============================================================================

export async function listAccounts(): Promise<AccountListResponse> {
  if (!isTauriRuntime()) {
    return loadPreviewAccountStore();
  }
  return invoke<AccountListResponse>("list_accounts");
}

export async function setActiveAccount(accountId: string): Promise<AccountView> {
  if (!isTauriRuntime()) {
    const store = loadPreviewAccountStore();
    const target = store.accounts.find((a) => a.id === accountId);
    if (!target) {
      throw new Error("账户不存在");
    }
    target.lastUsedAt = Math.floor(Date.now() / 1000);
    store.activeAccountId = target.id;
    savePreviewAccountStore(store);
    return target;
  }
  return invoke<AccountView>("set_active_account", { accountId });
}

export async function removeAccount(accountId: string): Promise<void> {
  if (!isTauriRuntime()) {
    const store = loadPreviewAccountStore();
    store.accounts = store.accounts.filter((a) => a.id !== accountId);
    if (store.activeAccountId === accountId) {
      store.activeAccountId = store.accounts[0]?.id ?? null;
    }
    savePreviewAccountStore(store);
    return;
  }
  return invoke<void>("remove_account", { accountId });
}

export async function createOfflineAccount(
  username: string,
  customUuid?: string,
): Promise<AccountView> {
  if (!isTauriRuntime()) {
    const clean = username.trim();
    if (!clean) {
      throw new Error("玩家用户名不能为空");
    }
    const uuid = customUuid?.trim() || generateOfflineUuid(clean);
    const now = Math.floor(Date.now() / 1000);
    const created: AccountView = {
      id: `offline-${now}-${Math.random().toString(16).slice(2, 8)}`,
      kind: "offline",
      username: clean,
      uuid,
      userType: "legacy",
      tokenPreview: "000000...0000",
      xuid: null,
      apiUrl: null,
      serverName: null,
      hasPrefetchedMeta: false,
      skin: null,
      cape: null,
      hasGameOwnership: false,
      expiresAt: null,
      isExpired: false,
      canRefresh: false,
      createdAt: now,
      lastUsedAt: now,
    };
    const store = loadPreviewAccountStore();
    store.accounts = [
      ...store.accounts.filter((a) => !(a.kind === "offline" && a.uuid === uuid)),
      created,
    ];
    store.activeAccountId = created.id;
    savePreviewAccountStore(store);
    return created;
  }
  return invoke<AccountView>("create_offline_account", {
    username,
    customUuid: customUuid?.trim() || null,
  });
}

export async function startMicrosoftDeviceLogin(
  clientId?: string,
): Promise<DeviceCodeSession> {
  if (!isTauriRuntime()) {
    return {
      deviceCode: "preview-device-code",
      userCode: "TMCL-DEMO",
      verificationUri: "https://www.microsoft.com/link",
      expiresIn: 900,
      interval: 5,
      message: "浏览器预览模式演示设备码，真实登录请在 Tauri 桌面端运行。",
      clientId: clientId?.trim() || DEFAULT_MS_CLIENT_ID,
    };
  }
  return invoke<DeviceCodeSession>("start_microsoft_device_login", {
    clientId: clientId?.trim() || null,
  });
}

export async function completeMicrosoftDeviceLogin(
  session: DeviceCodeSession,
): Promise<AccountView> {
  if (!isTauriRuntime()) {
    throw new Error(
      "浏览器预览模式受 CORS 限制无法直连微软 OAuth / Xbox / Mojang 接口；请在 Tauri 桌面端 (`pnpm tauri dev`) 完成真实 5 步正版登录。",
    );
  }
  return invoke<AccountView>("complete_microsoft_device_login", {
    clientId: session.clientId,
    deviceCode: session.deviceCode,
    interval: session.interval,
    expiresIn: session.expiresIn,
  });
}

export async function cancelMicrosoftDeviceLogin(): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  return invoke<void>("cancel_microsoft_device_login");
}

export async function onMicrosoftAuthProgress(
  handler: (event: MicrosoftAuthProgressEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<MicrosoftAuthProgressEvent>("auth://microsoft-progress", (e) => {
    handler(e.payload);
  });
}

export async function refreshAccount(accountId: string): Promise<AccountView> {
  if (!isTauriRuntime()) {
    throw new Error("浏览器预览模式无法刷新远程认证令牌，请在桌面端运行。");
  }
  return invoke<AccountView>("refresh_account", { accountId });
}

export async function discoverYggdrasilServer(
  apiUrl: string,
): Promise<YggdrasilServerInfo> {
  if (!isTauriRuntime()) {
    const normalized = apiUrl.trim().startsWith("http")
      ? apiUrl.trim()
      : `https://${apiUrl.trim()}`;
    return {
      apiUrl: normalized.endsWith("/") ? normalized : `${normalized}/`,
      serverName: `${normalized} (浏览器预览模拟)`,
      implementationName: "Yggdrasil Preview",
      implementationVersion: "1.0.0",
      homepage: normalized,
      registerUrl: null,
      skinDomains: [],
      prefetchedMetaB64: btoa('{"meta":{"serverName":"Preview Yggdrasil"}}'),
    };
  }
  return invoke<YggdrasilServerInfo>("discover_yggdrasil_server", { apiUrl });
}

export async function loginYggdrasilAccount(
  apiUrl: string,
  username: string,
  password: string,
): Promise<YggdrasilLoginOutcome> {
  if (!isTauriRuntime()) {
    throw new Error(
      "浏览器预览模式受 CORS 限制无法直连第三方皮肤站 Yggdrasil API；请在 Tauri 桌面端运行。",
    );
  }
  return invoke<YggdrasilLoginOutcome>("login_yggdrasil_account", {
    apiUrl,
    username,
    password,
  });
}

export async function selectYggdrasilProfile(params: {
  apiUrl: string;
  serverName: string;
  prefetchedMetaB64: string;
  accessToken: string;
  clientToken: string;
  profileId: string;
  profileName: string;
}): Promise<AccountView> {
  if (!isTauriRuntime()) {
    throw new Error("请在 Tauri 桌面端完成外置登录角色绑定。");
  }
  return invoke<AccountView>("select_yggdrasil_profile", params);
}

export async function ensureAuthlibInjector(
  forceUpdate = false,
): Promise<AuthlibInjectorStatus> {
  if (!isTauriRuntime()) {
    const store = loadPreviewAccountStore();
    store.authlibInjector = {
      installed: true,
      jarPath: "%APPDATA%/tmcl/authlib-injector/authlib-injector.jar",
      version: "1.2.8 (preview)",
      sha256: "preview-checksum",
    };
    savePreviewAccountStore(store);
    return store.authlibInjector;
  }
  return invoke<AuthlibInjectorStatus>("ensure_authlib_injector", {
    forceUpdate,
  });
}

export async function launchInstance(
  instanceId: string,
  accountId?: string | null,
): Promise<string> {
  if (!isTauriRuntime()) {
    throw new Error(
      "浏览器预览模式无法启动本地 JVM，请安装 Rust 后使用 `pnpm tauri dev` 运行桌面端。",
    );
  }
  return invoke<string>("launch_instance", {
    instanceId,
    accountId: accountId ?? null,
    playerName: null,
  });
}
