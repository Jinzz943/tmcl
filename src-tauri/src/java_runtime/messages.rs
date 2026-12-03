//! 集中管理所有面向用户的简体中文文案与错误消息模板。
//! 后续如需多语言国际化（i18n），可在此模块按语言代码扩展映射。

use crate::java_runtime::types::InstallStage;

pub fn stage_label(stage: InstallStage) -> &'static str {
    match stage {
        InstallStage::QueryMetadata => "查询构建元数据",
        InstallStage::Downloading => "下载运行时文件",
        InstallStage::VerifyingChecksum => "校验文件完整性",
        InstallStage::Extracting => "解压与部署文件",
        InstallStage::PostInstallProbe => "安装后可执行校验",
        InstallStage::Finalizing => "写入托管注册信息",
        InstallStage::Completed => "安装完成",
        InstallStage::Cancelled => "已取消",
    }
}

pub fn err_https_required(url: &str) -> String {
    format!("安全策略限制：仅允许通过 HTTPS 下载运行时，已拒绝不安全地址：{url}")
}

pub fn err_cancelled(provider: &str, stage: InstallStage) -> String {
    format!(
        "用户已取消操作（来源：{provider}，阶段：{}）",
        stage_label(stage)
    )
}

pub fn err_http_status(provider: &str, stage: InstallStage, status: u16, url: &str) -> String {
    format!(
        "来源「{provider}」在「{}」阶段请求失败（HTTP {status}）：{url}",
        stage_label(stage)
    )
}

pub fn err_network(provider: &str, stage: InstallStage, detail: &str) -> String {
    format!(
        "来源「{provider}」在「{}」阶段网络异常：{detail}",
        stage_label(stage)
    )
}

pub fn err_metadata_parse(provider: &str, detail: &str) -> String {
    format!("来源「{provider}」返回的元数据格式无效：{detail}")
}

pub fn err_no_matching_build(provider: &str, major: u32, platform: &str) -> String {
    format!("来源「{provider}」未提供适用于 {platform} 的 Java {major} 构建")
}

pub fn err_checksum_mismatch(
    provider: &str,
    algorithm: &str,
    expected: &str,
    actual: &str,
) -> String {
    format!(
        "来源「{provider}」校验和校验失败（{algorithm}）：期望 {expected}，实际 {actual}。已自动删除损坏的临时文件。"
    )
}

pub fn err_zip_slip(entry_name: &str) -> String {
    format!("安全拦截：压缩包包含非法路径（疑似路径穿越）：{entry_name}")
}

pub fn err_post_verify_mismatch(
    provider: &str,
    expected_major: u32,
    actual_major: Option<u32>,
    expected_arch: &str,
    actual_arch: &str,
) -> String {
    format!(
        "来源「{provider}」安装后校验不通过：期望 Java {expected_major} ({expected_arch})，实际探测为 Java {:?} ({actual_arch})。已清理异常目录。",
        actual_major
    )
}

pub fn err_all_providers_failed(major: u32, details: &[String]) -> String {
    format!(
        "所有已启用的 Java {major} 来源均下载或安装失败：\n- {}",
        details.join("\n- ")
    )
}

pub fn err_no_enabled_provider(major: u32) -> String {
    format!("没有已启用的可用来源可下载 Java {major}，请在设置中至少启用一个来源。")
}

pub fn err_manual_path_missing(path: &str) -> String {
    format!("指定的 Java 路径不存在或不是文件：{path}")
}

pub fn err_manual_path_not_java_exe(path: &str) -> String {
    format!("手动指定的路径必须指向 java.exe（或 java）可执行文件：{path}")
}

pub fn err_manual_path_unverified(path: &str, reason: &str) -> String {
    format!("手动指定的 Java 无法通过验证（{path}）：{reason}")
}

pub fn err_manual_path_arch_mismatch(path: &str, expected: &str, actual: &str) -> String {
    format!(
        "手动指定的 Java 架构不匹配（{path}）：当前启动器要求 {expected}（64 位），但该路径为 {actual}"
    )
}

pub fn err_uninstall_not_managed(target: &str) -> String {
    format!(
        "安全保护：拒绝卸载「{target}」。仅允许卸载由 TMCL 启动器托管安装的 Java 运行时，严禁删除系统或用户手动指定的 Java。"
    )
}

pub fn err_uninstall_outside_managed_dir(path: &str) -> String {
    format!("安全保护：目标路径位于托管目录之外，已禁止删除：{path}")
}

pub fn err_no_compatible_java(mc_version: &str, required_major: u32) -> String {
    format!(
        "未找到与 Minecraft {mc_version} 兼容的 Java {required_major}（64 位）运行时，且未开启自动下载。请手动安装/指定 Java {required_major}，或开启自动下载。"
    )
}

pub fn err_forced_major_unavailable(major: u32) -> String {
    format!(
        "未找到可用的 Java {major}（64 位）运行时，且未开启自动下载。请先下载或手动指定 Java {major}。"
    )
}
