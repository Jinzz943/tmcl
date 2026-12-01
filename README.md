# TMCL — Tauri 2 + React Minecraft Launcher

基于 **Tauri 2**、**React 19 + TypeScript + Tailwind CSS v4** 与 **Rust** 构建的现代化跨平台 Minecraft 启动器脚手架。

## 已引入的 GitHub 权威 Minecraft Rust 依赖库

后端 (`src-tauri/Cargo.toml`) 引入了 Rust 生态中主流且权威的 Minecraft 启动器及模组平台依赖库：

| Crate             | 版本     | GitHub 仓库                                                                               | 用途                                                                                                                    |
| :---------------- | :------- | :---------------------------------------------------------------------------------------- | :---------------------------------------------------------------------------------------------------------------------- |
| `lighty-launcher` | `26.9.3` | [Lighty-Launcher/LightyLauncherLib](https://github.com/Lighty-Launcher/LightyLauncherLib) | 模块化 MC 启动核心：支持 Vanilla / Fabric / Quilt / Forge / NeoForge、Java 运行时自动拉取、离线与微软正版认证、并行下载 |
| `daedalus`        | `0.2.3`  | [modrinth/daedalus](https://github.com/modrinth/daedalus)                                 | Modrinth 官方维护的 Minecraft 与 Mod Loader 元数据标准模型库（Modrinth App / Theseus 底层依赖）                         |
| `ferinth`         | `2.13.1` | [gorilla-devs/ferinth](https://github.com/gorilla-devs/ferinth)                           | Rust 生态权威 Modrinth API v2 客户端，用于模组、整合包、资源包与光影检索下载                                            |
| `furse`           | `1.6.1`  | [gorilla-devs/furse](https://github.com/gorilla-devs/furse)                               | Rust 生态权威 CurseForge REST API 客户端                                                                                |

## 项目结构

```text
tmcl/
├── src/                      # React + TypeScript 前端界面
│   ├── services/tauri.ts     # Tauri IPC 调用封装（含浏览器预览回退）
│   ├── types/launcher.ts     # 与 Rust models.rs 对齐的类型定义
│   ├── App.tsx               # 启动器主界面（启动、实例管理、模组发现、环境）
│   └── index.css             # Tailwind CSS v4 入口样式
├── src-tauri/                # Rust + Tauri 2 后端
│   ├── Cargo.toml            # Rust 依赖配置（含 MC 启动器核心库）
│   ├── tauri.conf.json       # Tauri 应用与窗口配置
│   └── src/
│       ├── lib.rs            # Tauri Builder 与命令注册
│       ├── state.rs          # 启动器全局状态与持久化
│       ├── models.rs         # 前后端通信数据结构
│       ├── launcher.rs       # Mojang 清单、Java 探测、Modrinth 与启动引擎封装
│       └── commands.rs       # Tauri #[tauri::command] 接口层
├── .gitignore                # Node / Rust / Tauri / Minecraft 忽略规则
├── .gitattributes            # 跨平台换行符规范 (LF)
└── .editorconfig             # 统一编辑器缩进与编码规范
```

## 环境要求与启动

1. **Node.js 20+ & pnpm**（已安装）
2. **Rust 工具链 & Windows C++ Build Tools**（运行桌面端必需）：
   - 安装 Rust: https://rustup.rs/ 或执行 `winget install Rustlang.Rustup`
   - Tauri Windows 依赖说明: https://tauri.app/start/prerequisites/

### 常用命令

```bash
# 安装前端依赖
pnpm install

# 仅启动前端浏览器预览（无需 Rust）
pnpm dev

# 启动 Tauri 桌面开发环境（需要 Rust / Cargo）
pnpm tauri dev

# 类型检查与前端构建
pnpm build

# 打包发布桌面安装包
pnpm tauri build
```

## Git 管理规范与工具链

本项目已接入基于 **Lefthook + aicommits + Commitlint + Commitizen** 的完整 Git 工作流，远程仓库：`https://github.com/Jinzz943/tmcl.git`。

### 钩子与自动化检查（Lefthook）

规则定义在 [lefthook.yml](./lefthook.yml)（本地个人覆盖可写在 git 忽略的 `lefthook-local.yml` 中），安装依赖时通过 `pnpm prepare` 自动挂载到 `.git/hooks/`：

- **`pre-commit`**：
  - 并行格式化暂存的前端/配置文件（Prettier）与暂存的 Rust 源码（`rustfmt --edition 2024`），并自动将格式化结果重新暂存（`stage_fixed`）。
  - 当暂存区包含 `src/**/*.{ts,tsx}` 变更时，自动执行 `pnpm typecheck`。
- **`commit-msg`**：使用 **Commitlint** 校验提交信息是否符合 [Conventional Commits](https://www.conventionalcommits.org/) 规范。
- **`pre-push`**：并行执行前端 `pnpm typecheck` 与 Rust `cargo check --manifest-path src-tauri/Cargo.toml`。

### 提交方式（aicommits & Commitizen）

1. **AI 生成提交信息（推荐）**：
   ```bash
   # 首次使用：交互式配置 AI 服务商、API Key 与模型
   pnpm commit:ai:setup

   # 暂存变更后，自动生成符合 Conventional Commits 的提交信息并提交
   git add <files>
   pnpm commit:ai
   ```
   如需传递额外参数（例如一次生成 3 条候选或指定中文提示）：
   ```bash
   pnpm commit:ai -- -g 3
   pnpm commit:ai -- -p "使用中文编写提交信息"
   ```
2. **手动交互式提交（Commitizen 备用）**：运行 `pnpm commit` 进入交互式提交向导。
3. **代码格式化与检查**：
   - 前端：`pnpm format` / `pnpm format:check` / `pnpm typecheck`
   - Rust：`pnpm format:rust` / `pnpm check:rust`

常用提交前缀：

- `feat:` 新增功能（如 Java 运行时管理、微软正版 OAuth 登录）
- `fix:` 修复 Bug
- `docs:` 文档更新
- `refactor:` 代码重构
- `test:` 测试用例新增或修改
- `chore:` 构建脚本、Git 工具链或工程配置变更
