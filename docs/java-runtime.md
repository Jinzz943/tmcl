# TMCL Java / JRE 多版本运行时管理模块说明

本文档说明 TMCL 启动器中 Java / JRE 运行时管理子系统的架构设计、官方 API 与版本规则依据、配置文件示例与本地验证方法。

## 1. 模块位置与核心接口

### Rust 后端模块：`src-tauri/src/java_runtime/`

| 文件                   | 职责                                                                                                                                |
| :--------------------- | :---------------------------------------------------------------------------------------------------------------------------------- |
| `mod.rs`               | 模块入口与对外公开类型导出                                                                                                          |
| `types.rs`             | 平台/架构枚举、构建元数据、运行时条目、进度事件、结构化错误与解析结果                                                               |
| `config.rs`            | 配置文件 `java_runtime_config.json` 读写、托管标记 `.tmcl-managed-runtime.json`、实例覆写预留接口 `InstanceJavaOverrideStore`       |
| `version_match.rs`     | 可配置的 Minecraft 版本 → Java 主版本规则引擎（支持正式版、26.x 新版本、快照与加载器条件）                                          |
| `mirror.rs`            | 可插拔镜像加速层（前缀替换与镜像根模板、官方优先/镜像优先、HTTPS 强制校验）                                                         |
| `probe.rs`             | 本地 Java 发现（`JAVA_HOME`、`PATH`、常见发行商目录、托管目录、手动路径）、路径去重、`java -XshowSettings:properties -version` 探测 |
| `provider/mod.rs`      | 可插拔 `JavaProvider` Trait 与 `ProviderRegistry`（新增来源无需改动上层调用逻辑）                                                   |
| `provider/mojang.rs`   | Mojang 官方 Java Runtime 来源                                                                                                       |
| `provider/adoptium.rs` | Eclipse Adoptium (Temurin) 来源                                                                                                     |
| `provider/zulu.rs`     | Azul Zulu OpenJDK 可选来源（可配置开关）                                                                                            |
| `installer.rs`         | 流式下载（进度/取消/重试）、SHA-256/SHA-1 校验、防 Zip Slip 路径穿越安全解压、安装后探测与原子落盘                                  |
| `manager.rs`           | `JavaRuntimeManager` 总控编排（来源优先级回退、本地复用、托管卸载四重安全保护）                                                     |
| `messages.rs`          | 集中管理的简体中文文案与错误模板（预留后续多语言扩展）                                                                              |
| `tests.rs`             | 单元测试与本地 Mock HTTP 集成测试                                                                                                   |

### Tauri IPC 命令（`src-tauri/src/commands.rs`）

- `java_list_runtimes` / `java_verify_runtime`
- `java_get_config` / `java_update_config`
- `java_list_providers` / `java_query_provider_builds`
- `java_install_runtime`（推送 `java-runtime-progress` 事件） / `java_cancel_install`
- `java_uninstall_runtime`（仅允许卸载托管运行时）
- `java_add_manual_runtime` / `java_remove_manual_runtime`
- `java_set_global_default` / `java_set_instance_override`
- `java_match_minecraft_version` / `java_resolve_for_instance`
- `java_example_mirror_rules`

### 前端界面与服务封装

- 类型定义：[src/types/javaRuntime.ts](../src/types/javaRuntime.ts)
- Tauri IPC 封装：[src/services/tauri.ts](../src/services/tauri.ts)
- 设置页 Java 运行时面板：[src/components/settings/JavaRuntimePanel.tsx](../src/components/settings/JavaRuntimePanel.tsx)

---

## 2. 已实现的来源与现行官方文档/端点

