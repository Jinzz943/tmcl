import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  Check,
  Copy,
  Download,
  ExternalLink,
  Eye,
  EyeOff,
  Globe,
  KeyRound,
  Loader2,
  Pencil,
  RefreshCw,
  Server,
  Settings2,
  ShieldCheck,
  Sparkles,
  Trash2,
  UserCheck,
  UserPlus,
  X,
} from "lucide-react";
import { toast } from "sonner";
import { PlayerAvatar } from "@/components/accounts/PlayerAvatar";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Separator } from "@/components/ui/separator";
import { Switch } from "@/components/ui/switch";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { cn } from "@/lib/utils";
import {
  authEnsureInjector,
  authGetInjectorStatus,
  authMicrosoftCancelLogin,
  authMicrosoftCompleteLogin,
  authMicrosoftStartDeviceCode,
  authYggdrasilLogin,
  authYggdrasilProbeServer,
  authYggdrasilRemoveServer,
  authYggdrasilSelectProfile,
  listenMicrosoftLoginProgress,
  openExternalUrl,
} from "@/services/tauri";
import type {
  AccountSummary,
  AccountType,
  AuthConfig,
  AuthlibInjectorStatus,
  MicrosoftDeviceCodeStart,
  MicrosoftLoginProgressEvent,
  YggdrasilProfileOption,
  YggdrasilServerInfo,
} from "@/types/auth";

interface AccountsPageProps {
  accounts: AccountSummary[];
  activeAccountId: string | null;
  authConfig: AuthConfig;
  yggdrasilServers: YggdrasilServerInfo[];
  onRefreshAccounts: () => Promise<void>;
  onSelectAccount: (accountId: string) => Promise<void>;
  onAddOfflineAccount: (
    username: string,
    customUuid?: string | null,
  ) => Promise<void>;
  onUpdateOfflineAccount: (
    accountId: string,
    username: string,
    customUuid?: string | null,
  ) => Promise<void>;
  onRemoveAccount: (accountId: string) => Promise<void>;
  onRefreshSingleAccount: (accountId: string) => Promise<void>;
  onUpdateAuthConfig: (config: AuthConfig) => Promise<void>;
}

const PRESET_SKIN_SITES = [
  {
    label: "LittleSkin",
    url: "https://littleskin.cn/api/yggdrasil",
    hint: "littleskin.cn",
  },
];

const AZURE_PORTAL_APP_URL =
  "https://portal.azure.com/#view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade";

const ACCOUNT_TYPE_META: Record<
  AccountType,
  { label: string; badgeClass: string }
> = {
  offline: {
    label: "离线模式",
    badgeClass:
      "border-emerald-500/30 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300",
  },
  microsoft: {
    label: "微软正版",
    badgeClass:
      "border-sky-500/30 bg-sky-500/10 text-sky-700 dark:text-sky-300",
  },
  authlibInjector: {
    label: "第三方皮肤站",
    badgeClass:
      "border-violet-500/30 bg-violet-500/10 text-violet-700 dark:text-violet-300",
  },
};

