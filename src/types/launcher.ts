export type ModLoader = "vanilla" | "fabric" | "quilt" | "forge" | "neoforge";

export type AccountKind = "microsoft" | "offline" | "authlibInjector";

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

export interface SkinInfo {
  id?: string | null;
  url: string;
  variant: string;
  state?: string | null;
}

export interface CapeInfo {
  id?: string | null;
  url: string;
  alias?: string | null;
}

export interface AccountView {
  id: string;
  kind: AccountKind;
  username: string;
  uuid: string;
  userType: string;
  tokenPreview: string;
  xuid?: string | null;
  apiUrl?: string | null;
  serverName?: string | null;
  hasPrefetchedMeta: boolean;
  skin?: SkinInfo | null;
  cape?: CapeInfo | null;
  hasGameOwnership: boolean;
  expiresAt?: number | null;
  isExpired: boolean;
  canRefresh: boolean;
  createdAt: number;
  lastUsedAt: number;
}

export interface AuthlibInjectorStatus {
  installed: boolean;
  jarPath: string;
  version?: string | null;
  sha256?: string | null;
}

export interface AccountListResponse {
  accounts: AccountView[];
  activeAccountId?: string | null;
  msClientId: string;
  authlibInjector: AuthlibInjectorStatus;
}

export interface DeviceCodeSession {
  deviceCode: string;
  userCode: string;
  verificationUri: string;
  expiresIn: number;
  interval: number;
  message: string;
  clientId: string;
}

export interface MicrosoftAuthProgressEvent {
  step: number;
  totalSteps: number;
  title: string;
  detail: string;
  status: "running" | "done" | "error";
}

export interface YggdrasilServerInfo {
  apiUrl: string;
  serverName: string;
  implementationName?: string | null;
  implementationVersion?: string | null;
  homepage?: string | null;
  registerUrl?: string | null;
  skinDomains: string[];
  prefetchedMetaB64: string;
}

export interface YggdrasilProfileChoice {
  id: string;
  uuid: string;
  name: string;
}

export type YggdrasilLoginOutcome =
  | {
      status: "authenticated";
      account: AccountView;
    }
  | {
      status: "selectProfile";
      apiUrl: string;
      serverName: string;
      prefetchedMetaB64: string;
      accessToken: string;
      clientToken: string;
      profiles: YggdrasilProfileChoice[];
    };
