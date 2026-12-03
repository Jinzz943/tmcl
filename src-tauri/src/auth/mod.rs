//! TMCL Minecraft 启动器统一认证与账号管理模块。
//!
//! 支持三种完整的 Minecraft 登录方式：
//! 1. **离线登录（Offline）**：支持标准 Minecraft Offline UUID v3（MD5）生成与自定义 UUID。
//! 2. **微软正版登录（Microsoft OAuth 2.0 Device Code Flow）**：完整实现 Device Code ->
//!    Xbox Live (XBL) -> XSTS -> Minecraft Services -> 正版档案与皮肤拉取、静默令牌刷新与轮换。
//! 3. **第三方皮肤站登录（Authlib-Injector / Yggdrasil 外置登录）**：支持 ALI（`X-Authlib-Injector-API-Location`）
//!    自动服务发现、元数据预取 Base64 编码、多角色选择、令牌校验/刷新/吊销、皮肤材质解析，
//!    以及启动时自动下载并 SHA-256 校验 `authlib-injector.jar` 注入 JVM 参数。

pub mod injector;
pub mod manager;
pub mod microsoft;
pub mod offline;
pub mod store;
pub mod types;
pub mod yggdrasil;

#[cfg(test)]
mod tests;

pub use manager::{AuthManager, MicrosoftProgressCallback};
pub use types::{
    AccountSummary, AccountType, AccountsSnapshot, AuthConfig, AuthlibInjectorStatus,
    MicrosoftDeviceCodeStart, MicrosoftLoginProgressEvent, MicrosoftLoginStage, PreparedLaunchAuth,
    YggdrasilLoginResult, YggdrasilProfileOption, YggdrasilServerInfo,
};
