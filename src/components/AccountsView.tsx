import { useEffect, useMemo, useState } from "react";
import {
  Check,
  CheckCircle2,
  Copy,
  Download,
  ExternalLink,
  Globe,
  KeyRound,
  Loader2,
  RefreshCw,
  Server,
  ShieldCheck,
  Sparkles,
  Terminal,
  Trash2,
  User,
  UserCheck,
  XCircle,
} from "lucide-react";
import {
  cancelMicrosoftDeviceLogin,
  completeMicrosoftDeviceLogin,
  createOfflineAccount,
  discoverYggdrasilServer,
  ensureAuthlibInjector,
  loginYggdrasilAccount,
  onMicrosoftAuthProgress,
  openExternalUrl,
  refreshAccount,
  removeAccount,
  selectYggdrasilProfile,
  setActiveAccount,
  startMicrosoftDeviceLogin,
} from "../services/tauri";
import type {
  AccountKind,
  AccountListResponse,
  AccountView,
  DeviceCodeSession,
  MicrosoftAuthProgressEvent,
  YggdrasilProfileChoice,
  YggdrasilServerInfo,
} from "../types/launcher";
import { generateOfflineUuid } from "../utils/offlineUuid";

type AuthModeTab = "microsoft" | "offline" | "yggdrasil";

interface AccountsViewProps {
  accountData: AccountListResponse | null;
  onAccountsChanged: () => Promise<void>;
  onStatus: (msg: string | null) => void;
  onError: (msg: string | null) => void;
}

const MS_FIVE_STEPS = [
  { step: 1, title: "Microsoft OAuth 2.0 授权", subtitle: "Device Code Flow 获取 MS Access Token" },
  { step: 2, title: "Xbox Live (XBL) 验证", subtitle: "换取 XBL Token 与 UHS" },
  { step: 3, title: "XSTS 安全令牌授权", subtitle: "获取 Minecraft 专属 XSTS Token" },
  { step: 4, title: "Mojang 登录接口换取", subtitle: "换取合法 Minecraft Access Token" },
  { step: 5, title: "正版授权与档案拉取", subtitle: "检查 Entitlements 并拉取 UUID 与皮肤" },
];

const YGGDRASIL_PRESETS = [
  { label: "LittleSkin", url: "https://littleskin.cn/api/yggdrasil" },
  { label: "Blessing Skin 示例", url: "https://skin.prinzeugen.net/api/yggdrasil" },
];

export function accountKindLabel(kind: AccountKind): string {
  switch (kind) {
    case "microsoft":
      return "微软正版";
    case "offline":
      return "离线模式";
    case "authlibInjector":
      return "外置登录";
  }
}

export function accountKindBadgeClass(kind: AccountKind): string {
  switch (kind) {
    case "microsoft":
      return "bg-emerald-500/15 text-emerald-300 ring-1 ring-emerald-500/30";
    case "offline":
      return "bg-zinc-700/60 text-zinc-200 ring-1 ring-zinc-600/50";
    case "authlibInjector":
      return "bg-sky-500/15 text-sky-300 ring-1 ring-sky-500/30";
  }
}

