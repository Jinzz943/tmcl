import { useEffect, useMemo, useState } from "react";
import {
  Blocks,
  Box,
  Cpu,
  Download,
  ExternalLink,
  FolderOpen,
  Gamepad2,
  KeyRound,
  Layers,
  Play,
  Plus,
  RefreshCw,
  Search,
  Settings,
  ShieldCheck,
  Trash2,
  UserCheck,
} from "lucide-react";
import AccountsView, {
  accountKindBadgeClass,
  accountKindLabel,
} from "./components/AccountsView";
import {
  createInstance,
  deleteInstance,
  detectJavaRuntimes,
  fetchMinecraftVersions,
  getLauncherInfo,
  getModrinthProject,
  isTauriRuntime,
  launchInstance,
  listAccounts,
  listInstances,
} from "./services/tauri";
import type {
  AccountListResponse,
  InstanceProfile,
  JavaRuntimeInfo,
  LauncherInfo,
  MinecraftVersionManifest,
  ModLoader,
  ModrinthProjectSummary,
} from "./types/launcher";

type NavTab = "play" | "accounts" | "instances" | "mods" | "settings";

const LOADERS: { id: ModLoader; label: string; badge: string }[] = [
  { id: "vanilla", label: "Vanilla", badge: "bg-zinc-700 text-zinc-100" },
  { id: "fabric", label: "Fabric", badge: "bg-amber-500/20 text-amber-300" },
  { id: "quilt", label: "Quilt", badge: "bg-fuchsia-500/20 text-fuchsia-300" },
  { id: "forge", label: "Forge", badge: "bg-sky-500/20 text-sky-300" },
  { id: "neoforge", label: "NeoForge", badge: "bg-orange-500/20 text-orange-300" },
];

const FEATURED_MODRINTH_SLUGS = ["sodium", "fabric-api", "iris", "lithium"];

function loaderBadgeClass(loader: ModLoader): string {
  return (
    LOADERS.find((item) => item.id === loader)?.badge ??
    "bg-zinc-700 text-zinc-100"
  );
}