| 来源 ID    | 显示名                     | 性质                                       | 实际端点                                                                                                                                                                                                                                                                                                       | 校验字段                                                         | 官方/规范文档                                                                                                                                                         |
| :--------- | :------------------------- | :----------------------------------------- | :------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | :--------------------------------------------------------------- | :-------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `mojang`   | Mojang 官方 Java Runtime   | 必做（默认启用，优先级 1）                 | `https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json` 及其子清单 `manifest.url`                                                                                                                                                                         | 子清单 `manifest.sha1` + 逐文件 `downloads.raw.sha1`（SHA-1）    | [Minecraft Wiki: Java Edition version manifest](https://minecraft.wiki/w/Java_Edition_version_manifest) / [PrismLauncher/meta](https://github.com/PrismLauncher/meta) |
| `adoptium` | Eclipse Adoptium (Temurin) | 必做（默认启用，优先级 2）                 | `https://api.adoptium.net/v3/assets/latest/{major}/hotspot?os=windows&architecture=x64&vendor=eclipse`                                                                                                                                                                                                         | `binary.package.checksum`（官方 SHA-256）、`binary.package.size` | [Adoptium API v3 Swagger UI](https://api.adoptium.net/swagger-ui) / [OpenAPI](https://api.adoptium.net/openapi)                                                       |
| `zulu`     | Azul Zulu OpenJDK          | 可选来源（可配置开关，默认关闭，优先级 3） | 列表：`https://api.azul.com/metadata/v1/zulu/packages/?java_version={major}&os=windows&arch=x86&hw_bitness=64&java_package_type={jre\|jdk}&archive_type=zip&release_status=ga&availability_types=CA&latest=true&javafx_bundled=false`<br>详情：`https://api.azul.com/metadata/v1/zulu/packages/{package_uuid}` | `sha256_hash`（官方 SHA-256）、`size`                            | [Azul Metadata API v1 Swagger](https://api.azul.com/metadata/v1/docs/swagger) / [Azul Docs](https://docs.azul.com/core/metadata-api-migration.html)                   |

> 新增自定义来源时，只需实现 `JavaProvider` trait 并在 `ProviderRegistry` 中注册即可，无需修改 `JavaRuntimeManager` 或前端/IPC 核心流程。

---

## 3. 默认 Minecraft → Java 版本匹配规则与依据

规则表保存在配置文件 `versionRules` 字段中，支持用户自由修改、排序或新增按加载器区分的规则。

| Minecraft 版本范围                                           | 默认推荐主版本 | 复用兼容主版本 | 依据来源                                                                                                                                     |
| :----------------------------------------------------------- | :------------- | :------------- | :------------------------------------------------------------------------------------------------------------------------------------------- |
| `<= 1.16.5`（含 `1.12.2` / `1.8.9` / `1.7.10` / `< 21w19a`） | **Java 8**     | `8`            | Mojang Piston Meta（`jre-legacy`, `majorVersion = 8`）与 Forge 1.7.10–1.16.5 强依赖要求                                                      |
| `1.17 – 1.17.1`（快照 `21w19a – 21w43a`）                    | **Java 17**    | `17, 16`       | Mojang 1.17 最低要求 Java 16（`java-runtime-alpha`），向下兼容的 Java 17 LTS 长期受支持                                                      |
| `1.18 – 1.20.4`（快照 `21w44a – 24w13a`）                    | **Java 17**    | `17`           | Mojang 1.18 发布说明与 Piston Meta（`java-runtime-gamma`, `majorVersion = 17`）；Fabric / Forge / NeoForge 1.18–1.20.4 要求                  |
| `1.20.5 – 1.21.x`（快照 `24w14a` 起）                        | **Java 21**    | `21`           | Mojang 1.20.5 / 24w14a 官方公告与 Piston Meta（`java-runtime-delta`, `majorVersion = 21`），需 64 位；Fabric / Forge / NeoForge 1.20.5+ 要求 |
| `>= 26.1`（2026 新版本体系及 `26w01a+`）                     | **Java 25**    | `25`           | Mojang 2026 版本要求与 Piston Meta（`java-runtime-epsilon`, `majorVersion = 25`）                                                            |

---

## 4. 配置文件说明与示例

配置文件位于启动器数据目录下：`<data_dir>/java_runtime_config.json`（Windows 默认为 `%APPDATA%\tmcl\java_runtime_config.json`）。

```json
{
  "providers": [
    {
      "id": "mojang",
      "enabled": true,
      "priority": 1,
      "customEndpoint": null
    },
    {
      "id": "adoptium",
      "enabled": true,
      "priority": 2,
      "customEndpoint": null
    },
    {
      "id": "zulu",
      "enabled": false,
      "priority": 3,
      "customEndpoint": null
    }
  ],
  "mirror": {
    "enabled": false,
    "mode": "fallbackOnly",
    "rules": [
      {
        "name": "Mojang 元数据镜像（前缀替换示例）",
        "enabled": false,
        "providerIds": ["mojang"],
        "matchPrefix": "https://launchermeta.mojang.com",
        "replacePrefix": "https://your-mirror.example.com/mojang-meta",
        "mirrorRoot": null
      },
      {
        "name": "Adoptium GitHub Release 加速（镜像根模板示例）",
        "enabled": false,
        "providerIds": ["adoptium"],
        "matchPrefix": "https://github.com/adoptium/",
        "replacePrefix": null,
        "mirrorRoot": "https://your-mirror.example.com/github/{path}"
      }
    ]
  },
  "autoDownload": true,
  "globalDefault": null,
  "instanceOverrides": {
    "example-instance-id": {
      "useGlobalDefault": false,
      "selection": {
        "type": "managedId",
        "value": "java21-adoptium-x64-21.0.6+7"
      },
      "forcedMajor": null
    }
  },
  "managedInstallDir": "C:\\Users\\<user>\\AppData\\Roaming\\tmcl\\runtimes",
  "manualPaths": [],
  "versionRules": []
}
```

> 镜像规则说明：
>
> - `mode: "fallbackOnly"`：先直连官方源，失败后再自动切换匹配的镜像规则；
> - `mode: "preferMirror"`：优先走匹配的镜像地址，镜像失败后回退官方源；
> - `mirrorRoot` 支持 `{url}`、`{host}`、`{path}` 占位符，且所有下载地址均强制 HTTPS。

---

## 5. 本地验证方式

```powershell
# 1. 运行 Rust 单元测试与本地 Mock HTTP 集成测试
cd src-tauri
cargo test java_runtime

# 2. 检查前端 TypeScript 类型与打包构建
cd ..
pnpm typecheck
pnpm build

# 3. 启动 Tauri 桌面端，进入「设置 → Java 运行时」进行交互验证
pnpm tauri dev
```