function formatCountdown(seconds: number): string {
  const safe = Math.max(0, Math.floor(seconds));
  const mins = Math.floor(safe / 60);
  const secs = safe % 60;
  return `${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
}

export function AccountsPage({
  accounts,
  activeAccountId,
  authConfig,
  yggdrasilServers,
  onRefreshAccounts,
  onSelectAccount,
  onAddOfflineAccount,
  onUpdateOfflineAccount,
  onRemoveAccount,
  onRefreshSingleAccount,
  onUpdateAuthConfig,
}: AccountsPageProps) {
  // List filter & per-item action loading
  const [filterType, setFilterType] = useState<"all" | AccountType>("all");
  const [refreshingAccountId, setRefreshingAccountId] = useState<string | null>(
    null,
  );
  const [removingAccountId, setRemovingAccountId] = useState<string | null>(
    null,
  );

  // Offline form & edit dialog
  const [offlineName, setOfflineName] = useState("");
  const [showOfflineCustomUuid, setShowOfflineCustomUuid] = useState(false);
  const [offlineCustomUuid, setOfflineCustomUuid] = useState("");
  const [isAddingOffline, setIsAddingOffline] = useState(false);

  const [editingOffline, setEditingOffline] = useState<AccountSummary | null>(
    null,
  );
  const [editOfflineName, setEditOfflineName] = useState("");
  const [editOfflineUuid, setEditOfflineUuid] = useState("");
  const [isSavingEdit, setIsSavingEdit] = useState(false);

  // Microsoft login state
  const [msClientIdInput, setMsClientIdInput] = useState(
    authConfig.microsoftClientId,
  );
  const [showMsClientConfig, setShowMsClientConfig] = useState(
    !authConfig.microsoftClientId.trim(),
  );
  const [isSavingClientId, setIsSavingClientId] = useState(false);
  const [msStarting, setMsStarting] = useState(false);
  const [msFlow, setMsFlow] = useState<MicrosoftDeviceCodeStart | null>(null);
  const [msProgress, setMsProgress] =
    useState<MicrosoftLoginProgressEvent | null>(null);
  const [msRemainingSecs, setMsRemainingSecs] = useState(0);
  const [msError, setMsError] = useState<string | null>(null);
  const activeMsFlowIdRef = useRef<string | null>(null);

  // Third-party skin site (Authlib-Injector / Yggdrasil) state
  const [serverUrlInput, setServerUrlInput] = useState("");
  const [selectedServer, setSelectedServer] =
    useState<YggdrasilServerInfo | null>(yggdrasilServers[0] ?? null);
  const [isProbingServer, setIsProbingServer] = useState(false);
  const [yggUsername, setYggUsername] = useState("");
  const [yggPassword, setYggPassword] = useState("");
  const [showYggPassword, setShowYggPassword] = useState(false);
  const [isLoggingInYgg, setIsLoggingInYgg] = useState(false);
  const [yggError, setYggError] = useState<string | null>(null);

  // Multi-profile selector dialog for Yggdrasil
  const [pendingProfiles, setPendingProfiles] = useState<{
    pendingSessionId: string;
    serverName: string;
    apiRoot: string;
    profiles: YggdrasilProfileOption[];
  } | null>(null);
  const [selectingProfileId, setSelectingProfileId] = useState<string | null>(
    null,
  );

  // Authlib-Injector jar status
  const [injectorStatus, setInjectorStatus] =
    useState<AuthlibInjectorStatus | null>(null);
  const [isEnsuringInjector, setIsEnsuringInjector] = useState(false);

  useEffect(() => {
    setMsClientIdInput(authConfig.microsoftClientId);
    if (!authConfig.microsoftClientId.trim()) {
      setShowMsClientConfig(true);
    }
  }, [authConfig.microsoftClientId]);

  useEffect(() => {
    if (!selectedServer && yggdrasilServers.length > 0) {
      setSelectedServer(yggdrasilServers[0]);
      setServerUrlInput(yggdrasilServers[0].apiRoot);
    }
  }, [yggdrasilServers, selectedServer]);

  useEffect(() => {
    void authGetInjectorStatus()
      .then(setInjectorStatus)
      .catch(() => {
        // ignore in preview mode
      });
  }, []);

  // Listen to Microsoft login backend events
  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | null = null;
    void listenMicrosoftLoginProgress((evt) => {
      if (!active) return;
      if (
        activeMsFlowIdRef.current &&
        evt.flowId !== activeMsFlowIdRef.current
      ) {
        return;
      }
      setMsProgress(evt);
    }).then((fn) => {
      if (active) {
        unlisten = fn;
      } else {
        fn();
      }
    });
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  // Countdown timer for active Microsoft device code
  useEffect(() => {
    if (!msFlow || msRemainingSecs <= 0) return;
    const timer = window.setInterval(() => {
      setMsRemainingSecs((prev) => (prev > 0 ? prev - 1 : 0));
    }, 1000);
    return () => window.clearInterval(timer);
  }, [msFlow, msRemainingSecs]);

  const filteredAccounts = useMemo(() => {
    if (filterType === "all") return accounts;
    return accounts.filter((a) => a.accountType === filterType);
  }, [accounts, filterType]);

  const countsByType = useMemo(() => {
    let offline = 0;
    let microsoft = 0;
    let authlibInjector = 0;
    for (const acc of accounts) {
      if (acc.accountType === "offline") offline += 1;
      else if (acc.accountType === "microsoft") microsoft += 1;
      else if (acc.accountType === "authlibInjector") authlibInjector += 1;
    }
    return {
      all: accounts.length,
      offline,
      microsoft,
      authlibInjector,
    };
  }, [accounts]);

  async function handleCopyText(text: string, label: string) {
    try {
      await navigator.clipboard.writeText(text);
      toast.success(`已复制${label}`);
    } catch {
      toast.error("复制失败，请手动选中复制");
    }
  }

  async function handleAddOfflineSubmit(e: React.FormEvent) {
    e.preventDefault();
    const trimmed = offlineName.trim();
    if (!trimmed) return;
    setIsAddingOffline(true);
    try {
      await onAddOfflineAccount(
        trimmed,
        showOfflineCustomUuid ? offlineCustomUuid.trim() || null : null,
      );
      setOfflineName("");
      setOfflineCustomUuid("");
      setShowOfflineCustomUuid(false);
    } finally {
      setIsAddingOffline(false);
    }
  }

  function openEditOfflineDialog(account: AccountSummary) {
    setEditingOffline(account);
    setEditOfflineName(account.username);
    setEditOfflineUuid(account.customUuid ? account.uuid : "");
  }

  async function handleSaveOfflineEdit(e: React.FormEvent) {
    e.preventDefault();
    if (!editingOffline) return;
    setIsSavingEdit(true);
    try {
      await onUpdateOfflineAccount(
        editingOffline.id,
        editOfflineName.trim(),
        editOfflineUuid.trim() || null,
      );
      setEditingOffline(null);
    } finally {
      setIsSavingEdit(false);
    }
  }

  async function handleSaveMsClientId() {
    setIsSavingClientId(true);
    try {
      await onUpdateAuthConfig({
        ...authConfig,
        microsoftClientId: msClientIdInput.trim(),
      });
      if (msClientIdInput.trim()) {
        setShowMsClientConfig(false);
      }
    } finally {
      setIsSavingClientId(false);
    }
  }

  async function handleStartMicrosoftLogin() {
    const effectiveClientId = msClientIdInput.trim();
    if (!effectiveClientId) {
      setShowMsClientConfig(true);
      setMsError(
        "请先填写你的 Microsoft Entra ID (Azure) 应用程序 Client ID 并保存。",
      );
      return;
    }

    setMsError(null);
    setMsProgress(null);
    setMsStarting(true);

    try {
      const start = await authMicrosoftStartDeviceCode(effectiveClientId);
      activeMsFlowIdRef.current = start.flowId;
      setMsFlow(start);
      setMsRemainingSecs(start.expiresIn);
      setMsStarting(false);

      // 自动复制授权码方便粘贴
      try {
        await navigator.clipboard.writeText(start.userCode);
        toast.info(
          `授权码 ${start.userCode} 已复制到剪贴板，请在浏览器中粘贴完成授权`,
        );
      } catch {
        // clipboard may be unavailable
      }

      const account = await authMicrosoftCompleteLogin(start.flowId);
      await onRefreshAccounts();
      toast.success(`微软正版登录成功，当前角色：${account.username}`);
      activeMsFlowIdRef.current = null;
      setMsFlow(null);
      setMsProgress(null);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setMsError(message);
      activeMsFlowIdRef.current = null;
      setMsFlow(null);
    } finally {
      setMsStarting(false);
    }
  }

  async function handleCancelMicrosoftLogin() {
    if (!msFlow) return;
    const flowId = msFlow.flowId;
    await authMicrosoftCancelLogin(flowId);
    activeMsFlowIdRef.current = null;
    setMsFlow(null);
    setMsProgress(null);
    toast.info("已取消微软登录");
  }

  async function handleProbeYggdrasil(urlOverride?: string) {
    const raw = (urlOverride ?? serverUrlInput).trim();
    if (!raw) {
      toast.warning("请输入第三方皮肤站地址");
      return;
    }
    setYggError(null);
    setIsProbingServer(true);
    try {
      const info = await authYggdrasilProbeServer(raw);
      setSelectedServer(info);
      setServerUrlInput(info.apiRoot);
      await onRefreshAccounts();
      toast.success(`已连接皮肤站「${info.serverName}」`);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setYggError(msg);
      toast.error(msg);
    } finally {
      setIsProbingServer(false);
    }
  }

  async function handleRemoveSavedServer(apiRoot: string) {
    try {
      await authYggdrasilRemoveServer(apiRoot);
      if (selectedServer?.apiRoot === apiRoot) {
        setSelectedServer(null);
        setServerUrlInput("");
      }
      await onRefreshAccounts();
      toast.success("已移除已保存的皮肤站");
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleYggdrasilLoginSubmit(e: React.FormEvent) {
    e.preventDefault();
    const targetUrl = (selectedServer?.apiRoot || serverUrlInput).trim();
    if (!targetUrl) {
      setYggError("请先输入或选择一个第三方皮肤站地址");
      return;
    }
    if (!yggUsername.trim() || !yggPassword) {
      setYggError("请输入皮肤站账号和密码");
      return;
    }

    setYggError(null);
    setIsLoggingInYgg(true);
    try {
      const result = await authYggdrasilLogin(
        targetUrl,
        yggUsername.trim(),
        yggPassword,
      );
      if (result.status === "authenticated") {
        setYggPassword("");
        await onRefreshAccounts();
        toast.success(
          `皮肤站登录成功：${result.account.username} (${result.account.yggdrasilServerName ?? "外置登录"})`,
        );
      } else {
        setYggPassword("");
        setPendingProfiles({
          pendingSessionId: result.pendingSessionId,
          serverName: result.serverName,
          apiRoot: result.apiRoot,
          profiles: result.profiles,
        });
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setYggError(msg);
    } finally {
      setIsLoggingInYgg(false);
    }
  }

  async function handleConfirmYggdrasilProfile(profileId: string) {
    if (!pendingProfiles) return;
    setSelectingProfileId(profileId);
    try {
      const account = await authYggdrasilSelectProfile(
        pendingProfiles.pendingSessionId,
        profileId,
      );
      setPendingProfiles(null);
      await onRefreshAccounts();
      toast.success(`已绑定皮肤站角色「${account.username}」`);
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
    } finally {
      setSelectingProfileId(null);
    }
  }

  async function handleEnsureInjector(forceRefresh = false) {
    setIsEnsuringInjector(true);
    try {
      const status = await authEnsureInjector(forceRefresh);
      setInjectorStatus(status);
      toast.success(
        `authlib-injector ${status.version ? `v${status.version} ` : ""}已就绪并通过 SHA-256 校验`,
      );
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
    } finally {
      setIsEnsuringInjector(false);
    }
  }

  async function handleToggleInjectorMirror(checked: boolean) {
    await onUpdateAuthConfig({
      ...authConfig,
      authlibInjectorMirrorEnabled: checked,
    });
  }

  return (
    <div className="grid grid-cols-1 gap-6 lg:grid-cols-12">
      {/* Left: Saved Accounts List */}
      <Card className="lg:col-span-7">
        <CardHeader className="space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <CardTitle className="flex items-center gap-2 text-base">
                <UserCheck className="size-4 text-primary" />
                已登录账号 ({accounts.length})
              </CardTitle>
              <CardDescription className="mt-1">
                点击任意角色即可切换为当前启动账号；支持离线、微软正版与第三方皮肤站多账号共存。
              </CardDescription>
            </div>
          </div>

          {/* Filter Pills */}
          <div className="flex flex-wrap items-center gap-1.5">
            {(
              [
                { id: "all", label: "全部", count: countsByType.all },
                {
                  id: "microsoft",
                  label: "微软正版",
                  count: countsByType.microsoft,
                },
                {
                  id: "authlibInjector",
                  label: "皮肤站",
                  count: countsByType.authlibInjector,
                },
                {
                  id: "offline",
                  label: "离线",
                  count: countsByType.offline,
                },
              ] as const
            ).map((pill) => (
              <button
                key={pill.id}
                type="button"
                onClick={() => setFilterType(pill.id)}
                className={cn(
                  "inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-xs font-medium transition cursor-pointer",
                  filterType === pill.id
                    ? "border-primary/40 bg-primary/15 text-primary"
                    : "border-border bg-background/60 text-muted-foreground hover:bg-accent/60 hover:text-foreground",
                )}
              >
                <span>{pill.label}</span>
                <span className="font-mono text-[10px] opacity-80">
                  {pill.count}
                </span>
              </button>
            ))}
          </div>
        </CardHeader>

        <CardContent className="space-y-2.5">
          {filteredAccounts.length === 0 ? (
            <div className="flex flex-col items-center justify-center rounded-lg border border-dashed py-12 text-center">
              <ShieldCheck className="mb-2 size-8 text-muted-foreground/50" />
              <p className="text-sm font-medium">
                {accounts.length === 0
                  ? "尚未添加任何玩家账号"
                  : "当前分类下暂无账号"}
              </p>
              <p className="mt-1 text-xs text-muted-foreground">
                可在右侧面板添加离线角色、登录微软正版或接入第三方皮肤站。
              </p>
            </div>
          ) : (
            filteredAccounts.map((acc) => {
              const active = acc.id === activeAccountId;
              const typeMeta = ACCOUNT_TYPE_META[acc.accountType];
              const isRefreshingThis = refreshingAccountId === acc.id;
              const isRemovingThis = removingAccountId === acc.id;

              return (
                <div
                  key={acc.id}
                  className={cn(
                    "flex items-center justify-between gap-3 rounded-xl border p-3.5 transition",
                    active
                      ? "border-primary/50 bg-primary/5 ring-1 ring-primary/20"
                      : "bg-background/40 hover:bg-accent/40",
                  )}
                >
                  <button
                    type="button"
                    onClick={() => void onSelectAccount(acc.id)}
                    className="flex min-w-0 flex-1 items-center gap-3 text-left cursor-pointer"
                  >
                    <PlayerAvatar
                      username={acc.username}
                      accountType={acc.accountType}
                      skinUrl={acc.skinUrl}
                      size="lg"
                    />

                    <div className="min-w-0 flex-1 space-y-1">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="truncate text-sm font-semibold">
                          {acc.username}
                        </span>
                        {active && (
                          <Badge className="h-5 gap-1 px-1.5 text-[10px]">
                            <Check className="size-3" />
                            当前使用
                          </Badge>
                        )}
                        <Badge
                          variant="outline"
                          className={cn(
                            "h-5 px-1.5 text-[10px]",
                            typeMeta.badgeClass,
                          )}
                        >
                          {acc.accountType === "authlibInjector" &&
                          acc.yggdrasilServerName
                            ? `外置 · ${acc.yggdrasilServerName}`
                            : typeMeta.label}
                        </Badge>
                        {acc.needsReauth && (
                          <Badge
                            variant="destructive"
                            className="h-5 gap-1 px-1.5 text-[10px]"
                          >
                            <AlertTriangle className="size-3" />
                            需重新登录
                          </Badge>
                        )}
                      </div>

                      <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs text-muted-foreground">
                        <span className="font-mono text-[11px]">
                          {acc.uuid}
                        </span>
                        {acc.accountType === "offline" && (
                          <span>
                            · {acc.customUuid ? "自定义 UUID" : "离线 UUID v3"}
                          </span>
                        )}
                        {acc.accountType === "authlibInjector" &&
                          acc.yggdrasilLoginAccount && (
                            <span className="truncate">
                              · {acc.yggdrasilLoginAccount}
                            </span>
                          )}
                        {acc.accountType === "microsoft" && acc.xuid && (
                          <span className="font-mono text-[11px]">
                            · XUID {acc.xuid}
                          </span>
                        )}
                      </div>
                    </div>
                  </button>

                  {/* Account Row Actions */}
                  <div className="flex shrink-0 items-center gap-1">
                    <Button
                      variant="ghost"
                      size="icon-sm"
                      title="复制 UUID"
                      onClick={() => void handleCopyText(acc.uuid, "玩家 UUID")}
                    >
                      <Copy className="size-3.5 text-muted-foreground" />
                    </Button>

                    {acc.accountType === "offline" ? (
                      <Button
                        variant="ghost"
                        size="icon-sm"
                        title="编辑离线角色"
                        onClick={() => openEditOfflineDialog(acc)}
                      >
                        <Pencil className="size-3.5 text-muted-foreground" />
                      </Button>
                    ) : (
                      <Button
                        variant="ghost"
                        size="icon-sm"
                        title="刷新令牌与同步皮肤"
                        disabled={isRefreshingThis}
                        onClick={async () => {
                          setRefreshingAccountId(acc.id);
                          try {
                            await onRefreshSingleAccount(acc.id);
                          } finally {
                            setRefreshingAccountId(null);
                          }
                        }}
                      >
                        <RefreshCw
                          className={cn(
                            "size-3.5 text-muted-foreground",
                            isRefreshingThis && "animate-spin text-primary",
                          )}
                        />
                      </Button>
                    )}

                    {acc.yggdrasilHomepage && (
                      <Button
                        variant="ghost"
                        size="icon-sm"
                        title="打开皮肤站主页"
                        onClick={() =>
                          void openExternalUrl(acc.yggdrasilHomepage!)
                        }
                      >
                        <ExternalLink className="size-3.5 text-muted-foreground" />
                      </Button>
                    )}

                    <Button
                      variant="ghost"
                      size="icon-sm"
                      className="text-muted-foreground hover:bg-destructive/10 hover:text-destructive"
                      title="移除账号"
                      disabled={isRemovingThis}
                      onClick={async () => {
                        setRemovingAccountId(acc.id);
                        try {
                          await onRemoveAccount(acc.id);
                        } finally {
                          setRemovingAccountId(null);
                        }
                      }}
                    >
                      <Trash2 className="size-3.5" />
                    </Button>
                  </div>
                </div>
              );
            })
          )}
        </CardContent>
      </Card>

      {/* Right: Unified Add / Login Account Panel */}
      <Card className="lg:col-span-5">
        <CardHeader>
          <CardTitle className="flex items-center gap-2 text-base">
            <UserPlus className="size-4 text-primary" />
            添加 / 登录账号
          </CardTitle>
          <CardDescription>
            选择登录方式，将新角色添加到 TMCL 账号列表。
          </CardDescription>
        </CardHeader>

        <CardContent>
          <Tabs defaultValue="offline" className="space-y-4">
            <TabsList className="grid w-full grid-cols-3">
              <TabsTrigger value="offline" className="gap-1.5 text-xs">
                <ShieldCheck className="size-3.5" />
                离线登录
              </TabsTrigger>
              <TabsTrigger value="microsoft" className="gap-1.5 text-xs">
                <KeyRound className="size-3.5" />
                微软正版
              </TabsTrigger>
              <TabsTrigger value="yggdrasil" className="gap-1.5 text-xs">
                <Globe className="size-3.5" />
                皮肤站
              </TabsTrigger>
            </TabsList>

            {/* ================= Tab 1: Offline Login ================= */}
            <TabsContent value="offline" className="space-y-4">
              <form
                onSubmit={(e) => void handleAddOfflineSubmit(e)}
                className="space-y-4"
              >
                <div className="space-y-2">
                  <Label htmlFor="offline-username">玩家名称</Label>
                  <Input
                    id="offline-username"
                    value={offlineName}
                    onChange={(e) => setOfflineName(e.target.value)}
                    placeholder="3~16 位英文、数字或下划线，如 Steve"
                    maxLength={16}
                  />
                  <p className="text-[11px] text-muted-foreground">
                    将自动按 Minecraft 官方算法生成一致的离线 UUID v3。
                  </p>
                </div>

                <div className="flex items-center justify-between rounded-lg border bg-muted/30 px-3 py-2">
                  <div className="space-y-0.5">
                    <Label
                      htmlFor="offline-custom-uuid-toggle"
                      className="text-xs font-medium"
                    >
                      自定义 UUID（可选）
                    </Label>
                    <p className="text-[11px] text-muted-foreground">
                      需要沿用指定存档或局域网 UUID 时开启
                    </p>
                  </div>
                  <Switch
                    id="offline-custom-uuid-toggle"
                    checked={showOfflineCustomUuid}
                    onCheckedChange={setShowOfflineCustomUuid}
                  />
                </div>

                {showOfflineCustomUuid && (
                  <div className="space-y-2">
                    <Label htmlFor="offline-custom-uuid">自定义 UUID</Label>
                    <Input
                      id="offline-custom-uuid"
                      value={offlineCustomUuid}
                      onChange={(e) => setOfflineCustomUuid(e.target.value)}
                      placeholder="例如 5627dd98-e6be-3c21-b8a8-e92344183641"
                      className="font-mono text-xs"
                    />
                  </div>
                )}

                <Button
                  type="submit"
                  className="w-full"
                  disabled={!offlineName.trim() || isAddingOffline}
                >
                  {isAddingOffline ? (
                    <Loader2 className="size-4 animate-spin" />
                  ) : (
                    <UserPlus className="size-4" />
                  )}
                  添加并切换到该离线角色
                </Button>
              </form>
            </TabsContent>

            {/* ================= Tab 2: Microsoft OAuth 2.0 ================= */}
            <TabsContent value="microsoft" className="space-y-4">
              {/* Azure Client ID Config Box */}
              <div className="rounded-lg border bg-muted/30 p-3 space-y-2.5">
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-2 text-xs font-medium">
                    <Settings2 className="size-3.5 text-sky-500" />
                    <span>Azure App Client ID</span>
                    {authConfig.microsoftClientId ? (
                      <Badge
                        variant="outline"
                        className="h-4.5 border-emerald-500/30 bg-emerald-500/10 px-1.5 text-[10px] text-emerald-600 dark:text-emerald-400"
                      >
                        已配置
                      </Badge>
                    ) : (
                      <Badge
                        variant="outline"
                        className="h-4.5 border-amber-500/30 bg-amber-500/10 px-1.5 text-[10px] text-amber-600 dark:text-amber-400"
                      >
                        待配置
                      </Badge>
                    )}
                  </div>
                  <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    className="h-6 px-2 text-xs"
                    onClick={() => setShowMsClientConfig((prev) => !prev)}
                  >
                    {showMsClientConfig ? "收起" : "修改"}
                  </Button>
                </div>

                {showMsClientConfig && (
                  <div className="space-y-2 pt-1">
                    <div className="flex gap-2">
                      <Input
                        value={msClientIdInput}
                        onChange={(e) => setMsClientIdInput(e.target.value)}
                        placeholder="输入 Microsoft Entra 应用程序 (客户端) ID"
                        className="font-mono text-xs"
                      />
                      <Button
                        type="button"
                        size="sm"
                        variant="secondary"
                        disabled={isSavingClientId}
                        onClick={() => void handleSaveMsClientId()}
                      >
                        {isSavingClientId ? (
                          <Loader2 className="size-3.5 animate-spin" />
                        ) : (
                          "保存"
                        )}
                      </Button>
                    </div>
                    <p className="text-[11px] leading-relaxed text-muted-foreground">
                      在 Azure 门户创建支持「个人 Microsoft
                      账户」的应用并在「身份验证」中开启「允许公共客户端流」，即可复制
                      Client ID 填入此处。
                    </p>
                    <Button
                      type="button"
                      variant="link"
                      size="sm"
                      className="h-auto p-0 text-xs"
                      onClick={() => void openExternalUrl(AZURE_PORTAL_APP_URL)}
                    >
                      前往 Azure 应用注册页面
                      <ExternalLink className="size-3" />
                    </Button>
                  </div>
                )}
              </div>

              {msError && (
                <Alert variant="destructive">
                  <AlertTriangle className="size-4" />
                  <AlertTitle>微软登录失败</AlertTitle>
                  <AlertDescription className="text-xs">
                    {msError}
                  </AlertDescription>
                </Alert>
              )}

              {!msFlow ? (
                <div className="space-y-3">
                  <div className="rounded-lg border border-dashed p-3.5 text-xs text-muted-foreground space-y-1.5">
                    <p className="font-medium text-foreground">
                      OAuth 2.0 Device Code 安全流程
                    </p>
                    <p>
                      无需在启动器内输入微软密码。点击下方按钮获取一次性 8
                      位授权码，在系统浏览器完成官方登录，TMCL 将自动完成 Xbox
                      Live、XSTS 与正版 Minecraft 档案同步。
                    </p>
                  </div>

                  <Button
                    type="button"
                    className="w-full bg-sky-600 text-white hover:bg-sky-700"
                    disabled={msStarting}
                    onClick={() => void handleStartMicrosoftLogin()}
                  >
                    {msStarting ? (
                      <Loader2 className="size-4 animate-spin" />
                    ) : (
                      <KeyRound className="size-4" />
                    )}
                    {msStarting
                      ? "正在请求设备授权码..."
                      : "开始 Microsoft 正版登录"}
                  </Button>
                </div>
              ) : (
                <div className="space-y-3 rounded-xl border border-sky-500/30 bg-sky-500/5 p-4">
                  <div className="flex items-center justify-between text-xs">
                    <span className="font-medium text-sky-600 dark:text-sky-400">
                      第 1 步：复制下方授权码并在浏览器登录
                    </span>
                    <Badge variant="outline" className="font-mono text-[11px]">
                      剩余 {formatCountdown(msRemainingSecs)}
                    </Badge>
                  </div>

                  <div className="flex items-center justify-between gap-2 rounded-lg border bg-background px-3 py-2.5">
                    <code className="font-mono text-xl font-bold tracking-widest text-foreground">
                      {msFlow.userCode}
                    </code>
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      onClick={() =>
                        void handleCopyText(msFlow.userCode, "微软设备授权码")
                      }
                    >
                      <Copy className="size-3.5" />
                      复制
                    </Button>
                  </div>

                  <div className="flex gap-2">
                    <Button
                      type="button"
                      className="flex-1 bg-sky-600 text-white hover:bg-sky-700"
                      onClick={() =>
                        void openExternalUrl(msFlow.verificationUri)
                      }
                    >
                      <ExternalLink className="size-4" />
                      打开微软授权页面
                    </Button>
                    <Button
                      type="button"
                      variant="outline"
                      onClick={() => void handleCancelMicrosoftLogin()}
                    >
                      取消
                    </Button>
                  </div>

                  <div className="flex items-center gap-2 rounded-md bg-background/80 px-2.5 py-2 text-xs text-muted-foreground">
                    <Loader2 className="size-3.5 shrink-0 animate-spin text-sky-500" />
                    <span>
                      {msProgress?.message ??
                        "正在等待你在浏览器中输入授权码并确认..."}
                    </span>
                  </div>
                </div>
              )}
            </TabsContent>

            {/* ================= Tab 3: Third-Party Skin Site ================= */}
            <TabsContent value="yggdrasil" className="space-y-4">
              {/* Server Discovery & Presets */}
              <div className="space-y-2.5">
                <div className="flex items-center justify-between">
                  <Label htmlFor="ygg-server-url">皮肤站服务器地址</Label>
                  <div className="flex items-center gap-1">
                    {PRESET_SKIN_SITES.map((preset) => (
                      <button
                        key={preset.url}
                        type="button"
                        onClick={() => {
                          setServerUrlInput(preset.url);
                          void handleProbeYggdrasil(preset.url);
                        }}
                        className="inline-flex items-center gap-1 rounded-full border border-violet-500/30 bg-violet-500/10 px-2 py-0.5 text-[11px] font-medium text-violet-600 transition hover:bg-violet-500/20 dark:text-violet-300 cursor-pointer"
                      >
                        <Sparkles className="size-2.5" />
                        {preset.label}
                      </button>
                    ))}
                  </div>
                </div>

                <div className="flex gap-2">
                  <Input
                    id="ygg-server-url"
                    value={serverUrlInput}
                    onChange={(e) => setServerUrlInput(e.target.value)}
                    placeholder="输入域名或 API 地址，如 littleskin.cn"
                    className="text-xs"
                  />
                  <Button
                    type="button"
                    variant="secondary"
                    disabled={isProbingServer || !serverUrlInput.trim()}
                    onClick={() => void handleProbeYggdrasil()}
                  >
                    {isProbingServer ? (
                      <Loader2 className="size-3.5 animate-spin" />
                    ) : (
                      <Server className="size-3.5" />
                    )}
                    探测
                  </Button>
                </div>

                {/* Saved Skin Sites */}
                {yggdrasilServers.length > 0 && (
                  <div className="flex flex-wrap gap-1.5">
                    {yggdrasilServers.map((srv) => {
                      const isCurrent = selectedServer?.apiRoot === srv.apiRoot;
                      return (
                        <div
                          key={srv.apiRoot}
                          className={cn(
                            "inline-flex items-center gap-1 rounded-md border px-2 py-1 text-[11px] transition",
                            isCurrent
                              ? "border-violet-500/40 bg-violet-500/15 text-violet-700 dark:text-violet-300"
                              : "bg-muted/40 text-muted-foreground hover:text-foreground",
                          )}
                        >
                          <button
                            type="button"
                            onClick={() => {
                              setSelectedServer(srv);
                              setServerUrlInput(srv.apiRoot);
                              setYggError(null);
                            }}
                            className="cursor-pointer font-medium"
                          >
                            {srv.serverName}
                          </button>
                          <button
                            type="button"
                            aria-label={`移除皮肤站 ${srv.serverName}`}
                            onClick={() =>
                              void handleRemoveSavedServer(srv.apiRoot)
                            }
                            className="ml-0.5 rounded p-0.5 opacity-60 hover:bg-destructive/15 hover:text-destructive hover:opacity-100 cursor-pointer"
                          >
                            <X className="size-2.5" />
                          </button>
                        </div>
                      );
                    })}
                  </div>
                )}

                {selectedServer && (
                  <div className="rounded-lg border border-violet-500/25 bg-violet-500/5 p-2.5 text-xs space-y-1">
                    <div className="flex items-center justify-between gap-2">
                      <span className="font-semibold text-foreground">
                        {selectedServer.serverName}
                      </span>
                      <div className="flex items-center gap-2">
                        {selectedServer.homepage && (
                          <button
                            type="button"
                            onClick={() =>
                              void openExternalUrl(selectedServer.homepage!)
                            }
                            className="inline-flex items-center gap-0.5 text-[11px] text-violet-600 hover:underline dark:text-violet-400 cursor-pointer"
                          >
                            官网
                            <ExternalLink className="size-2.5" />
                          </button>
                        )}
                        {selectedServer.register && (
                          <button
                            type="button"
                            onClick={() =>
                              void openExternalUrl(selectedServer.register!)
                            }
                            className="inline-flex items-center gap-0.5 text-[11px] text-violet-600 hover:underline dark:text-violet-400 cursor-pointer"
                          >
                            注册账号
                            <ExternalLink className="size-2.5" />
                          </button>
                        )}
                      </div>
                    </div>
                    <p className="truncate font-mono text-[10px] text-muted-foreground">
                      {selectedServer.apiRoot}
                    </p>
                  </div>
                )}
              </div>

              {yggError && (
                <Alert variant="destructive">
                  <AlertTriangle className="size-4" />
                  <AlertTitle>皮肤站登录失败</AlertTitle>
                  <AlertDescription className="text-xs">
                    {yggError}
                  </AlertDescription>
                </Alert>
              )}

              {/* Credentials Form */}
              <form
                onSubmit={(e) => void handleYggdrasilLoginSubmit(e)}
                className="space-y-3"
              >
                <div className="space-y-1.5">
                  <Label htmlFor="ygg-username">
                    {selectedServer?.nonEmailLogin
                      ? "邮箱或用户名"
                      : "皮肤站邮箱"}
                  </Label>
                  <Input
                    id="ygg-username"
                    value={yggUsername}
                    onChange={(e) => setYggUsername(e.target.value)}
                    placeholder={
                      selectedServer?.nonEmailLogin
                        ? "输入皮肤站注册邮箱或角色名"
                        : "输入皮肤站注册邮箱"
                    }
                    autoComplete="username"
                  />
                </div>

                <div className="space-y-1.5">
                  <Label htmlFor="ygg-password">密码</Label>
                  <div className="relative">
                    <Input
                      id="ygg-password"
                      type={showYggPassword ? "text" : "password"}
                      value={yggPassword}
                      onChange={(e) => setYggPassword(e.target.value)}
                      placeholder="输入皮肤站登录密码（仅用于换取令牌，不落盘明文）"
                      autoComplete="current-password"
                      className="pr-9"
                    />
                    <button
                      type="button"
                      onClick={() => setShowYggPassword((prev) => !prev)}
                      className="absolute top-1/2 right-2.5 -translate-y-1/2 text-muted-foreground hover:text-foreground cursor-pointer"
                      aria-label={showYggPassword ? "隐藏密码" : "显示密码"}
                    >
                      {showYggPassword ? (
                        <EyeOff className="size-4" />
                      ) : (
                        <Eye className="size-4" />
                      )}
                    </button>
                  </div>
                </div>

                <Button
                  type="submit"
                  className="w-full bg-violet-600 text-white hover:bg-violet-700"
                  disabled={
                    isLoggingInYgg ||
                    !(selectedServer?.apiRoot || serverUrlInput.trim()) ||
                    !yggUsername.trim() ||
                    !yggPassword
                  }
                >
                  {isLoggingInYgg ? (
                    <Loader2 className="size-4 animate-spin" />
                  ) : (
                    <Globe className="size-4" />
                  )}
                  {isLoggingInYgg
                    ? "正在验证皮肤站凭据..."
                    : "登录第三方皮肤站"}
                </Button>
              </form>

              <Separator />

              {/* Authlib-Injector Component Status */}
              <div className="space-y-2.5 rounded-lg border bg-muted/30 p-3">
                <div className="flex items-center justify-between gap-2">
                  <div className="space-y-0.5">
                    <p className="text-xs font-medium">
                      authlib-injector 外置注入组件
                    </p>
                    <p className="text-[11px] text-muted-foreground">
                      {injectorStatus?.installed && injectorStatus.verified
                        ? `已缓存 v${injectorStatus.version ?? "latest"}（SHA-256 已校验）`
                        : "尚未缓存，启动外置账号时将自动下载并校验"}
                    </p>
                  </div>
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    className="h-7 text-xs"
                    disabled={isEnsuringInjector}
                    onClick={() => void handleEnsureInjector(false)}
                  >
                    {isEnsuringInjector ? (
                      <Loader2 className="size-3 animate-spin" />
                    ) : (
                      <Download className="size-3" />
                    )}
                    {injectorStatus?.installed ? "校验/更新" : "预下载"}
                  </Button>
                </div>

                <div className="flex items-center justify-between pt-1">
                  <Label
                    htmlFor="injector-mirror-toggle"
                    className="text-[11px] text-muted-foreground"
                  >
                    优先使用 BMCLAPI 国内镜像下载 authlib-injector
                  </Label>
                  <Switch
                    id="injector-mirror-toggle"
                    checked={authConfig.authlibInjectorMirrorEnabled}
                    onCheckedChange={(checked) =>
                      void handleToggleInjectorMirror(checked)
                    }
                  />
                </div>
              </div>
            </TabsContent>
          </Tabs>
        </CardContent>
      </Card>

      {/* Edit Offline Account Dialog */}
      <Dialog
        open={Boolean(editingOffline)}
        onOpenChange={(open) => {
          if (!open) setEditingOffline(null);
        }}
      >
        <DialogContent className="sm:max-w-[420px]">
          <DialogHeader>
            <DialogTitle>编辑离线角色</DialogTitle>
            <DialogDescription>
              修改离线模式玩家名或自定义 UUID（留空则按玩家名自动计算标准离线
              UUID v3）。
            </DialogDescription>
          </DialogHeader>

          <form
            onSubmit={(e) => void handleSaveOfflineEdit(e)}
            className="space-y-4"
          >
            <div className="space-y-2">
              <Label htmlFor="edit-offline-name">玩家名称</Label>
              <Input
                id="edit-offline-name"
                value={editOfflineName}
                onChange={(e) => setEditOfflineName(e.target.value)}
                maxLength={16}
              />
            </div>

            <div className="space-y-2">
              <Label htmlFor="edit-offline-uuid">自定义 UUID（可选）</Label>
              <Input
                id="edit-offline-uuid"
                value={editOfflineUuid}
                onChange={(e) => setEditOfflineUuid(e.target.value)}
                placeholder="留空自动生成标准离线 UUID"
                className="font-mono text-xs"
              />
            </div>

            <DialogFooter>
              <Button
                type="button"
                variant="outline"
                onClick={() => setEditingOffline(null)}
              >
                取消
              </Button>
              <Button
                type="submit"
                disabled={!editOfflineName.trim() || isSavingEdit}
              >
                {isSavingEdit && <Loader2 className="size-4 animate-spin" />}
                保存修改
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      {/* Yggdrasil Multi-Profile Picker Dialog */}
      <Dialog
        open={Boolean(pendingProfiles)}
        onOpenChange={(open) => {
          if (!open) setPendingProfiles(null);
        }}
      >
        <DialogContent className="sm:max-w-[440px]">
          <DialogHeader>
            <DialogTitle>选择要登录的游戏角色</DialogTitle>
            <DialogDescription>
              你在「{pendingProfiles?.serverName}
              」账号下拥有多个游戏角色，请选择本次要绑定的角色。
            </DialogDescription>
          </DialogHeader>

          <div className="space-y-2">
            {(pendingProfiles?.profiles ?? []).map((profile) => {
              const busy = selectingProfileId === profile.id;
              return (
                <button
                  key={profile.id}
                  type="button"
                  disabled={Boolean(selectingProfileId)}
                  onClick={() => void handleConfirmYggdrasilProfile(profile.id)}
                  className="flex w-full items-center justify-between gap-3 rounded-lg border p-3 text-left transition hover:border-violet-500/40 hover:bg-violet-500/5 cursor-pointer disabled:opacity-60"
                >
                  <div className="flex items-center gap-3">
                    <PlayerAvatar
                      username={profile.name}
                      accountType="authlibInjector"
                      skinUrl={profile.skinUrl}
                      size="md"
                    />
                    <div>
                      <p className="text-sm font-semibold">{profile.name}</p>
                      <p className="font-mono text-[11px] text-muted-foreground">
                        {profile.id}
                      </p>
                    </div>
                  </div>
                  {busy ? (
                    <Loader2 className="size-4 animate-spin text-violet-500" />
                  ) : (
                    <Badge variant="outline">选择</Badge>
                  )}
                </button>
              );
            })}
          </div>

          <DialogFooter>
            <Button
              type="button"
              variant="outline"
              onClick={() => setPendingProfiles(null)}
            >
              取消
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}
