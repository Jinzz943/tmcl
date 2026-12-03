use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use crate::game_settings::model::GameUserSettings;

/// 把受管理的键合并进实例目录的 `options.txt`。
///
/// 已有文件里的其他行（按键、资源包、服务器地址等）保持原样和原顺序。
pub fn apply_to_game_dir(game_dir: &Path, settings: &GameUserSettings) -> Result<(), String> {
    if game_dir.as_os_str().is_empty() {
        return Err("实例游戏目录为空，无法写入 options.txt".to_string());
    }
    fs::create_dir_all(game_dir).map_err(|err| format!("创建游戏目录失败: {err}"))?;
    let path = game_dir.join("options.txt");
    let existing = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == ErrorKind::NotFound => String::new(),
        Err(err) => return Err(format!("读取 options.txt 失败: {err}")),
    };
    let merged = merge_options_text(&existing, &settings.option_pairs());
    fs::write(&path, merged).map_err(|err| format!("写入 options.txt 失败: {err}"))
}

pub(crate) fn merge_options_text(existing: &str, updates: &[(String, String)]) -> String {
    let existing = existing.strip_prefix('\u{feff}').unwrap_or(existing);
    if existing.trim().is_empty() {
        return format_pairs(updates);
    }

    let mut seen = HashSet::new();
    let mut out = String::new();
    for line in existing.lines() {
        if let Some(key) = option_key(line) {
            if let Some((_, value)) = updates.iter().find(|(candidate, _)| candidate == key) {
                out.push_str(key);
                out.push(':');
                out.push_str(value);
                out.push('\n');
                seen.insert(key.to_string());
                continue;
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    for (key, value) in updates {
        if !seen.contains(key) {
            out.push_str(key);
            out.push(':');
            out.push_str(value);
            out.push('\n');
        }
    }
    out
}

fn format_pairs(updates: &[(String, String)]) -> String {
    let mut out = String::new();
    for (key, value) in updates {
        out.push_str(key);
        out.push(':');
        out.push_str(value);
        out.push('\n');
    }
    out
}

fn option_key(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let (key, _) = trimmed.split_once(':')?;
    if key.is_empty()
        || !key
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '.')
    {
        return None;
    }
    Some(key)
}