export default function AccountsView({
  accountData,
  onAccountsChanged,
  onStatus,
  onError,
}: AccountsViewProps) {
  const [authTab, setAuthTab] = useState<AuthModeTab>("microsoft");
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const [refreshingAccountId, setRefreshingAccountId] = useState<string | null>(null);

  // Microsoft Device Code Flow state
  const [customClientId, setCustomClientId] = useState("");
  const [showAdvancedMs, setShowAdvancedMs] = useState(false);
  const [deviceSession, setDeviceSession] = useState<DeviceCodeSession | null>(null);
  const [isMsAuthorizing, setIsMsAuthorizing] = useState(false);
  const [msProgress, setMsProgress] = useState<Record<number, MicrosoftAuthProgressEvent>>({});

  // Offline mode state
  const [offlineUsername, setOfflineUsername] = useState("");
  const [offlineCustomUuid, setOfflineCustomUuid] = useState("");
  const [useCustomUuid, setUseCustomUuid] = useState(false);
  const [isCreatingOffline, setIsCreatingOffline] = useState(false);

  // Yggdrasil / Authlib-Injector state
  const [yggApiUrl, setYggApiUrl] = useState("https://littleskin.cn/api/yggdrasil");
  const [yggServerInfo, setYggServerInfo] = useState<YggdrasilServerInfo | null>(null);
  const [isDiscoveringServer, setIsDiscoveringServer] = useState(false);
  const [yggUsername, setYggUsername] = useState("");
  const [yggPassword, setYggPassword] = useState("");
  const [isLoggingInYgg, setIsLoggingInYgg] = useState(false);
  const [pendingProfiles, setPendingProfiles] = useState<{
    apiUrl: string;
    serverName: string;
    prefetchedMetaB64: string;
    accessToken: string;
    clientToken: string;
    profiles: YggdrasilProfileChoice[];
  } | null>(null);
  const [isDownloadingInjector, setIsDownloadingInjector] = useState(false);

  const accounts = accountData?.accounts ?? [];
  const activeAccountId = accountData?.activeAccountId ?? null;
  const injector = accountData?.authlibInjector;

  const previewOfflineUuid = useMemo(() => {
    const clean = offlineUsername.trim();
    if (!clean) return "";
    return generateOfflineUuid(clean);
  }, [offlineUsername]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void onMicrosoftAuthProgress((evt) => {
      setMsProgress((prev) => ({ ...prev, [evt.step]: evt }));
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  async function copyToClipboard(key: string, text: string) {
    try {
      await navigator.clipboard.writeText(text);
      setCopiedKey(key);
      window.setTimeout(() => setCopiedKey(null), 1800);
    } catch {
      onError("复制到剪贴板失败，请手动选中复制");
    }
  }

  async function handleSelectActive(account: AccountView) {
    onError(null);
    try {
      await setActiveAccount(account.id);
      await onAccountsChanged();
      onStatus(`已切换当前游戏账户为「${account.username}」(${accountKindLabel(account.kind)})`);
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleRefresh(account: AccountView) {
    setRefreshingAccountId(account.id);
    onError(null);
    try {
      const updated = await refreshAccount(account.id);
      await onAccountsChanged();
      onStatus(`已刷新账户「${updated.username}」的认证令牌与角色信息`);
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setRefreshingAccountId(null);
    }
  }

  async function handleRemove(account: AccountView) {
    onError(null);
    try {
      await removeAccount(account.id);
      await onAccountsChanged();
      onStatus(`已移除账户「${account.username}」`);
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    }
  }

  // ---- Microsoft OAuth 2.0 Device Code Flow ----
  async function handleStartMicrosoftLogin() {
    onError(null);
    onStatus(null);
    setMsProgress({});
    setIsMsAuthorizing(true);
    try {
      const session = await startMicrosoftDeviceLogin(customClientId || undefined);
      setDeviceSession(session);
      setMsProgress({
        1: {
          step: 1,
          totalSteps: 5,
          title: "Microsoft OAuth 2.0 授权",
          detail: `设备码 ${session.userCode} 已生成，请在浏览器完成授权...`,
          status: "running",
        },
      });

      // Immediately start polling + 5-step token exchange in backend
      const account = await completeMicrosoftDeviceLogin(session);
      setDeviceSession(null);
      await onAccountsChanged();
      onStatus(`微软正版登录成功！欢迎回来，${account.username} (${account.uuid})`);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      if (!message.includes("登录已取消")) {
        onError(message);
      } else {
        onStatus("已取消微软正版登录流程");
      }
      setDeviceSession(null);
    } finally {
      setIsMsAuthorizing(false);
    }
  }

  async function handleCancelMicrosoftLogin() {
    await cancelMicrosoftDeviceLogin();
    setDeviceSession(null);
    setIsMsAuthorizing(false);
  }

  async function handleCopyAndOpenVerification(session: DeviceCodeSession) {
    await copyToClipboard("ms-device-code", session.userCode);
    try {
      await openExternalUrl(session.verificationUri);
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    }
  }

  // ---- Offline Mode ----
  async function handleCreateOffline(e: React.FormEvent) {
    e.preventDefault();
    if (!offlineUsername.trim()) {
      onError("请输入离线玩家用户名");
      return;
    }
    setIsCreatingOffline(true);
    onError(null);
    try {
      const created = await createOfflineAccount(
        offlineUsername.trim(),
        useCustomUuid ? offlineCustomUuid.trim() : undefined,
      );
      setOfflineUsername("");
      setOfflineCustomUuid("");
      setUseCustomUuid(false);
      await onAccountsChanged();
      onStatus(`已添加并激活离线账户「${created.username}」(${created.uuid})`);
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setIsCreatingOffline(false);
    }
  }

  // ---- Yggdrasil / Authlib-Injector ----
  async function handleDiscoverServer(urlOverride?: string) {
    const target = (urlOverride ?? yggApiUrl).trim();
    if (!target) {
      onError("请输入外置登录服务器地址");
      return;
    }
    if (urlOverride) setYggApiUrl(urlOverride);
    setIsDiscoveringServer(true);
    onError(null);
    try {
      const info = await discoverYggdrasilServer(target);
      setYggServerInfo(info);
      setYggApiUrl(info.apiUrl);
      onStatus(`已探测到 Yggdrasil 服务器「${info.serverName}」，API Root: ${info.apiUrl}`);
    } catch (err) {
      setYggServerInfo(null);
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setIsDiscoveringServer(false);
    }
  }

  async function handleLoginYggdrasil(e: React.FormEvent) {
    e.preventDefault();
    if (!yggApiUrl.trim() || !yggUsername.trim() || !yggPassword) {
      onError("请填写外置登录 API 地址、账号与密码");
      return;
    }
    setIsLoggingInYgg(true);
    onError(null);
    setPendingProfiles(null);
    try {
      const outcome = await loginYggdrasilAccount(
        yggApiUrl.trim(),
        yggUsername.trim(),
        yggPassword,
      );
      if (outcome.status === "authenticated") {
        setYggPassword("");
        await onAccountsChanged();
        onStatus(
          `外置登录成功：${outcome.account.username} (${outcome.account.serverName ?? outcome.account.apiUrl})`,
        );
      } else {
        setPendingProfiles({
          apiUrl: outcome.apiUrl,
          serverName: outcome.serverName,
          prefetchedMetaB64: outcome.prefetchedMetaB64,
          accessToken: outcome.accessToken,
          clientToken: outcome.clientToken,
          profiles: outcome.profiles,
        });
        onStatus("认证成功，请选择要绑定的游戏角色");
      }
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setIsLoggingInYgg(false);
    }
  }

  async function handleBindYggProfile(choice: YggdrasilProfileChoice) {
    if (!pendingProfiles) return;
    setIsLoggingInYgg(true);
    onError(null);
    try {
      const saved = await selectYggdrasilProfile({
        apiUrl: pendingProfiles.apiUrl,
        serverName: pendingProfiles.serverName,
        prefetchedMetaB64: pendingProfiles.prefetchedMetaB64,
        accessToken: pendingProfiles.accessToken,
        clientToken: pendingProfiles.clientToken,
        profileId: choice.id,
        profileName: choice.name,
      });
      setPendingProfiles(null);
      setYggPassword("");
      await onAccountsChanged();
      onStatus(`已绑定外置登录角色「${saved.username}」(${saved.uuid})`);
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setIsLoggingInYgg(false);
    }
  }

  async function handleEnsureInjector(forceUpdate: boolean) {
    setIsDownloadingInjector(true);
    onError(null);
    try {
      const status = await ensureAuthlibInjector(forceUpdate);
      await onAccountsChanged();
      onStatus(
        `authlib-injector ${status.version ? `v${status.version} ` : ""}已就绪：${status.jarPath}`,
      );
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setIsDownloadingInjector(false);
    }
  }

  return (
    <div className="mx-auto grid max-w-6xl grid-cols-1 gap-6 lg:grid-cols-12">
      {/* Left: Add / Authenticate Account Panel */}
      <section className="space-y-4 rounded-2xl border border-zinc-800 bg-zinc-900/60 p-5 lg:col-span-7">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h3 className="flex items-center gap-2 text-base font-semibold text-white">
              <KeyRound className="h-4 w-4 text-emerald-400" />
              添加与认证账户
            </h3>
            <p className="mt-0.5 text-xs text-zinc-400">
              为游戏进程签发合法的 accessToken、uuid 与 username，支持三种认证体系
            </p>
          </div>
        </div>

        {/* Auth mode switcher */}
        <div className="grid grid-cols-3 gap-2 rounded-xl bg-zinc-950/80 p-1.5 ring-1 ring-zinc-800">
          <button
            type="button"
            onClick={() => setAuthTab("microsoft")}
            className={`flex items-center justify-center gap-1.5 rounded-lg px-3 py-2 text-xs font-medium transition ${
              authTab === "microsoft"
                ? "bg-emerald-500/20 text-emerald-300 ring-1 ring-emerald-500/40"
                : "text-zinc-400 hover:text-zinc-100"
            }`}
          >
            <ShieldCheck className="h-3.5 w-3.5" />
            微软正版
          </button>
          <button
            type="button"
            onClick={() => setAuthTab("offline")}
            className={`flex items-center justify-center gap-1.5 rounded-lg px-3 py-2 text-xs font-medium transition ${
              authTab === "offline"
                ? "bg-zinc-800 text-white ring-1 ring-zinc-600/70"
                : "text-zinc-400 hover:text-zinc-100"
            }`}
          >
            <User className="h-3.5 w-3.5" />
            离线模式
          </button>
          <button
            type="button"
            onClick={() => setAuthTab("yggdrasil")}
            className={`flex items-center justify-center gap-1.5 rounded-lg px-3 py-2 text-xs font-medium transition ${
              authTab === "yggdrasil"
                ? "bg-sky-500/20 text-sky-300 ring-1 ring-sky-500/40"
                : "text-zinc-400 hover:text-zinc-100"
            }`}
          >
            <Globe className="h-3.5 w-3.5" />
            外置登录
          </button>
        </div>

        {/* === Tab 1: Microsoft OAuth 2.0 Device Code Flow === */}
        {authTab === "microsoft" && (
          <div className="space-y-4">
            <div className="rounded-xl border border-zinc-800 bg-zinc-950/70 p-4">
              <div className="flex items-center justify-between">
                <span className="text-xs font-medium text-zinc-300">
                  OAuth 2.0 Device Code 五步令牌交换链路
                </span>
                <button
                  type="button"
                  onClick={() => setShowAdvancedMs((v) => !v)}
                  className="text-xs text-zinc-500 hover:text-zinc-300"
                >
                  {showAdvancedMs ? "收起 Client ID 设置" : "自定义 Client ID"}
                </button>
              </div>

              {showAdvancedMs && (
                <div className="mt-3 space-y-1.5 rounded-lg border border-zinc-800 bg-zinc-900/70 p-3">
                  <label className="block text-xs text-zinc-400">
                    Azure Entra ID Application Client ID（留空使用内置默认 ID）
                  </label>
                  <input
                    value={customClientId}
                    onChange={(e) => setCustomClientId(e.target.value)}
                    placeholder={accountData?.msClientId ?? "c36a9fb6-4f2a-41ff-90bd-ae7cc92031eb"}
                    className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-1.5 font-mono text-xs text-zinc-200 outline-none focus:border-emerald-500"
                  />
                </div>
              )}

              {/* 5-step pipeline visual */}
              <ol className="mt-4 space-y-2">
                {MS_FIVE_STEPS.map((item) => {
                  const prog = msProgress[item.step];
                  const state = prog?.status ?? "idle";
                  return (
                    <li
                      key={item.step}
                      className={`flex items-start gap-3 rounded-lg border px-3 py-2 text-xs transition ${
                        state === "done"
                          ? "border-emerald-500/30 bg-emerald-500/10"
                          : state === "running"
                            ? "border-amber-500/40 bg-amber-500/10"
                            : state === "error"
                              ? "border-rose-500/40 bg-rose-500/10"
                              : "border-zinc-800/80 bg-zinc-900/40"
                      }`}
                    >
                      <div className="mt-0.5 shrink-0">
                        {state === "done" ? (
                          <CheckCircle2 className="h-4 w-4 text-emerald-400" />
                        ) : state === "running" ? (
                          <Loader2 className="h-4 w-4 animate-spin text-amber-300" />
                        ) : state === "error" ? (
                          <XCircle className="h-4 w-4 text-rose-400" />
                        ) : (
                          <span className="flex h-4 w-4 items-center justify-center rounded-full bg-zinc-800 font-mono text-[10px] text-zinc-400">
                            {item.step}
                          </span>
                        )}
                      </div>
                      <div className="min-w-0 flex-1">
                        <div className="font-medium text-zinc-100">{item.title}</div>
                        <div className="truncate text-[11px] text-zinc-400">
                          {prog?.detail ?? item.subtitle}
                        </div>
                      </div>
                    </li>
                  );
                })}
              </ol>
            </div>

            {/* Active Device Code Card */}
            {deviceSession && (
              <div className="space-y-3 rounded-xl border border-emerald-500/40 bg-emerald-950/20 p-4">
                <div className="flex items-center justify-between">
                  <span className="text-xs font-medium text-emerald-300">
                    请在浏览器输入以下设备验证码完成授权
                  </span>
                  <span className="text-[11px] text-zinc-400">
                    有效期 {Math.floor(deviceSession.expiresIn / 60)} 分钟
                  </span>
                </div>

                <div className="flex items-center justify-between gap-3 rounded-lg bg-zinc-950 px-4 py-3 ring-1 ring-emerald-500/30">
                  <span className="font-mono text-2xl font-bold tracking-[0.2em] text-white">
                    {deviceSession.userCode}
                  </span>
                  <button
                    type="button"
                    onClick={() => void copyToClipboard("ms-device-code", deviceSession.userCode)}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-1.5 text-xs text-zinc-200 hover:border-emerald-500"
                  >
                    {copiedKey === "ms-device-code" ? (
                      <>
                        <Check className="h-3.5 w-3.5 text-emerald-400" />
                        已复制
                      </>
                    ) : (
                      <>
                        <Copy className="h-3.5 w-3.5" />
                        复制代码
                      </>
                    )}
                  </button>
                </div>

                <div className="flex flex-wrap items-center gap-2">
                  <button
                    type="button"
                    onClick={() => void handleCopyAndOpenVerification(deviceSession)}
                    className="inline-flex flex-1 items-center justify-center gap-2 rounded-lg bg-emerald-500 px-4 py-2 text-xs font-semibold text-zinc-950 hover:bg-emerald-400"
                  >
                    <ExternalLink className="h-3.5 w-3.5" />
                    复制并打开 {deviceSession.verificationUri}
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleCancelMicrosoftLogin()}
                    className="rounded-lg border border-zinc-700 px-3 py-2 text-xs text-zinc-300 hover:bg-zinc-800"
                  >
                    取消登录
                  </button>
                </div>
              </div>
            )}

            {!deviceSession && (
              <button
                type="button"
                disabled={isMsAuthorizing}
                onClick={() => void handleStartMicrosoftLogin()}
                className="inline-flex w-full items-center justify-center gap-2 rounded-xl bg-emerald-500 py-2.5 text-sm font-semibold text-zinc-950 transition hover:bg-emerald-400 disabled:opacity-50"
              >
                {isMsAuthorizing ? (
                  <>
                    <Loader2 className="h-4 w-4 animate-spin" />
                    正在连接 Microsoft 认证服务...
                  </>
                ) : (
                  <>
                    <ShieldCheck className="h-4 w-4" />
                    使用 Microsoft 设备码登录正版账号
                  </>
                )}
              </button>
            )}
          </div>
        )}

        {/* === Tab 2: Offline Mode === */}
        {authTab === "offline" && (
          <form onSubmit={(e) => void handleCreateOffline(e)} className="space-y-4">
            <div className="space-y-3 rounded-xl border border-zinc-800 bg-zinc-950/70 p-4">
              <div>
                <label className="mb-1.5 block text-xs font-medium text-zinc-300">
                  离线玩家名 (Username)
                </label>
                <input
                  value={offlineUsername}
                  onChange={(e) => setOfflineUsername(e.target.value)}
                  placeholder="例如：Steve、Alex 或自定义昵称"
                  maxLength={32}
                  className="w-full rounded-lg border border-zinc-800 bg-zinc-900 px-3 py-2 text-sm text-zinc-100 outline-none focus:border-emerald-500"
                />
              </div>

              <div className="rounded-lg border border-zinc-800/80 bg-zinc-900/60 p-3">
                <div className="flex items-center justify-between text-[11px] text-zinc-400">
                  <span>确定性 UUID v3 (`UUID.nameUUIDFromBytes("OfflinePlayer:" + name)`)</span>
                  <span className="font-mono text-zinc-500">MD5 · RFC 4122</span>
                </div>
                <p className="mt-1.5 font-mono text-xs text-emerald-300">
                  {previewOfflineUuid || "输入用户名后实时计算固定 UUID..."}
                </p>
                <p className="mt-1 text-[11px] text-zinc-500">
                  Access Token 自动使用标准离线占位符 <code className="text-zinc-400">00000000000000000000000000000000</code>
                </p>
              </div>

              <label className="flex items-center gap-2 text-xs text-zinc-400">
                <input
                  type="checkbox"
                  checked={useCustomUuid}
                  onChange={(e) => setUseCustomUuid(e.target.checked)}
                  className="rounded border-zinc-700 accent-emerald-500"
                />
                高级：手动指定自定义 UUID
              </label>

              {useCustomUuid && (
                <input
                  value={offlineCustomUuid}
                  onChange={(e) => setOfflineCustomUuid(e.target.value)}
                  placeholder="xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx"
                  className="w-full rounded-lg border border-zinc-800 bg-zinc-900 px-3 py-2 font-mono text-xs text-zinc-100 outline-none focus:border-emerald-500"
                />
              )}
            </div>

            <button
              type="submit"
              disabled={isCreatingOffline}
              className="inline-flex w-full items-center justify-center gap-2 rounded-xl bg-zinc-100 py-2.5 text-sm font-semibold text-zinc-950 transition hover:bg-white disabled:opacity-50"
            >
              <Sparkles className="h-4 w-4" />
              {isCreatingOffline ? "创建中..." : "创建并激活离线账户"}
            </button>
          </form>
        )}

        {/* === Tab 3: Authlib-Injector / Yggdrasil === */}
        {authTab === "yggdrasil" && (
          <div className="space-y-4">
            {/* Injector JAR status */}
            <div className="rounded-xl border border-sky-500/25 bg-sky-950/15 p-3.5">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2 text-xs font-medium text-sky-300">
                  <Terminal className="h-4 w-4" />
                  <span>
                    authlib-injector.jar{" "}
                    {injector?.installed
                      ? `(已就绪 ${injector.version ? `v${injector.version}` : ""})`
                      : "(启动外置登录时将自动下载)"}
                  </span>
                </div>
                <button
                  type="button"
                  disabled={isDownloadingInjector}
                  onClick={() => void handleEnsureInjector(Boolean(injector?.installed))}
                  className="inline-flex items-center gap-1.5 rounded-lg border border-sky-500/40 bg-sky-500/15 px-2.5 py-1 text-xs font-medium text-sky-200 hover:bg-sky-500/25 disabled:opacity-50"
                >
                  {isDownloadingInjector ? (
                    <Loader2 className="h-3.5 w-3.5 animate-spin" />
                  ) : (
                    <Download className="h-3.5 w-3.5" />
                  )}
                  {injector?.installed ? "检查更新" : "立即下载 JAR"}
                </button>
              </div>
              <p className="mt-1.5 break-all font-mono text-[11px] text-zinc-400">
                JVM 注入参数：-javaagent:{injector?.jarPath ?? "authlib-injector.jar"}={yggApiUrl || "<API地址>"}
              </p>
            </div>

            {/* Yggdrasil Server Discovery & Login Form */}
            <form onSubmit={(e) => void handleLoginYggdrasil(e)} className="space-y-3 rounded-xl border border-zinc-800 bg-zinc-950/70 p-4">
              <div>
                <div className="mb-1.5 flex items-center justify-between">
                  <label className="text-xs font-medium text-zinc-300">
                    外置登录服务器地址（支持 ALI 自动发现）
                  </label>
                  <div className="flex gap-1.5">
                    {YGGDRASIL_PRESETS.map((preset) => (
                      <button
                        key={preset.url}
                        type="button"
                        onClick={() => void handleDiscoverServer(preset.url)}
                        className="rounded border border-zinc-800 bg-zinc-900 px-2 py-0.5 text-[11px] text-zinc-400 hover:border-sky-500/50 hover:text-sky-300"
                      >
                        {preset.label}
                      </button>
                    ))}
                  </div>
                </div>

                <div className="flex gap-2">
                  <input
                    value={yggApiUrl}
                    onChange={(e) => setYggApiUrl(e.target.value)}
                    placeholder="https://littleskin.cn/api/yggdrasil"
                    className="flex-1 rounded-lg border border-zinc-800 bg-zinc-900 px-3 py-2 text-xs text-zinc-100 outline-none focus:border-sky-500"
                  />
                  <button
                    type="button"
                    disabled={isDiscoveringServer}
                    onClick={() => void handleDiscoverServer()}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2 text-xs font-medium text-zinc-200 hover:border-sky-500 disabled:opacity-50"
                  >
                    {isDiscoveringServer ? (
                      <Loader2 className="h-3.5 w-3.5 animate-spin" />
                    ) : (
                      <Server className="h-3.5 w-3.5 text-sky-400" />
                    )}
                    探测
                  </button>
                </div>
              </div>

              {yggServerInfo && (
                <div className="rounded-lg border border-sky-500/30 bg-sky-500/10 px-3 py-2 text-xs text-sky-200">
                  <div className="font-semibold">{yggServerInfo.serverName}</div>
                  <div className="mt-0.5 text-[11px] text-sky-300/80">
                    API Root: {yggServerInfo.apiUrl} · 已预抓取 Base64 元数据（启动免二次握手）
                  </div>
                </div>
              )}

              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <div>
                  <label className="mb-1 block text-xs text-zinc-400">邮箱 / 用户名</label>
                  <input
                    value={yggUsername}
                    onChange={(e) => setYggUsername(e.target.value)}
                    placeholder="皮肤站登录邮箱"
                    className="w-full rounded-lg border border-zinc-800 bg-zinc-900 px-3 py-2 text-sm text-zinc-100 outline-none focus:border-sky-500"
                  />
                </div>
                <div>
                  <label className="mb-1 block text-xs text-zinc-400">密码</label>
                  <input
                    type="password"
                    value={yggPassword}
                    onChange={(e) => setYggPassword(e.target.value)}
                    placeholder="••••••••"
                    className="w-full rounded-lg border border-zinc-800 bg-zinc-900 px-3 py-2 text-sm text-zinc-100 outline-none focus:border-sky-500"
                  />
                </div>
              </div>

              <button
                type="submit"
                disabled={isLoggingInYgg}
                className="inline-flex w-full items-center justify-center gap-2 rounded-xl bg-sky-500 py-2.5 text-sm font-semibold text-zinc-950 transition hover:bg-sky-400 disabled:opacity-50"
              >
                {isLoggingInYgg ? (
                  <>
                    <Loader2 className="h-4 w-4 animate-spin" />
                    正在验证 Yggdrasil 账户...
                  </>
                ) : (
                  <>
                    <Globe className="h-4 w-4" />
                    登录外置皮肤站账户
                  </>
                )}
              </button>
            </form>

            {/* Multi-character selector */}
            {pendingProfiles && (
              <div className="space-y-2 rounded-xl border border-amber-500/40 bg-amber-950/20 p-4">
                <h4 className="text-xs font-semibold text-amber-300">
                  该账号在「{pendingProfiles.serverName}」下存在多个角色，请选择绑定：
                </h4>
                <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                  {pendingProfiles.profiles.map((p) => (
                    <button
                      key={p.id}
                      type="button"
                      disabled={isLoggingInYgg}
                      onClick={() => void handleBindYggProfile(p)}
                      className="flex flex-col items-start rounded-lg border border-zinc-700 bg-zinc-900/90 px-3 py-2 text-left transition hover:border-sky-400"
                    >
                      <span className="text-sm font-semibold text-white">{p.name}</span>
                      <span className="font-mono text-[11px] text-zinc-400">{p.uuid}</span>
                    </button>
                  ))}
                </div>
              </div>
            )}
          </div>
        )}
      </section>

      {/* Right: Saved Accounts List */}
      <section className="space-y-3 lg:col-span-5">
        <div className="flex items-center justify-between">
          <h3 className="flex items-center gap-2 text-base font-semibold text-white">
            <UserCheck className="h-4 w-4 text-emerald-400" />
            已保存账户 ({accounts.length})
          </h3>
        </div>

        {accounts.length === 0 ? (
          <div className="rounded-2xl border border-dashed border-zinc-800 p-8 text-center text-sm text-zinc-500">
            暂无账户，请在左侧通过微软正版、离线模式或外置皮肤站添加一个游戏身份。
          </div>
        ) : (
          <div className="space-y-3">
            {accounts.map((acc) => {
              const isActive = acc.id === activeAccountId;
              const isRefreshing = refreshingAccountId === acc.id;
              return (
                <div
                  key={acc.id}
                  className={`rounded-2xl border p-4 transition ${
                    isActive
                      ? "border-emerald-500/50 bg-emerald-950/15"
                      : "border-zinc-800 bg-zinc-900/60"
                  }`}
                >
                  <div className="flex items-start justify-between gap-3">
                    <div className="flex min-w-0 items-center gap-3">
                      <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl bg-zinc-800 font-bold text-emerald-300 ring-1 ring-zinc-700">
                        {acc.username.slice(0, 2).toUpperCase()}
                      </div>
                      <div className="min-w-0">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span className="truncate font-semibold text-white">
                            {acc.username}
                          </span>
                          <span
                            className={`rounded-md px-2 py-0.5 text-[11px] font-medium ${accountKindBadgeClass(
                              acc.kind,
                            )}`}
                          >
                            {accountKindLabel(acc.kind)}
                          </span>
                          {isActive && (
                            <span className="rounded-md bg-emerald-500 px-1.5 py-0.5 text-[10px] font-bold text-zinc-950">
                              当前使用
                            </span>
                          )}
                        </div>
                        <button
                          type="button"
                          onClick={() => void copyToClipboard(`uuid-${acc.id}`, acc.uuid)}
                          className="mt-1 inline-flex items-center gap-1 font-mono text-[11px] text-zinc-400 hover:text-zinc-200"
                          title="点击复制完整 UUID"
                        >
                          <span>{acc.uuid}</span>
                          {copiedKey === `uuid-${acc.id}` ? (
                            <Check className="h-3 w-3 text-emerald-400" />
                          ) : (
                            <Copy className="h-3 w-3 opacity-60" />
                          )}
                        </button>
                      </div>
                    </div>
                  </div>

                  {/* Credential & Auth details */}
                  <div className="mt-3 space-y-1 rounded-lg bg-zinc-950/70 px-3 py-2 text-[11px] text-zinc-400">
                    <div className="flex items-center justify-between">
                      <span>userType: <code className="text-zinc-200">{acc.userType}</code></span>
                      <span>Token: <code className="text-zinc-300">{acc.tokenPreview}</code></span>
                    </div>

                    {acc.kind === "microsoft" && (
                      <div className="flex items-center justify-between">
                        <span className="text-emerald-300">
                          {acc.hasGameOwnership ? "✓ 正版授权 (Entitlements) 已验证" : "未验证授权"}
                        </span>
                        <span className={acc.isExpired ? "text-amber-400" : "text-zinc-500"}>
                          {acc.isExpired ? "令牌已过期（启动时将自动刷新）" : "令牌有效"}
                        </span>
                      </div>
                    )}

                    {acc.kind === "authlibInjector" && acc.apiUrl && (
                      <div className="truncate text-sky-300/90">
                        皮肤站：{acc.serverName ?? acc.apiUrl}
                        {acc.hasPrefetchedMeta ? " · 已缓存 Prefetched" : ""}
                      </div>
                    )}

                    {acc.skin && (
                      <div className="truncate text-zinc-500">
                        皮肤模型：{acc.skin.variant} ·{" "}
                        <a
                          href={acc.skin.url}
                          target="_blank"
                          rel="noreferrer"
                          className="text-sky-400 hover:underline"
                        >
                          查看材质
                        </a>
                      </div>
                    )}
                  </div>

                  {/* Actions */}
                  <div className="mt-3 flex items-center justify-end gap-2">
                    {!isActive && (
                      <button
                        type="button"
                        onClick={() => void handleSelectActive(acc)}
                        className="rounded-lg bg-emerald-500/15 px-3 py-1.5 text-xs font-medium text-emerald-300 hover:bg-emerald-500/25"
                      >
                        设为当前
                      </button>
                    )}
                    {acc.canRefresh && (
                      <button
                        type="button"
                        disabled={isRefreshing}
                        onClick={() => void handleRefresh(acc)}
                        className="inline-flex items-center gap-1 rounded-lg border border-zinc-700 bg-zinc-900 px-2.5 py-1.5 text-xs text-zinc-300 hover:border-zinc-500 disabled:opacity-50"
                        title="刷新访问令牌与皮肤档案"
                      >
                        <RefreshCw
                          className={`h-3.5 w-3.5 ${isRefreshing ? "animate-spin" : ""}`}
                        />
                        刷新
                      </button>
                    )}
                    <button
                      type="button"
                      onClick={() => void handleRemove(acc)}
                      className="rounded-lg p-1.5 text-zinc-500 hover:bg-rose-500/15 hover:text-rose-400"
                      title="删除账户"
                    >
                      <Trash2 className="h-4 w-4" />
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>
    </div>
  );
}
