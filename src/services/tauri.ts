import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import type {
  AccountSummary,
  AccountsSnapshot,
  AuthConfig,
  AuthlibInjectorStatus,
  MicrosoftDeviceCodeStart,
  MicrosoftLoginProgressEvent,
  YggdrasilLoginResult,
  YggdrasilServerInfo,
} from "../types/auth";
import type {
  DownloadProgressEvent,
  InstanceJavaOverride,
  JavaBuildPackage,
  JavaResolveRequest,
  JavaRuntimeConfig,
  JavaRuntimeEntry,
  JavaSelectionRef,
  MirrorRule,
  ProviderDescriptor,
  ResolvedJavaResult,
  VersionMatchResult,
} from "../types/javaRuntime";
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
const PLAYTIME_STORAGE_KEY = "tmcl_preview_total_playtime_seconds";

function loadPreviewPlaytimeSeconds(): number {
  try {
    const raw = localStorage.getItem(PLAYTIME_STORAGE_KEY);
    if (raw) {
      const parsed = Number(raw);
      if (Number.isFinite(parsed) && parsed >= 0) {
        return Math.floor(parsed);
      }
    }
  } catch {
    // ignore storage errors in preview mode
  }
  return 0;
}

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
      playtimeSeconds: 0,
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
      totalPlaytimeSeconds: loadPreviewPlaytimeSeconds(),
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
      playtimeSeconds: 0,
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

export async function openExternalUrl(url: string): Promise<void> {
  if (isTauriRuntime()) {
    await openUrl(url);
    return;
  }
  window.open(url, "_blank", "noopener,noreferrer");
}

export async function launchInstance(
  instanceId: string,
  accountId?: string | null,
  playerName?: string | null,
): Promise<string> {
  if (!isTauriRuntime()) {
    throw new Error(
      "浏览器预览模式无法启动本地 JVM，请安装 Rust 后使用 `pnpm tauri dev` 运行桌面端。",
    );
  }
  return invoke<string>("launch_instance", {
    instanceId,
    accountId: accountId ?? null,
    playerName: playerName ?? null,
  });
}

// ============================================================================
// 账号与统一登录认证 IPC 封装（离线 / 微软正版 / 第三方皮肤站）
// ============================================================================

const PREVIEW_ACCOUNTS_KEY = "tmcl_preview_accounts_snapshot_v2";

function generatePreviewUuid(seed: string): string {
  let h1 = 0xdeadbeef ^ seed.length;
  let h2 = 0x41c6ce57 ^ seed.length;
  for (let i = 0; i < seed.length; i++) {
    const ch = seed.charCodeAt(i);
    h1 = Math.imul(h1 ^ ch, 2654435761);
    h2 = Math.imul(h2 ^ ch, 1597334677);
  }
  const part = (n: number) => (n >>> 0).toString(16).padStart(8, "0");
  const raw = `${part(h1)}${part(h2)}${part(h1 ^ 0x55aa55aa)}${part(h2 ^ 0xaa55aa55)}`;
  return `${raw.slice(0, 8)}-${raw.slice(8, 12)}-3${raw.slice(13, 16)}-8${raw.slice(17, 20)}-${raw.slice(20, 32)}`;
}

function loadPreviewAccountsSnapshot(): AccountsSnapshot {
  try {
    const raw = localStorage.getItem(PREVIEW_ACCOUNTS_KEY);
    if (raw) {
      return JSON.parse(raw) as AccountsSnapshot;
    }
  } catch {
    // ignore storage errors in preview mode
  }
  const now = Math.floor(Date.now() / 1000);
  const steveUuid = "5627dd98-e6be-3c21-b8a8-e92344183641";
  const steveId = `offline:${steveUuid}`;
  return {
    activeAccountId: steveId,
    accounts: [
      {
        id: steveId,
        accountType: "offline",
        username: "Steve",
        uuid: steveUuid,
        skinUrl: null,
        skinModel: "classic",
        capeUrl: null,
        xuid: null,
        expiresAt: null,
        yggdrasilServerUrl: null,
        yggdrasilServerName: null,
        yggdrasilHomepage: null,
        yggdrasilRegister: null,
        yggdrasilLoginAccount: null,
        customUuid: false,
        createdAt: now,
        lastUsedAt: now,
        isActive: true,
        needsReauth: false,
      },
    ],
    authConfig: {
      microsoftClientId: "",
      authlibInjectorMirrorEnabled: false,
    },
    yggdrasilServers: [],
  };
}

