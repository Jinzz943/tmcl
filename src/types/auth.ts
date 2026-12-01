export type AccountType = "offline" | "microsoft" | "authlibInjector";

export interface AuthConfig {
  microsoftClientId: string;
  authlibInjectorMirrorEnabled: boolean;
}

export interface AccountSummary {
  id: string;
  accountType: AccountType;
  username: string;
  uuid: string;
  skinUrl?: string | null;
  skinModel?: string | null;
  capeUrl?: string | null;
  xuid?: string | null;
  expiresAt?: number | null;
  yggdrasilServerUrl?: string | null;
  yggdrasilServerName?: string | null;
  yggdrasilHomepage?: string | null;
  yggdrasilRegister?: string | null;
  yggdrasilLoginAccount?: string | null;
  customUuid: boolean;
  createdAt: number;
  lastUsedAt: number;
  isActive: boolean;
  needsReauth: boolean;
}

export interface YggdrasilServerInfo {
  apiRoot: string;
  serverName: string;
  implementationName?: string | null;
  implementationVersion?: string | null;
  homepage?: string | null;
  register?: string | null;
  nonEmailLogin: boolean;
  prefetchedBase64: string;
  skinDomains: string[];
  lastCheckedAt: number;
}

export interface AccountsSnapshot {
  accounts: AccountSummary[];
  activeAccountId: string | null;
  authConfig: AuthConfig;
  yggdrasilServers: YggdrasilServerInfo[];
}

export interface MicrosoftDeviceCodeStart {
  flowId: string;
  userCode: string;
  verificationUri: string;
  expiresIn: number;
  interval: number;
  message?: string | null;
}

export type MicrosoftLoginStage =
  | "deviceCode"
  | "polling"
  | "exchangingXbox"
  | "exchangingXsts"
  | "exchangingMinecraft"
  | "fetchingProfile"
  | "completed"
  | "failed"
  | "cancelled";

export interface MicrosoftLoginProgressEvent {
  flowId: string;
  stage: MicrosoftLoginStage;
  message: string;
  userCode?: string | null;
  verificationUri?: string | null;
  account?: AccountSummary | null;
  error?: string | null;
}

export interface YggdrasilProfileOption {
  id: string;
  name: string;
  skinUrl?: string | null;
  skinModel?: string | null;
}

export type YggdrasilLoginResult =
  | {
      status: "authenticated";
      account: AccountSummary;
    }
  | {
      status: "selectProfile";
      pendingSessionId: string;
      serverName: string;
      apiRoot: string;
      profiles: YggdrasilProfileOption[];
    };

export interface AuthlibInjectorStatus {
  installed: boolean;
  version?: string | null;
  buildNumber?: number | null;
  jarPath?: string | null;
  sha256?: string | null;
  verified: boolean;
}
