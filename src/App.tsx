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
  createInstance,
  deleteInstance,
  detectJavaRuntimes,
  fetchMinecraftVersions,
  getLauncherInfo,
  getModrinthProject,
  isTauriRuntime,
  launchInstance,
  listInstances,
} from "@/services/tauri";
import type {
  CreateInstanceRequest,
  InstanceProfile,
  JavaRuntimeInfo,
  LauncherInfo,
  MinecraftVersionManifest,
  ModrinthProjectSummary,
} from "@/types/launcher";

const ACCOUNTS_STORAGE_KEY = "tmcl_offline_accounts";
const ACTIVE_PLAYER_KEY = "tmcl_active_player";
const THEME_STORAGE_KEY = "tmcl_theme";
const MEMORY_STORAGE_KEY = "tmcl_default_memory_mb";

function loadStoredAccounts(): string[] {
  try {
    const raw = localStorage.getItem(ACCOUNTS_STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as unknown;
      if (Array.isArray(parsed) && parsed.length > 0) {
        return parsed.filter((v): v is string => typeof v === "string");
      }
    }
  } catch {
    // ignore storage errors
  }
  return ["Steve"];
}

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

  // Accounts state
  const [accounts, setAccounts] = useState<string[]>(loadStoredAccounts);
  const [playerName, setPlayerName] = useState<string>(() => {
    try {
      const saved = localStorage.getItem(ACTIVE_PLAYER_KEY);
      if (saved) return saved;
    } catch {
      // ignore
    }
    return loadStoredAccounts()[0] ?? "Steve";
  });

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

  // Persist accounts & default memory
  useEffect(() => {
    try {
      localStorage.setItem(ACCOUNTS_STORAGE_KEY, JSON.stringify(accounts));
      localStorage.setItem(ACTIVE_PLAYER_KEY, playerName);
    } catch {
      // ignore
    }
  }, [accounts, playerName]);

  useEffect(() => {
    try {
      localStorage.setItem(MEMORY_STORAGE_KEY, String(defaultMemoryMb));
    } catch {
      // ignore
    }
  }, [defaultMemoryMb]);

  const refreshAll = useCallback(async (showToast = false) => {
    setIsRefreshing(true);
    try {
      const [info, instList, javas] = await Promise.all([
        getLauncherInfo(),
        listInstances(),
        detectJavaRuntimes(),
      ]);
      setLauncherInfo(info);
      setInstances(instList);
      setJavaRuntimes(javas);
      if (instList.length > 0) {
        setSelectedId((prev) =>
          instList.some((i) => i.id === prev) ? prev : instList[0].id,
        );
      }

      const verManifest = await fetchMinecraftVersions();
      setManifest(verManifest);

      if (showToast) {
        toast.success("已同步最新启动器状态与版本清单");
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

    setSelectedId(target.id);
    setIsLaunching(true);
    const loadingToast = toast.loading(
      `正在通过 lighty-launcher 启动「${target.name}」...`,
    );

    try {
      const message = await launchInstance(target.id, playerName);
      toast.success(message, { id: loadingToast });
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err), {
        id: loadingToast,
      });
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

  function handleAddAccount(name: string) {
    if (accounts.includes(name)) {
      setPlayerName(name);
      toast.info(`已切换到已有角色「${name}」`);
      return;
    }
    setAccounts((prev) => [...prev, name]);
    setPlayerName(name);
    toast.success(`已添加并切换到离线角色「${name}」`);
  }

  function handleRemoveAccount(name: string) {
    setAccounts((prev) => {
      const next = prev.filter((item) => item !== name);
      if (playerName === name) {
        setPlayerName(next[0] ?? "Steve");
      }
      return next.length > 0 ? next : ["Steve"];
    });
    toast.success(`已移除角色「${name}」`);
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
        playerName={playerName}
        instancesCount={instances.length}
        selectedInstance={selectedInstance}
        manifest={manifest}
        version={launcherInfo?.version ?? "0.1.0"}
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
            playerName={playerName}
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
            onInstanceUpdated={(updated) => {
              setInstances((prev) =>
                prev.map((item) => (item.id === updated.id ? updated : item)),
              );
            }}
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
            minecraftDir={launcherInfo?.minecraftDir}
            isRefreshing={isRefreshing}
            onManifestUpdated={setManifest}
            onCreateWithVersion={(versionId) =>
              handleOpenCreateDialog(versionId)
            }
          />
        )}

        {activeRoute === "accounts" && (
          <AccountsPage
            accounts={accounts}
            activePlayer={playerName}
            onSelectPlayer={(name) => {
              setPlayerName(name);
              toast.success(`当前角色已切换为「${name}」`);
            }}
            onAddAccount={handleAddAccount}
            onRemoveAccount={handleRemoveAccount}
          />
        )}

        {activeRoute === "settings" && (
          <SettingsPage
            launcherInfo={launcherInfo}
            javaRuntimes={javaRuntimes}
            theme={theme}
            sidebarCollapsed={sidebarCollapsed}
            defaultMemoryMb={defaultMemoryMb}
            instanceCount={instances.length}
            inheritingInstanceCount={
              instances.filter((item) => item.inheritGameSettings !== false)
                .length
            }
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