function savePreviewAccountsSnapshot(
  snapshot: AccountsSnapshot,
): AccountsSnapshot {
  const activeId = snapshot.activeAccountId;
  const normalized: AccountsSnapshot = {
    ...snapshot,
    accounts: snapshot.accounts.map((acc) => ({
      ...acc,
      isActive: acc.id === activeId,
    })),
  };
  try {
    localStorage.setItem(PREVIEW_ACCOUNTS_KEY, JSON.stringify(normalized));
  } catch {
    // ignore storage errors
  }
  return normalized;
}

export async function authGetSnapshot(): Promise<AccountsSnapshot> {
  if (!isTauriRuntime()) {
    return loadPreviewAccountsSnapshot();
  }
  return invoke<AccountsSnapshot>("auth_get_snapshot");
}

export async function authGetConfig(): Promise<AuthConfig> {
  if (!isTauriRuntime()) {
    return loadPreviewAccountsSnapshot().authConfig;
  }
  return invoke<AuthConfig>("auth_get_config");
}

export async function authUpdateConfig(
  config: AuthConfig,
): Promise<AuthConfig> {
  if (!isTauriRuntime()) {
    const snap = loadPreviewAccountsSnapshot();
    snap.authConfig = {
      microsoftClientId: config.microsoftClientId.trim(),
      authlibInjectorMirrorEnabled: config.authlibInjectorMirrorEnabled,
    };
    savePreviewAccountsSnapshot(snap);
    return snap.authConfig;
  }
  return invoke<AuthConfig>("auth_update_config", { config });
}

export async function authAddOfflineAccount(
  username: string,
  customUuid?: string | null,
): Promise<AccountSummary> {
  if (!isTauriRuntime()) {
    const trimmed = username.trim();
    if (!/^[A-Za-z0-9_]{3,16}$/.test(trimmed)) {
      throw new Error("离线玩家名称需为 3~16 位英文字母、数字或下划线");
    }
    const snap = loadPreviewAccountsSnapshot();
    const now = Math.floor(Date.now() / 1000);
    const uuid =
      customUuid && customUuid.trim()
        ? customUuid.trim().toLowerCase()
        : generatePreviewUuid(`OfflinePlayer:${trimmed}`);
    const existing = snap.accounts.find(
      (a) =>
        a.accountType === "offline" &&
        a.username.toLowerCase() === trimmed.toLowerCase(),
    );
    if (existing) {
      existing.username = trimmed;
      existing.uuid = uuid;
      existing.customUuid = Boolean(customUuid && customUuid.trim());
      existing.lastUsedAt = now;
      snap.activeAccountId = existing.id;
      const saved = savePreviewAccountsSnapshot(snap);
      return saved.accounts.find((a) => a.id === existing.id)!;
    }
    const id = `offline:${Date.now()}-${Math.random().toString(16).slice(2, 8)}`;
    const created: AccountSummary = {
      id,
      accountType: "offline",
      username: trimmed,
      uuid,
      skinUrl: null,
      skinModel: "classic",
      capeUrl: null,
      xuid: null,
      expiresAt: null,
      yggdrasilServerUrl: null,
      yggdrasilServerName: null,
      yggdrasilHomepage: null,
      yggdrasilRegister: null,
      yggdrasilLoginAccount: null,
      customUuid: Boolean(customUuid && customUuid.trim()),
      createdAt: now,
      lastUsedAt: now,
      isActive: true,
      needsReauth: false,
    };
    snap.accounts.push(created);
    snap.activeAccountId = id;
    savePreviewAccountsSnapshot(snap);
    return created;
  }
  return invoke<AccountSummary>("auth_add_offline_account", {
    username,
    customUuid: customUuid?.trim() ? customUuid.trim() : null,
  });
}