export default function App() {
  const [activeTab, setActiveTab] = useState<NavTab>("play");
  const [launcherInfo, setLauncherInfo] = useState<LauncherInfo | null>(null);
  const [instances, setInstances] = useState<InstanceProfile[]>([]);
  const [selectedId, setSelectedId] = useState<string>("");
  const [manifest, setManifest] = useState<MinecraftVersionManifest | null>(null);
  const [javaRuntimes, setJavaRuntimes] = useState<JavaRuntimeInfo[]>([]);
  const [accountData, setAccountData] = useState<AccountListResponse | null>(null);

  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [isLaunching, setIsLaunching] = useState(false);

  // Create instance form state
  const [newName, setNewName] = useState("");
  const [newVersion, setNewVersion] = useState("1.21.4");
  const [newLoader, setNewLoader] = useState<ModLoader>("fabric");
  const [newLoaderVersion, setNewLoaderVersion] = useState("");
  const [newMemoryMb, setNewMemoryMb] = useState(4096);
  const [isCreating, setIsCreating] = useState(false);

  // Modrinth query state
  const [modSlug, setModSlug] = useState("sodium");
  const [modResult, setModResult] = useState<ModrinthProjectSummary | null>(null);
  const [isQueryingMod, setIsQueryingMod] = useState(false);

  const selectedInstance = useMemo(
    () => instances.find((item) => item.id === selectedId) ?? instances[0] ?? null,
    [instances, selectedId],
  );

  const activeAccount = useMemo(() => {
    const list = accountData?.accounts ?? [];
    if (accountData?.activeAccountId) {
      const matched = list.find((a) => a.id === accountData.activeAccountId);
      if (matched) return matched;
    }
    return list[0] ?? null;
  }, [accountData]);

  const releaseVersions = useMemo(
    () =>
      (manifest?.versions ?? [])
        .filter((v) => v.type === "release")
        .slice(0, 40),
    [manifest],
  );

  async function refreshAccountsOnly() {
    const accs = await listAccounts();
    setAccountData(accs);
  }

  async function refreshAll() {
    setErrorMessage(null);
    try {
      const [info, instList, javas, accs] = await Promise.all([
        getLauncherInfo(),
        listInstances(),
        detectJavaRuntimes(),
        listAccounts(),
      ]);
      setLauncherInfo(info);
      setInstances(instList);
      setJavaRuntimes(javas);
      setAccountData(accs);
      if (instList.length > 0) {
        setSelectedId((prev) => prev || instList[0].id);
      }

      const verManifest = await fetchMinecraftVersions();
      setManifest(verManifest);
      if (verManifest.latestRelease) {
        setNewVersion(verManifest.latestRelease);
      }
    } catch (err) {
      setErrorMessage(err instanceof Error ? err.message : String(err));
    }
  }

  useEffect(() => {
    void refreshAll();
  }, []);

  async function handleCreateInstance(e: React.FormEvent) {
    e.preventDefault();
    if (!newName.trim()) {
      setErrorMessage("请输入实例名称");
      return;
    }
    setIsCreating(true);
    setErrorMessage(null);
    setStatusMessage(null);
    try {
      const created = await createInstance({
        name: newName.trim(),
        minecraftVersion: newVersion,
        loader: newLoader,
        loaderVersion: newLoaderVersion.trim() || undefined,
        memoryMb: newMemoryMb,
      });
      setInstances((prev) => [...prev, created]);
      setSelectedId(created.id);
      setNewName("");
      setNewLoaderVersion("");
      setStatusMessage(`已创建实例「${created.name}」(${created.minecraftVersion})`);
    } catch (err) {
      setErrorMessage(err instanceof Error ? err.message : String(err));
    } finally {
      setIsCreating(false);
    }
  }

  async function handleDeleteInstance(id: string) {
    setErrorMessage(null);
    try {
      await deleteInstance(id);
      setInstances((prev) => prev.filter((item) => item.id !== id));
      if (selectedId === id) {
        setSelectedId("");
      }
      setStatusMessage("已删除实例");
    } catch (err) {
      setErrorMessage(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleLaunch() {
    if (!selectedInstance) {
      setErrorMessage("请先创建一个游戏实例");
      return;
    }
    if (!activeAccount) {
      setErrorMessage("请先在「账户认证」中添加并选择一个账户");
      setActiveTab("accounts");
      return;
    }
    setIsLaunching(true);
    setErrorMessage(null);
    setStatusMessage(
      `正在以 ${activeAccount.username} (${accountKindLabel(activeAccount.kind)}) 身份启动 ${selectedInstance.name}...`,
    );
    try {
      const msg = await launchInstance(selectedInstance.id, activeAccount.id);
      setStatusMessage(msg);
      await refreshAccountsOnly();
    } catch (err) {
      setErrorMessage(err instanceof Error ? err.message : String(err));
      setStatusMessage(null);
    } finally {
      setIsLaunching(false);
    }
  }

  async function handleLookupModrinth(slugOverride?: string) {
    const target = (slugOverride ?? modSlug).trim();
    if (!target) return;
    setModSlug(target);
    setIsQueryingMod(true);
    setErrorMessage(null);
    try {
      const result = await getModrinthProject(target);
      setModResult(result);
    } catch (err) {
      setErrorMessage(err instanceof Error ? err.message : String(err));
      setModResult(null);
    } finally {
      setIsQueryingMod(false);
    }
  }

  const navItems: { id: NavTab; label: string; icon: typeof Gamepad2 }[] = [
    { id: "play", label: "开始游戏", icon: Gamepad2 },
    { id: "accounts", label: "账户认证", icon: KeyRound },
    { id: "instances", label: "实例管理", icon: Layers },
    { id: "mods", label: "模组发现", icon: Blocks },
    { id: "settings", label: "核心与环境", icon: Settings },
  ];

  return (
    <div className="flex h-screen w-screen overflow-hidden bg-zinc-950 text-zinc-100">
      {/* Sidebar */}
      <aside className="flex w-60 shrink-0 flex-col border-r border-zinc-800/80 bg-zinc-900/70">
        <div className="flex items-center gap-3 border-b border-zinc-800/80 px-5 py-5">
          <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-emerald-500/15 text-emerald-400 ring-1 ring-emerald-500/30">
            <Box className="h-5 w-5" />
          </div>
          <div>
            <h1 className="text-base font-bold tracking-tight text-white">
              TMCL
            </h1>
            <p className="text-xs text-zinc-400">
              Tauri 2 · React · Rust
            </p>
          </div>
        </div>

        <nav className="flex-1 space-y-1 p-3">
          {navItems.map((item) => {
            const Icon = item.icon;
            const active = activeTab === item.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => setActiveTab(item.id)}
                className={`flex w-full items-center gap-3 rounded-lg px-3.5 py-2.5 text-sm font-medium transition ${
                  active
                    ? "bg-emerald-500/15 text-emerald-300 ring-1 ring-emerald-500/30"
                    : "text-zinc-400 hover:bg-zinc-800/70 hover:text-zinc-100"
                }`}
              >
                <Icon className="h-4 w-4" />
                <span>{item.label}</span>
              </button>
            );
          })}
        </nav>

        {/* Active Account & Runtime footer */}
        <div className="space-y-3 border-t border-zinc-800/80 p-4">
          <button
            type="button"
            onClick={() => setActiveTab("accounts")}
            className="w-full rounded-xl bg-zinc-950/80 p-3 text-left ring-1 ring-zinc-800 transition hover:ring-emerald-500/40"
          >
            {activeAccount ? (
              <div className="space-y-1.5">
                <div className="flex items-center justify-between gap-2">
                  <span className="truncate text-sm font-semibold text-white">
                    {activeAccount.username}
                  </span>
                  <span
                    className={`shrink-0 rounded px-1.5 py-0.5 text-[10px] font-medium ${accountKindBadgeClass(
                      activeAccount.kind,
                    )}`}
                  >
                    {accountKindLabel(activeAccount.kind)}
                  </span>
                </div>
                <p className="truncate font-mono text-[10px] text-zinc-500">
                  {activeAccount.uuid}
                </p>
                <div className="flex items-center justify-between text-[11px] text-emerald-400">
                  <span>切换 / 管理账户</span>
                  <UserCheck className="h-3.5 w-3.5" />
                </div>
              </div>
            ) : (
              <div className="flex items-center justify-between text-xs text-zinc-400">
                <span>未登录账户 · 点击添加</span>
                <KeyRound className="h-4 w-4 text-emerald-400" />
              </div>
            )}
          </button>

          <div className="flex items-center justify-between text-xs text-zinc-500">
            <span>{isTauriRuntime() ? "Tauri 桌面模式" : "浏览器预览模式"}</span>
            <span>v{launcherInfo?.version ?? "0.1.0"}</span>
          </div>
        </div>
      </aside>

      {/* Main Content */}
      <main className="flex flex-1 flex-col overflow-hidden">
        {/* Top bar */}
        <header className="flex items-center justify-between border-b border-zinc-800/80 px-6 py-4">
          <div>
            <h2 className="text-lg font-semibold text-white">
              {navItems.find((n) => n.id === activeTab)?.label}
            </h2>
            <p className="text-xs text-zinc-400">
              {manifest
                ? `最新正式版 ${manifest.latestRelease} · 快照 ${manifest.latestSnapshot}`
                : "正在获取 Mojang 版本清单..."}
            </p>
          </div>
          <button
            type="button"
            onClick={() => void refreshAll()}
            className="inline-flex items-center gap-2 rounded-lg border border-zinc-800 bg-zinc-900 px-3 py-1.5 text-xs font-medium text-zinc-300 transition hover:border-zinc-700 hover:text-white"
          >
            <RefreshCw className="h-3.5 w-3.5" />
            刷新状态
          </button>
        </header>

        {/* Alerts */}
        {(statusMessage || errorMessage) && (
          <div className="px-6 pt-4">
            {statusMessage && (
              <div className="rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-4 py-2.5 text-sm text-emerald-300">
                {statusMessage}
              </div>
            )}
            {errorMessage && (
              <div className="mt-2 rounded-lg border border-rose-500/30 bg-rose-500/10 px-4 py-2.5 text-sm text-rose-300">
                {errorMessage}
              </div>
            )}
          </div>
        )}

        {/* Tab body */}
        <div className="flex-1 overflow-y-auto p-6">
          {activeTab === "play" && (
            <div className="mx-auto max-w-4xl space-y-6">
              {/* Hero Launch Card */}
              <section className="relative overflow-hidden rounded-2xl border border-zinc-800 bg-gradient-to-br from-zinc-900 via-zinc-900 to-emerald-950/40 p-6">
                <div className="flex flex-col justify-between gap-6 md:flex-row md:items-center">
                  <div className="space-y-2">
                    <span className="inline-flex items-center gap-1.5 rounded-full bg-emerald-500/15 px-3 py-1 text-xs font-medium text-emerald-300 ring-1 ring-emerald-500/30">
                      LightyLauncherLib + 多模式认证驱动
                    </span>
                    <h3 className="text-2xl font-bold text-white">
                      {selectedInstance
                        ? selectedInstance.name
                        : "尚未选择游戏实例"}
                    </h3>
                    <p className="text-sm text-zinc-400">
                      {selectedInstance
                        ? `Minecraft ${selectedInstance.minecraftVersion} · ${selectedInstance.loader.toUpperCase()} · ${selectedInstance.memoryMb} MB RAM`
                        : "前往「实例管理」创建一个 Vanilla / Fabric / Forge / NeoForge 实例。"}
                    </p>
                    <div className="flex flex-wrap items-center gap-2 pt-1 text-xs text-zinc-400">
                      {activeAccount ? (
                        <>
                          <span
                            className={`rounded-md px-2 py-0.5 text-[11px] font-medium ${accountKindBadgeClass(
                              activeAccount.kind,
                            )}`}
                          >
                            {accountKindLabel(activeAccount.kind)}
                          </span>
                          <span className="font-medium text-zinc-200">
                            {activeAccount.username}
                          </span>
                          <span className="font-mono text-[11px] text-zinc-500">
                            ({activeAccount.uuid.slice(0, 8)}…)
                          </span>
                          {activeAccount.kind === "authlibInjector" && (
                            <span className="rounded bg-sky-500/15 px-2 py-0.5 font-mono text-[10px] text-sky-300">
                              -javaagent:authlib-injector.jar
                            </span>
                          )}
                        </>
                      ) : (
                        <button
                          type="button"
                          onClick={() => setActiveTab("accounts")}
                          className="text-amber-300 underline"
                        >
                          尚未选择账户，点击前往登录
                        </button>
                      )}
                    </div>
                  </div>

                  <div className="flex items-center gap-3">
                    {instances.length > 0 && (
                      <select
                        value={selectedInstance?.id ?? ""}
                        onChange={(e) => setSelectedId(e.target.value)}
                        className="rounded-xl border border-zinc-700 bg-zinc-950 px-3 py-3 text-sm text-zinc-100 outline-none focus:border-emerald-500"
                      >
                        {instances.map((inst) => (
                          <option key={inst.id} value={inst.id}>
                            {inst.name} ({inst.minecraftVersion})
                          </option>
                        ))}
                      </select>
                    )}

                    <button
                      type="button"
                      disabled={!selectedInstance || isLaunching}
                      onClick={() => void handleLaunch()}
                      className="inline-flex items-center gap-2 rounded-xl bg-emerald-500 px-6 py-3 text-sm font-semibold text-zinc-950 shadow-lg shadow-emerald-500/20 transition hover:bg-emerald-400 disabled:cursor-not-allowed disabled:opacity-50"
                    >
                      <Play className="h-4 w-4 fill-current" />
                      {isLaunching ? "启动中..." : "启动游戏"}
                    </button>
                  </div>
                </div>
              </section>

              {/* Quick stats */}
              <section className="grid grid-cols-1 gap-4 md:grid-cols-3">
                <div className="rounded-xl border border-zinc-800 bg-zinc-900/60 p-4">
                  <div className="flex items-center gap-2 text-xs text-zinc-400">
                    <ShieldCheck className="h-4 w-4 text-emerald-400" />
                    已配置账户
                  </div>
                  <p className="mt-2 text-2xl font-bold text-white">
                    {accountData?.accounts.length ?? 0}
                  </p>
                </div>
                <div className="rounded-xl border border-zinc-800 bg-zinc-900/60 p-4">
                  <div className="flex items-center gap-2 text-xs text-zinc-400">
                    <Layers className="h-4 w-4 text-amber-400" />
                    已配置实例
                  </div>
                  <p className="mt-2 text-2xl font-bold text-white">
                    {instances.length}
                  </p>
                </div>
                <div className="rounded-xl border border-zinc-800 bg-zinc-900/60 p-4">
                  <div className="flex items-center gap-2 text-xs text-zinc-400">
                    <Cpu className="h-4 w-4 text-sky-400" />
                    检测到 Java 运行时
                  </div>
                  <p className="mt-2 text-2xl font-bold text-white">
                    {javaRuntimes.length}
                  </p>
                </div>
              </section>
            </div>
          )}

          {activeTab === "accounts" && (
            <AccountsView
              accountData={accountData}
              onAccountsChanged={refreshAccountsOnly}
              onStatus={setStatusMessage}
              onError={setErrorMessage}
            />
          )}

          {activeTab === "instances" && (
            <div className="mx-auto grid max-w-5xl grid-cols-1 gap-6 lg:grid-cols-5">
              {/* Create Form */}
              <form
                onSubmit={(e) => void handleCreateInstance(e)}
                className="space-y-4 rounded-xl border border-zinc-800 bg-zinc-900/60 p-5 lg:col-span-2"
              >
                <h3 className="flex items-center gap-2 text-base font-semibold text-white">
                  <Plus className="h-4 w-4 text-emerald-400" />
                  新建游戏实例
                </h3>

                <div>
                  <label className="mb-1 block text-xs text-zinc-400">
                    实例名称
                  </label>
                  <input
                    value={newName}
                    onChange={(e) => setNewName(e.target.value)}
                    placeholder="例如：Fabric 1.21.4 生存服"
                    className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-sm text-zinc-100 outline-none focus:border-emerald-500"
                  />
                </div>

                <div>
                  <label className="mb-1 block text-xs text-zinc-400">
                    Minecraft 版本
                  </label>
                  <select
                    value={newVersion}
                    onChange={(e) => setNewVersion(e.target.value)}
                    className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-sm text-zinc-100 outline-none focus:border-emerald-500"
                  >
                    {releaseVersions.length > 0 ? (
                      releaseVersions.map((v) => (
                        <option key={v.id} value={v.id}>
                          {v.id}
                        </option>
                      ))
                    ) : (
                      <option value={newVersion}>{newVersion}</option>
                    )}
                  </select>
                </div>

                <div>
                  <label className="mb-1 block text-xs text-zinc-400">
                    模组加载器
                  </label>
                  <div className="grid grid-cols-3 gap-2">
                    {LOADERS.map((l) => (
                      <button
                        key={l.id}
                        type="button"
                        onClick={() => setNewLoader(l.id)}
                        className={`rounded-lg border px-2.5 py-2 text-xs font-medium transition ${
                          newLoader === l.id
                            ? "border-emerald-500 bg-emerald-500/15 text-emerald-300"
                            : "border-zinc-800 bg-zinc-950 text-zinc-400 hover:border-zinc-700"
                        }`}
                      >
                        {l.label}
                      </button>
                    ))}
                  </div>
                </div>

                {newLoader !== "vanilla" && (
                  <div>
                    <label className="mb-1 block text-xs text-zinc-400">
                      Loader 版本（留空使用最新稳定版）
                    </label>
                    <input
                      value={newLoaderVersion}
                      onChange={(e) => setNewLoaderVersion(e.target.value)}
                      placeholder="例如：0.16.10"
                      className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-sm text-zinc-100 outline-none focus:border-emerald-500"
                    />
                  </div>
                )}

                <div>
                  <label className="mb-1 block text-xs text-zinc-400">
                    最大内存分配：{newMemoryMb} MB
                  </label>
                  <input
                    type="range"
                    min={1024}
                    max={16384}
                    step={512}
                    value={newMemoryMb}
                    onChange={(e) => setNewMemoryMb(Number(e.target.value))}
                    className="w-full accent-emerald-500"
                  />
                </div>

                <button
                  type="submit"
                  disabled={isCreating}
                  className="w-full rounded-lg bg-emerald-500 py-2.5 text-sm font-semibold text-zinc-950 transition hover:bg-emerald-400 disabled:opacity-50"
                >
                  {isCreating ? "创建中..." : "创建实例"}
                </button>
              </form>

              {/* Instance List */}
              <div className="space-y-3 lg:col-span-3">
                <h3 className="text-base font-semibold text-white">
                  实例列表 ({instances.length})
                </h3>
                {instances.length === 0 ? (
                  <div className="rounded-xl border border-dashed border-zinc-800 p-8 text-center text-sm text-zinc-500">
                    暂无实例，请在左侧表单中创建第一个 Minecraft 实例。
                  </div>
                ) : (
                  instances.map((inst) => (
                    <div
                      key={inst.id}
                      className="flex items-center justify-between rounded-xl border border-zinc-800 bg-zinc-900/60 p-4"
                    >
                      <div className="space-y-1">
                        <div className="flex items-center gap-2">
                          <span className="font-semibold text-white">
                            {inst.name}
                          </span>
                          <span
                            className={`rounded-md px-2 py-0.5 text-xs font-medium ${loaderBadgeClass(
                              inst.loader,
                            )}`}
                          >
                            {inst.loader}
                          </span>
                        </div>
                        <p className="text-xs text-zinc-400">
                          MC {inst.minecraftVersion} · {inst.memoryMb} MB ·{" "}
                          {inst.gameDir}
                        </p>
                      </div>
                      <div className="flex items-center gap-2">
                        <button
                          type="button"
                          onClick={() => {
                            setSelectedId(inst.id);
                            setActiveTab("play");
                          }}
                          className="rounded-lg bg-emerald-500/15 px-3 py-1.5 text-xs font-medium text-emerald-300 hover:bg-emerald-500/25"
                        >
                          选择
                        </button>
                        <button
                          type="button"
                          onClick={() => void handleDeleteInstance(inst.id)}
                          className="rounded-lg p-1.5 text-zinc-500 hover:bg-rose-500/15 hover:text-rose-400"
                          title="删除实例"
                        >
                          <Trash2 className="h-4 w-4" />
                        </button>
                      </div>
                    </div>
                  ))
                )}
              </div>
            </div>
          )}

          {activeTab === "mods" && (
            <div className="mx-auto max-w-4xl space-y-6">
              <div className="rounded-xl border border-zinc-800 bg-zinc-900/60 p-5">
                <h3 className="text-base font-semibold text-white">
                  Modrinth 项目查询（基于 Rust `ferinth` 客户端）
                </h3>
                <p className="mt-1 text-xs text-zinc-400">
                  输入 Modrinth 项目 Slug 或 Project ID（例如 sodium、fabric-api、iris、lithium）
                </p>

                <div className="mt-4 flex gap-2">
                  <input
                    value={modSlug}
                    onChange={(e) => setModSlug(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        void handleLookupModrinth();
                      }
                    }}
                    placeholder="输入 Modrinth slug，例如 sodium"
                    className="flex-1 rounded-lg border border-zinc-800 bg-zinc-950 px-3.5 py-2 text-sm text-zinc-100 outline-none focus:border-emerald-500"
                  />
                  <button
                    type="button"
                    disabled={isQueryingMod}
                    onClick={() => void handleLookupModrinth()}
                    className="inline-flex items-center gap-2 rounded-lg bg-emerald-500 px-4 py-2 text-sm font-semibold text-zinc-950 hover:bg-emerald-400 disabled:opacity-50"
                  >
                    <Search className="h-4 w-4" />
                    {isQueryingMod ? "查询中..." : "查询"}
                  </button>
                </div>

                <div className="mt-3 flex flex-wrap gap-2">
                  {FEATURED_MODRINTH_SLUGS.map((slug) => (
                    <button
                      key={slug}
                      type="button"
                      onClick={() => void handleLookupModrinth(slug)}
                      className="rounded-md border border-zinc-800 bg-zinc-950 px-2.5 py-1 text-xs text-zinc-300 hover:border-emerald-500/50 hover:text-emerald-300"
                    >
                      {slug}
                    </button>
                  ))}
                </div>
              </div>

              {modResult && (
                <div className="rounded-xl border border-zinc-800 bg-zinc-900/60 p-5">
                  <div className="flex items-start justify-between gap-4">
                    <div className="space-y-1.5">
                      <div className="flex items-center gap-2">
                        <h4 className="text-lg font-bold text-white">
                          {modResult.title}
                        </h4>
                        <span className="rounded bg-zinc-800 px-2 py-0.5 font-mono text-xs text-zinc-400">
                          {modResult.id}
                        </span>
                      </div>
                      <p className="text-sm text-zinc-300">
                        {modResult.description}
                      </p>
                    </div>
                    <div className="inline-flex shrink-0 items-center gap-1.5 rounded-lg bg-emerald-500/15 px-3 py-1.5 text-xs font-medium text-emerald-300">
                      <Download className="h-3.5 w-3.5" />
                      {modResult.downloads.toLocaleString()} 次下载
                    </div>
                  </div>
                </div>
              )}
            </div>
          )}

          {activeTab === "settings" && (
            <div className="mx-auto max-w-4xl space-y-6">
              {/* Integrated Rust MC Crates */}
              <section className="rounded-xl border border-zinc-800 bg-zinc-900/60 p-5">
                <h3 className="text-base font-semibold text-white">
                  已引入的 GitHub 权威 Minecraft Rust 依赖库
                </h3>
                <div className="mt-4 grid grid-cols-1 gap-3 md:grid-cols-2">
                  {(launcherInfo?.coreCrates ?? []).map((crate) => (
                    <div
                      key={crate.name}
                      className="rounded-lg border border-zinc-800 bg-zinc-950/70 p-4"
                    >
                      <div className="flex items-center justify-between">
                        <span className="font-mono text-sm font-semibold text-emerald-400">
                          {crate.name}
                        </span>
                        <span className="rounded bg-zinc-800 px-2 py-0.5 font-mono text-xs text-zinc-300">
                          v{crate.version}
                        </span>
                      </div>
                      <p className="mt-2 text-xs leading-relaxed text-zinc-400">
                        {crate.role}
                      </p>
                      <a
                        href={crate.repository}
                        target="_blank"
                        rel="noreferrer"
                        className="mt-3 inline-flex items-center gap-1 text-xs text-sky-400 hover:underline"
                      >
                        GitHub 仓库
                        <ExternalLink className="h-3 w-3" />
                      </a>
                    </div>
                  ))}
                </div>
              </section>

              {/* Java Runtimes & Paths */}
              <section className="rounded-xl border border-zinc-800 bg-zinc-900/60 p-5">
                <h3 className="flex items-center gap-2 text-base font-semibold text-white">
                  <FolderOpen className="h-4 w-4 text-emerald-400" />
                  目录与本地 Java 运行时
                </h3>
                <div className="mt-3 space-y-1 text-xs text-zinc-400">
                  <p>数据目录：{launcherInfo?.dataDir ?? "-"}</p>
                  <p>Minecraft 目录：{launcherInfo?.minecraftDir ?? "-"}</p>
                  <p>
                    Authlib-Injector JAR：
                    {accountData?.authlibInjector.jarPath ?? "-"} (
                    {accountData?.authlibInjector.installed ? "已缓存" : "未下载"})
                  </p>
                </div>

                <div className="mt-4 space-y-2">
                  {javaRuntimes.length === 0 ? (
                    <p className="text-xs text-zinc-500">
                      未在 JAVA_HOME 或 PATH 中检测到 Java；启动时 lighty-launcher 可自动拉取 Temurin JRE。
                    </p>
                  ) : (
                    javaRuntimes.map((java) => (
                      <div
                        key={java.path}
                        className="rounded-lg border border-zinc-800 bg-zinc-950/70 px-3.5 py-2.5"
                      >
                        <div className="flex items-center justify-between text-xs">
                          <span className="font-mono text-zinc-200">
                            {java.path}
                          </span>
                          <span className="rounded bg-zinc-800 px-2 py-0.5 text-zinc-400">
                            {java.source}
                          </span>
                        </div>
                        <p className="mt-1 text-xs text-zinc-400">
                          {java.version}
                        </p>
                      </div>
                    ))
                  )}
                </div>
              </section>
            </div>
          )}
        </div>
      </main>
    </div>
  );
}
