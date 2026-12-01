import { useCallback, useEffect, useMemo, useState } from "react";
import { toast } from "sonner";
import { CreateInstanceDialog } from "@/components/instances/CreateInstanceDialog";
import { AppLayout } from "@/components/layout/AppLayout";
import { Toaster } from "@/components/ui/sonner";
import { TooltipProvider } from "@/components/ui/tooltip";
import type { NavRouteId } from "@/constants/launcher";
import { AccountsPage } from "@/pages/AccountsPage";
import { DownloadsPage } from "@/pages/DownloadsPage";
import { HomePage } from "@/pages/HomePage";
import { InstancesPage } from "@/pages/InstancesPage";
import { ModsPage } from "@/pages/ModsPage";
import { SettingsPage } from "@/pages/SettingsPage";
import {
  authAddOfflineAccount,
  authGetSnapshot,
  authRefreshAccount,
  authRemoveAccount,
  authSetActiveAccount,
  authUpdateConfig,
  authUpdateOfflineAccount,
  createInstance,
  deleteInstance,
  detectJavaRuntimes,
  fetchMinecraftVersions,
  getLauncherInfo,
  getModrinthProject,
  isTauriRuntime,
  launchInstance,
  listInstances,
  listenPlaytimeUpdated,
} from "@/services/tauri";
import type { AccountsSnapshot, AuthConfig } from "@/types/auth";
import type {
  CreateInstanceRequest,
  InstanceProfile,
  JavaRuntimeInfo,
  LauncherInfo,
  MinecraftVersionManifest,
  ModrinthProjectSummary,
} from "@/types/launcher";

const THEME_STORAGE_KEY = "tmcl_theme";
const MEMORY_STORAGE_KEY = "tmcl_default_memory_mb";

const EMPTY_ACCOUNTS_SNAPSHOT: AccountsSnapshot = {
  accounts: [],
  activeAccountId: null,
  authConfig: {
    microsoftClientId: "",
    authlibInjectorMirrorEnabled: false,
  },
  yggdrasilServers: [],
};

function loadStoredTheme(): "dark" | "light" {
  try {
    const stored = localStorage.getItem(THEME_STORAGE_KEY);
    if (stored === "light" || stored === "dark") {
      return stored;
    }
  } catch {
    // ignore storage errors
  }
  return "dark";
}

function loadStoredMemory(): number {
  try {
    const raw = localStorage.getItem(MEMORY_STORAGE_KEY);
    const parsed = raw ? Number(raw) : NaN;
    if (!Number.isNaN(parsed) && parsed >= 1024 && parsed <= 16384) {
      return parsed;
    }
  } catch {
    // ignore storage errors
  }
  return 4096;
}