export async function authUpdateOfflineAccount(
  accountId: string,
  username: string,
  customUuid?: string | null,
): Promise<AccountSummary> {
  if (!isTauriRuntime()) {
    const trimmed = username.trim();
    if (!/^[A-Za-z0-9_]{3,16}$/.test(trimmed)) {
      throw new Error("离线玩家名称需为 3~16 位英文字母、数字或下划线");
    }
    const snap = loadPreviewAccountsSnapshot();
    const target = snap.accounts.find((a) => a.id === accountId);
    if (!target || target.accountType !== "offline") {
      throw new Error("未找到可编辑的离线账号");
    }
    target.username = trimmed;
    target.uuid =
      customUuid && customUuid.trim()
        ? customUuid.trim().toLowerCase()
        : generatePreviewUuid(`OfflinePlayer:${trimmed}`);
    target.customUuid = Boolean(customUuid && customUuid.trim());
    target.lastUsedAt = Math.floor(Date.now() / 1000);
    const saved = savePreviewAccountsSnapshot(snap);
    return saved.accounts.find((a) => a.id === accountId)!;
  }
  return invoke<AccountSummary>("auth_update_offline_account", {
    accountId,
    username,
    customUuid: customUuid?.trim() ? customUuid.trim() : null,
  });
}

export async function authSetActiveAccount(
  accountId: string,
): Promise<AccountsSnapshot> {
  if (!isTauriRuntime()) {
    const snap = loadPreviewAccountsSnapshot();
    snap.activeAccountId = accountId;
    return savePreviewAccountsSnapshot(snap);
  }
  return invoke<AccountsSnapshot>("auth_set_active_account", { accountId });
}

export async function authRemoveAccount(
  accountId: string,
): Promise<AccountsSnapshot> {
  if (!isTauriRuntime()) {
    const snap = loadPreviewAccountsSnapshot();
    snap.accounts = snap.accounts.filter((a) => a.id !== accountId);
    if (snap.activeAccountId === accountId) {
      snap.activeAccountId = snap.accounts[0]?.id ?? null;
    }
    return savePreviewAccountsSnapshot(snap);
  }
  return invoke<AccountsSnapshot>("auth_remove_account", { accountId });
}

export async function authRefreshAccount(
  accountId: string,
): Promise<AccountSummary> {
  if (!isTauriRuntime()) {
    const snap = loadPreviewAccountsSnapshot();
    const found = snap.accounts.find((a) => a.id === accountId);
    if (!found) {
      throw new Error("未找到指定账号");
    }
    found.needsReauth = false;
    found.lastUsedAt = Math.floor(Date.now() / 1000);
    savePreviewAccountsSnapshot(snap);
    return found;
  }
  return invoke<AccountSummary>("auth_refresh_account", { accountId });
}

export async function authMicrosoftStartDeviceCode(
  clientId?: string | null,
): Promise<MicrosoftDeviceCodeStart> {
  if (!isTauriRuntime()) {
    throw new Error(
      "浏览器预览模式无法直连微软 OAuth 端点，请运行 `pnpm tauri dev` 在桌面端进行微软正版登录。",
    );
  }
  return invoke<MicrosoftDeviceCodeStart>("auth_microsoft_start_device_code", {
    clientId: clientId?.trim() ? clientId.trim() : null,
  });
}

export async function authMicrosoftCompleteLogin(
  flowId: string,
): Promise<AccountSummary> {
  if (!isTauriRuntime()) {
    throw new Error("请在 Tauri 桌面端执行微软正版登录");
  }
  return invoke<AccountSummary>("auth_microsoft_complete_login", { flowId });
}

export async function authMicrosoftCancelLogin(
  flowId: string,
): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke<boolean>("auth_microsoft_cancel_login", { flowId });
}

export async function authYggdrasilProbeServer(
  serverUrl: string,
): Promise<YggdrasilServerInfo> {
  if (!isTauriRuntime()) {
    throw new Error(
      "浏览器预览模式受限于 CORS 无法探测第三方皮肤站，请运行 `pnpm tauri dev` 在桌面端使用。",
    );
  }
  return invoke<YggdrasilServerInfo>("auth_yggdrasil_probe_server", {
    serverUrl,
  });
}

export async function authYggdrasilRemoveServer(
  apiRoot: string,
): Promise<YggdrasilServerInfo[]> {
  if (!isTauriRuntime()) {
    const snap = loadPreviewAccountsSnapshot();
    snap.yggdrasilServers = snap.yggdrasilServers.filter(
      (s) => s.apiRoot !== apiRoot,
    );
    savePreviewAccountsSnapshot(snap);
    return snap.yggdrasilServers;
  }
  return invoke<YggdrasilServerInfo[]>("auth_yggdrasil_remove_server", {
    apiRoot,
  });
}

export async function authYggdrasilLogin(
  serverUrl: string,
  username: string,
  password: string,
): Promise<YggdrasilLoginResult> {
  if (!isTauriRuntime()) {
    throw new Error("请在 Tauri 桌面端登录第三方皮肤站");
  }
  return invoke<YggdrasilLoginResult>("auth_yggdrasil_login", {
    serverUrl,
    username,
    password,
  });
}

export async function authYggdrasilSelectProfile(
  pendingSessionId: string,
  profileId: string,
): Promise<AccountSummary> {
  if (!isTauriRuntime()) {
    throw new Error("请在 Tauri 桌面端选择皮肤站角色");
  }
  return invoke<AccountSummary>("auth_yggdrasil_select_profile", {
    pendingSessionId,
    profileId,
  });
}

export async function authGetInjectorStatus(): Promise<AuthlibInjectorStatus> {
  if (!isTauriRuntime()) {
    return {
      installed: false,
      version: null,
      buildNumber: null,
      jarPath: null,
      sha256: null,
      verified: false,
    };
  }
  return invoke<AuthlibInjectorStatus>("auth_get_injector_status");
}

export async function authEnsureInjector(
  forceRefresh = false,
): Promise<AuthlibInjectorStatus> {
  if (!isTauriRuntime()) {
    throw new Error("浏览器预览模式无法下载本地 authlib-injector.jar");
  }
  return invoke<AuthlibInjectorStatus>("auth_ensure_injector", {
    forceRefresh,
  });
}