export default function App() {
  const [activeRoute, setActiveRoute] = useState<NavRouteId>("home");
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const [theme, setTheme] = useState<"dark" | "light">(loadStoredTheme);
  const [defaultMemoryMb, setDefaultMemoryMb] =
    useState<number>(loadStoredMemory);

  // Unified accounts state (backed by Rust AuthManager)
  const [accountsSnapshot, setAccountsSnapshot] = useState<AccountsSnapshot>(
    EMPTY_ACCOUNTS_SNAPSHOT,
  );

  // Backend launcher data
  const [launcherInfo, setLauncherInfo] = useState<LauncherInfo | null>(null);
  const [instances, setInstances] = useState<InstanceProfile[]>([]);
  const [selectedId, setSelectedId] = useState<string>("");
  const [manifest, setManifest] = useState<MinecraftVersionManifest | null>(
    null,
  );
  const [javaRuntimes, setJavaRuntimes] = useState<JavaRuntimeInfo[]>([]);

  // Interactive loading states
  const [isRefreshing, setIsRefreshing] = useState(false);
  const [isLaunching, setIsLaunching] = useState(false);
  const [isCreating, setIsCreating] = useState(false);
  const [totalPlaytimeSeconds, setTotalPlaytimeSeconds] = useState(0);
  const [sessionElapsedSeconds, setSessionElapsedSeconds] = useState(0);

  // Create instance dialog state
  const [createDialogOpen, setCreateDialogOpen] = useState(false);
  const [createPresetVersion, setCreatePresetVersion] = useState<string | null>(
    null,
  );

  // Modrinth state
  const [modResult, setModResult] = useState<ModrinthProjectSummary | null>(
    null,
  );
  const [isQueryingMod, setIsQueryingMod] = useState(false);

  const activeAccount = useMemo(() => {
    const { accounts, activeAccountId } = accountsSnapshot;
    return (
      accounts.find((a) => a.id === activeAccountId) ?? accounts[0] ?? null
    );
  }, [accountsSnapshot]);

  const selectedInstance = useMemo(
    () =>
      instances.find((item) => item.id === selectedId) ?? instances[0] ?? null,
    [instances, selectedId],
  );

  const releaseVersions = useMemo(
    () =>
      (manifest?.versions ?? [])
        .filter((v) => v.type === "release")
        .slice(0, 40),
    [manifest],
  );

  // Sync dark class on <html>
  useEffect(() => {
    const root = document.documentElement;
    root.classList.toggle("dark", theme === "dark");
    try {
      localStorage.setItem(THEME_STORAGE_KEY, theme);
    } catch {
      // ignore
    }
  }, [theme]);

  useEffect(() => {
    try {
      localStorage.setItem(MEMORY_STORAGE_KEY, String(defaultMemoryMb));
    } catch {
      // ignore
    }
  }, [defaultMemoryMb]);

  const refreshAccounts = useCallback(async () => {
    const snapshot = await authGetSnapshot();
    setAccountsSnapshot(snapshot);
  }, []);

  const refreshAll = useCallback(async (showToast = false) => {
    setIsRefreshing(true);
    try {
      const [info, instList, javas, accSnap] = await Promise.all([
        getLauncherInfo(),
        listInstances(),
        detectJavaRuntimes(),
        authGetSnapshot(),
      ]);
      setLauncherInfo(info);
      setTotalPlaytimeSeconds(info.totalPlaytimeSeconds ?? 0);
      setInstances(instList);
      setJavaRuntimes(javas);
      setAccountsSnapshot(accSnap);
      if (instList.length > 0) {
        setSelectedId((prev) =>
          instList.some((i) => i.id === prev) ? prev : instList[0].id,
        );
      }

      const verManifest = await fetchMinecraftVersions();
      setManifest(verManifest);

      if (showToast) {
        toast.success("已同步最新启动器状态、账号与版本清单");
      }
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
    } finally {
      setIsRefreshing(false);
    }
  }, []);

  useEffect(() => {
    void refreshAll(false);
  }, [refreshAll]);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | null = null;
    void listenPlaytimeUpdated((nextTotal) => {
      if (active) {
        setTotalPlaytimeSeconds(nextTotal);
      }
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

  useEffect(() => {
    if (!isLaunching) {
      setSessionElapsedSeconds(0);
      return;
    }
    const timer = window.setInterval(() => {
      setSessionElapsedSeconds((prev) => prev + 1);
    }, 1000);
    return () => window.clearInterval(timer);
  }, [isLaunching]);

  async function handleCreateInstance(request: CreateInstanceRequest) {
    setIsCreating(true);
    try {
      const created = await createInstance(request);
      setInstances((prev) => [...prev, created]);
      setSelectedId(created.id);
      toast.success(
        `已创建实例「${created.name}」(${created.minecraftVersion})`,
      );
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
      throw err;
    } finally {
      setIsCreating(false);
    }
  }

  async function handleDeleteInstance(id: string) {
    try {
      await deleteInstance(id);
      setInstances((prev) => {
        const next = prev.filter((item) => item.id !== id);
        if (selectedId === id) {
          setSelectedId(next[0]?.id ?? "");
        }
        return next;
      });
      toast.success("已删除实例");
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleLaunch(targetId?: string) {
    const target =
      (targetId
        ? instances.find((item) => item.id === targetId)
        : selectedInstance) ?? null;

    if (!target) {
      toast.warning("请先创建一个游戏实例");
      return;
    }

    if (!activeAccount) {
      toast.warning("请先在「账号管理」中添加或登录一个玩家账号");
      setActiveRoute("accounts");
      return;
    }

    setSelectedId(target.id);
    setIsLaunching(true);
    const loadingToast = toast.loading(
      `正在校验「${activeAccount.username}」身份并启动「${target.name}」...`,
    );

    try {
      const message = await launchInstance(
        target.id,
        activeAccount.id,
        activeAccount.username,
      );
      toast.success(message, { id: loadingToast });
      void refreshAccounts();
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err), {
        id: loadingToast,
      });
      void refreshAccounts();
    } finally {
      setIsLaunching(false);
    }
  }

  async function handleLookupModrinth(slug: string) {
    setIsQueryingMod(true);
    try {
      const result = await getModrinthProject(slug);
      setModResult(result);
    } catch (err) {
      setModResult(null);
      toast.error(err instanceof Error ? err.message : String(err));
    } finally {
      setIsQueryingMod(false);
    }
  }

  function handleOpenCreateDialog(presetVersion?: string) {
    setCreatePresetVersion(presetVersion ?? null);
    setCreateDialogOpen(true);
  }

  async function handleSelectAccount(accountId: string) {
    try {
      const next = await authSetActiveAccount(accountId);
      setAccountsSnapshot(next);
      const picked = next.accounts.find((a) => a.id === accountId);
      if (picked) {
        toast.success(`当前账号已切换为「${picked.username}」`);
      }
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleAddOfflineAccount(
    username: string,
    customUuid?: string | null,
  ) {
    try {
      const added = await authAddOfflineAccount(username, customUuid);
      await refreshAccounts();
      toast.success(`已添加并切换到离线角色「${added.username}」`);
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
      throw err;
    }
  }

  async function handleUpdateOfflineAccount(
    accountId: string,
    username: string,
    customUuid?: string | null,
  ) {
    try {
      const updated = await authUpdateOfflineAccount(
        accountId,
        username,
        customUuid,
      );
      await refreshAccounts();
      toast.success(`已更新离线角色「${updated.username}」`);
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
      throw err;
    }
  }

  async function handleRemoveAccount(accountId: string) {
    try {
      const target = accountsSnapshot.accounts.find((a) => a.id === accountId);
      const next = await authRemoveAccount(accountId);
      setAccountsSnapshot(next);
      toast.success(`已移除账号「${target?.username ?? accountId}」`);
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleRefreshSingleAccount(accountId: string) {
    try {
      const refreshed = await authRefreshAccount(accountId);
      await refreshAccounts();
      toast.success(`已刷新「${refreshed.username}」的登录令牌与皮肤`);
    } catch (err) {
      await refreshAccounts();
      toast.error(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleUpdateAuthConfig(config: AuthConfig) {
    try {
      const saved = await authUpdateConfig(config);
      setAccountsSnapshot((prev) => ({
        ...prev,
        authConfig: saved,
      }));
      toast.success("已保存认证配置");
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
    }
  }

  const dialogDefaultVersion =
    createPresetVersion ?? manifest?.latestRelease ?? "1.21.4";

  const dialogVersions = useMemo(() => {
    if (
      createPresetVersion &&
      !releaseVersions.some((v) => v.id === createPresetVersion)
    ) {
      const matched = manifest?.versions.find(
        (v) => v.id === createPresetVersion,
      );
      if (matched) {
        return [matched, ...releaseVersions];
      }
    }
    return releaseVersions;
  }, [createPresetVersion, manifest, releaseVersions]);

  return (
    <TooltipProvider delayDuration={200}>
      <AppLayout
        activeRoute={activeRoute}
        onSelectRoute={setActiveRoute}
        sidebarCollapsed={sidebarCollapsed}
        onToggleSidebar={() => setSidebarCollapsed((prev) => !prev)}
        theme={theme}
        onToggleTheme={() =>
          setTheme((prev) => (prev === "dark" ? "light" : "dark"))
        }
        activeAccount={activeAccount}
        instancesCount={instances.length}
        selectedInstance={selectedInstance}
        manifest={manifest}
        version={launcherInfo?.version ?? "0.1.0"}
        totalPlaytimeSeconds={totalPlaytimeSeconds + sessionElapsedSeconds}
        isDesktopRuntime={isTauriRuntime()}
        isRefreshing={isRefreshing}
        isLaunching={isLaunching}
        onRefresh={() => void refreshAll(true)}
        onLaunch={() => void handleLaunch()}
        onOpenCreateInstance={() => handleOpenCreateDialog()}
      >
        {activeRoute === "home" && (
          <HomePage
            instances={instances}
            selectedInstance={selectedInstance}
            onSelectInstance={setSelectedId}
            manifest={manifest}
            javaRuntimes={javaRuntimes}
            launcherInfo={launcherInfo}
            activeAccount={activeAccount}
            isLaunching={isLaunching}
            onLaunch={() => void handleLaunch()}
            onOpenCreateInstance={() => handleOpenCreateDialog()}
            onNavigate={setActiveRoute}
          />
        )}

        {activeRoute === "instances" && (
          <InstancesPage
            instances={instances}
            selectedId={selectedInstance?.id ?? ""}
            isLaunching={isLaunching}
            onSelectInstance={(id) => {
              setSelectedId(id);
              toast.success("已更新默认启动实例");
            }}
            onSelectAndPlay={(id) => void handleLaunch(id)}
            onDeleteInstance={handleDeleteInstance}
            onOpenCreateInstance={() => handleOpenCreateDialog()}
          />
        )}

        {activeRoute === "mods" && (
          <ModsPage
            modResult={modResult}
            isQuerying={isQueryingMod}
            onLookupModrinth={handleLookupModrinth}
          />
        )}

        {activeRoute === "downloads" && (
          <DownloadsPage
            manifest={manifest}
            onCreateWithVersion={(versionId) =>
              handleOpenCreateDialog(versionId)
            }
          />
        )}

        {activeRoute === "accounts" && (
          <AccountsPage
            accounts={accountsSnapshot.accounts}
            activeAccountId={accountsSnapshot.activeAccountId}
            authConfig={accountsSnapshot.authConfig}
            yggdrasilServers={accountsSnapshot.yggdrasilServers}
            onRefreshAccounts={refreshAccounts}
            onSelectAccount={handleSelectAccount}
            onAddOfflineAccount={handleAddOfflineAccount}
            onUpdateOfflineAccount={handleUpdateOfflineAccount}
            onRemoveAccount={handleRemoveAccount}
            onRefreshSingleAccount={handleRefreshSingleAccount}
            onUpdateAuthConfig={handleUpdateAuthConfig}
          />
        )}

        {activeRoute === "settings" && (
          <SettingsPage
            launcherInfo={launcherInfo}
            javaRuntimes={javaRuntimes}
            theme={theme}
            sidebarCollapsed={sidebarCollapsed}
            defaultMemoryMb={defaultMemoryMb}
            isRefreshing={isRefreshing}
            onToggleTheme={() =>
              setTheme((prev) => (prev === "dark" ? "light" : "dark"))
            }
            onToggleSidebar={() => setSidebarCollapsed((prev) => !prev)}
            onChangeDefaultMemory={setDefaultMemoryMb}
            onRefresh={() => void refreshAll(true)}
          />
        )}
      </AppLayout>

      <CreateInstanceDialog
        open={createDialogOpen}
        onOpenChange={setCreateDialogOpen}
        versions={dialogVersions}
        defaultVersion={dialogDefaultVersion}
        defaultMemoryMb={defaultMemoryMb}
        isSubmitting={isCreating}
        onSubmit={handleCreateInstance}
      />

      <Toaster theme={theme} position="bottom-right" richColors />
    </TooltipProvider>
  );
}