export async function listenMicrosoftLoginProgress(
  handler: (event: MicrosoftLoginProgressEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<MicrosoftLoginProgressEvent>(
    "auth-microsoft-progress",
    (ev) => {
      handler(ev.payload);
    },
  );
}

// ============================================================================
// Java / JRE 多版本运行时管理 IPC 封装
// ============================================================================

const PREVIEW_JAVA_CONFIG: JavaRuntimeConfig = {
  providers: [
    { id: "mojang", enabled: true, priority: 1, customEndpoint: null },
    { id: "adoptium", enabled: true, priority: 2, customEndpoint: null },
    { id: "zulu", enabled: false, priority: 3, customEndpoint: null },
  ],
  mirror: {
    enabled: false,
    mode: "fallbackOnly",
    rules: [],
  },
  autoDownload: true,
  globalDefault: null,
  instanceOverrides: {},
  managedInstallDir: "%APPDATA%\\tmcl\\runtimes",
  manualPaths: [],
  versionRules: [
    {
      id: "mc-26.1-plus",
      description: "Minecraft 26.1 及以上版本（2026 新版本体系）",
      loaders: [],
      minVersion: "26.1",
      maxVersionExclusive: null,
      minSnapshot: "26w01a",
      maxSnapshotExclusive: null,
      recommendedMajor: 25,
      compatibleMajors: [25],
      referenceSource: "Mojang Piston Meta (java-runtime-epsilon)",
    },
    {
      id: "mc-1.20.5-to-1.21.x",
      description: "Minecraft 1.20.5 – 1.21.x（含快照 24w14a 起）",
      loaders: [],
      minVersion: "1.20.5",
      maxVersionExclusive: "26.1",
      minSnapshot: "24w14a",
      maxSnapshotExclusive: "26w01a",
      recommendedMajor: 21,
      compatibleMajors: [21],
      referenceSource:
        "Mojang 1.20.5 官方公告与 Piston Meta (java-runtime-delta)",
    },
    {
      id: "mc-1.18-to-1.20.4",
      description: "Minecraft 1.18 – 1.20.4（含快照 21w44a – 24w13a）",
      loaders: [],
      minVersion: "1.18",
      maxVersionExclusive: "1.20.5",
      minSnapshot: "21w44a",
      maxSnapshotExclusive: "24w14a",
      recommendedMajor: 17,
      compatibleMajors: [17],
      referenceSource:
        "Mojang 1.18 官方说明与 Piston Meta (java-runtime-gamma)",
    },
    {
      id: "mc-1.17-to-1.17.1",
      description: "Minecraft 1.17 – 1.17.1",
      loaders: [],
      minVersion: "1.17",
      maxVersionExclusive: "1.18",
      minSnapshot: "21w19a",
      maxSnapshotExclusive: "21w44a",
      recommendedMajor: 17,
      compatibleMajors: [17, 16],
      referenceSource: "Mojang 1.17 要求（最低 Java 16，推荐 Java 17 LTS）",
    },
    {
      id: "mc-1.16.5-and-older",
      description: "Minecraft 1.16.5 及更早版本（1.12.2 / 1.8.9 / 1.7.10）",
      loaders: [],
      minVersion: null,
      maxVersionExclusive: "1.17",
      minSnapshot: null,
      maxSnapshotExclusive: "21w19a",
      recommendedMajor: 8,
      compatibleMajors: [8],
      referenceSource: "Mojang Piston Meta (jre-legacy) 与 Forge 官方要求",
    },
  ],
};

let previewConfigState: JavaRuntimeConfig =
  structuredClone(PREVIEW_JAVA_CONFIG);

export async function javaListRuntimes(): Promise<JavaRuntimeEntry[]> {
  if (!isTauriRuntime()) {
    return [
      {
        id: "preview-java21",
        path: "C:\\Program Files\\Microsoft\\jdk-21.0.3.9-hotspot\\bin\\java.exe",
        homeDir: "C:\\Program Files\\Microsoft\\jdk-21.0.3.9-hotspot",
        majorVersion: 21,
        fullVersion: "21.0.3+9-LTS",
        vendor: "Microsoft",
        arch: "x64",
        is64bit: true,
        runtimeKind: "jdk",
        origin: "localScan",
        sourceDetail: "本机目录 (Microsoft OpenJDK · 预览)",
        providerId: null,
        verificationStatus: "verified",
        verificationError: null,
        isManaged: false,
        isDefault: false,
        installedAt: null,
      },
    ];
  }
  return invoke<JavaRuntimeEntry[]>("java_list_runtimes");
}

export async function javaVerifyRuntime(
  idOrPath: string,
): Promise<JavaRuntimeEntry> {
  if (!isTauriRuntime()) {
    throw new Error("浏览器预览模式无法执行本地 java -version 探测");
  }
  return invoke<JavaRuntimeEntry>("java_verify_runtime", { idOrPath });
}

export async function javaGetConfig(): Promise<JavaRuntimeConfig> {
  if (!isTauriRuntime()) {
    return structuredClone(previewConfigState);
  }
  return invoke<JavaRuntimeConfig>("java_get_config");
}

export async function javaUpdateConfig(
  config: JavaRuntimeConfig,
): Promise<JavaRuntimeConfig> {
  if (!isTauriRuntime()) {
    previewConfigState = structuredClone(config);
    return structuredClone(previewConfigState);
  }
  return invoke<JavaRuntimeConfig>("java_update_config", { config });
}

export async function javaListProviders(): Promise<ProviderDescriptor[]> {
  if (!isTauriRuntime()) {
    return [
      {
        id: "mojang",
        displayName: "Mojang 官方 Java Runtime",
        description: "与 Minecraft 官方启动器同源的 Java Runtime 清单",
        supportedPlatforms: [{ os: "windows", arch: "x64" }],
        supportedMajors: [8, 16, 17, 21, 25],
        documentationUrl:
          "https://minecraft.wiki/w/Java_Edition_version_manifest",
        defaultEnabled: true,
        optional: false,
      },
      {
        id: "adoptium",
        displayName: "Eclipse Adoptium (Temurin)",
        description: "Eclipse Foundation 官方 Temurin API v3（SHA-256）",
        supportedPlatforms: [{ os: "windows", arch: "x64" }],
        supportedMajors: [8, 11, 17, 21, 25],
        documentationUrl: "https://api.adoptium.net/swagger-ui",
        defaultEnabled: true,
        optional: false,
      },
      {
        id: "zulu",
        displayName: "Azul Zulu OpenJDK",
        description: "Azul Metadata API v1 社区版（可选开关，SHA-256）",
        supportedPlatforms: [{ os: "windows", arch: "x64" }],
        supportedMajors: [8, 11, 17, 21, 25],
        documentationUrl: "https://api.azul.com/metadata/v1/docs/swagger",
        defaultEnabled: false,
        optional: true,
      },
    ];
  }
  return invoke<ProviderDescriptor[]>("java_list_providers");
}

export async function javaQueryProviderBuilds(
  providerId: string,
  majorVersion: number,
): Promise<JavaBuildPackage[]> {
  if (!isTauriRuntime()) {
    throw new Error("请在 Tauri 桌面端查询实时构建元数据");
  }
  return invoke<JavaBuildPackage[]>("java_query_provider_builds", {
    providerId,
    majorVersion,
  });
}

export async function javaInstallRuntime(
  majorVersion: number,
  preferredProviderId?: string | null,
  taskId?: string | null,
): Promise<JavaRuntimeEntry> {
  if (!isTauriRuntime()) {
    throw new Error("浏览器预览模式无法下载并安装本地 Java 运行时");
  }
  return invoke<JavaRuntimeEntry>("java_install_runtime", {
    majorVersion,
    preferredProviderId: preferredProviderId ?? null,
    taskId: taskId ?? null,
  });
}

export async function javaCancelInstall(taskId: string): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke<boolean>("java_cancel_install", { taskId });
}

export async function javaUninstallRuntime(runtimeId: string): Promise<void> {
  if (!isTauriRuntime()) {
    throw new Error("浏览器预览模式无法卸载本地 Java 运行时");
  }
  return invoke<void>("java_uninstall_runtime", { runtimeId });
}

export async function javaAddManualRuntime(
  path: string,
): Promise<JavaRuntimeEntry> {
  if (!isTauriRuntime()) {
    throw new Error("浏览器预览模式无法校验本地 java.exe");
  }
  return invoke<JavaRuntimeEntry>("java_add_manual_runtime", { path });
}

export async function javaRemoveManualRuntime(path: string): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>("java_remove_manual_runtime", { path });
}

export async function javaSetGlobalDefault(
  selection: JavaSelectionRef | null,
): Promise<JavaRuntimeConfig> {
  if (!isTauriRuntime()) {
    previewConfigState.globalDefault = selection;
    return structuredClone(previewConfigState);
  }
  return invoke<JavaRuntimeConfig>("java_set_global_default", { selection });
}

export async function javaSetInstanceOverride(
  instanceId: string,
  overrideCfg: InstanceJavaOverride | null,
): Promise<JavaRuntimeConfig> {
  if (!isTauriRuntime()) {
    if (overrideCfg) {
      previewConfigState.instanceOverrides[instanceId] = overrideCfg;
    } else {
      delete previewConfigState.instanceOverrides[instanceId];
    }
    return structuredClone(previewConfigState);
  }
  return invoke<JavaRuntimeConfig>("java_set_instance_override", {
    instanceId,
    overrideCfg,
  });
}

export async function javaMatchMinecraftVersion(
  minecraftVersion: string,
  loader?: string | null,
): Promise<VersionMatchResult> {
  if (!isTauriRuntime()) {
    const major =
      minecraftVersion.startsWith("1.16") ||
      minecraftVersion.startsWith("1.12") ||
      minecraftVersion.startsWith("1.8")
        ? 8
        : minecraftVersion.startsWith("1.18") ||
            minecraftVersion.startsWith("1.19") ||
            minecraftVersion.startsWith("1.20.1") ||
            minecraftVersion.startsWith("1.20.4")
          ? 17
          : 21;
    return {
      minecraftVersion,
      loader: loader ?? null,
      recommendedMajor: major,
      compatibleMajors: [major],
      ruleId: "preview-rule",
      ruleDescription: "浏览器预览模拟匹配",
      referenceSource: "Mojang 官方要求",
    };
  }
  return invoke<VersionMatchResult>("java_match_minecraft_version", {
    minecraftVersion,
    loader: loader ?? null,
  });
}

export async function javaResolveForInstance(
  request: JavaResolveRequest,
): Promise<ResolvedJavaResult> {
  if (!isTauriRuntime()) {
    throw new Error("请在 Tauri 桌面端执行完整运行时解析");
  }
  return invoke<ResolvedJavaResult>("java_resolve_for_instance", { request });
}

export async function javaExampleMirrorRules(): Promise<MirrorRule[]> {
  if (!isTauriRuntime()) {
    return [
      {
        name: "Adoptium GitHub Releases 加速示例",
        enabled: false,
        providerIds: ["adoptium"],
        matchPrefix: "https://github.com/adoptium/",
        replacePrefix: null,
        mirrorRoot: "https://your-mirror.example.com/github/{path}",
      },
    ];
  }
  return invoke<MirrorRule[]>("java_example_mirror_rules");
}

export async function listenJavaInstallProgress(
  handler: (event: DownloadProgressEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<DownloadProgressEvent>("java-runtime-progress", (ev) => {
    handler(ev.payload);
  });
}

export async function listenPlaytimeUpdated(
  handler: (totalSeconds: number) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<number>("playtime-updated", (ev) => {
    handler(ev.payload);
  });
}
