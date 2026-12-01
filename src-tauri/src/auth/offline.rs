use crate::auth::{
    format_hyphenated_uuid, unix_now_secs, AccountKind, AccountProfile, AuthError,
};

/// Standard 32-hex placeholder token accepted by all Minecraft versions in offline mode.
pub const OFFLINE_ACCESS_TOKEN_PLACEHOLDER: &str = "00000000000000000000000000000000";

/// Generates a deterministic RFC 4122 Version 3 (MD5) UUID identical to Java's
/// `UUID.nameUUIDFromBytes(("OfflinePlayer:" + username).getBytes(StandardCharsets.UTF_8))`.
pub fn generate_offline_uuid(username: &str) -> String {
    let input = format!("OfflinePlayer:{username}");
    let mut bytes = md5::compute(input.as_bytes()).0;

    // Set version to 3 (MD5 name-based) in upper nibble of byte 6
    bytes[6] = (bytes[6] & 0x0f) | 0x30;
    // Set variant to RFC 4122 (10xxxxxx) in byte 8
    bytes[8] = (bytes[8] & 0x3f) | 0x80;

    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3],
        bytes[4], bytes[5],
        bytes[6], bytes[7],
        bytes[8], bytes[9],
        bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

pub fn validate_offline_username(username: &str) -> Result<String, AuthError> {
    let trimmed = username.trim();
    if trimmed.is_empty() {
        return Err(AuthError::InvalidInput("玩家用户名不能为空".to_string()));
    }
    if trimmed.len() > 32 {
        return Err(AuthError::InvalidInput(
            "离线玩家用户名长度不能超过 32 个字符".to_string(),
        ));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(AuthError::InvalidInput(
            "玩家用户名不能包含控制字符".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

/// Creates an Offline Mode account using deterministic MD5 UUID v3 (or an optional custom UUID).
pub fn create_offline_account(
    username: &str,
    custom_uuid: Option<&str>,
) -> Result<AccountProfile, AuthError> {
    let clean_name = validate_offline_username(username)?;
    let uuid = match custom_uuid.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => format_hyphenated_uuid(raw)?,
        None => generate_offline_uuid(&clean_name),
    };

    let now = unix_now_secs();
    Ok(AccountProfile {
        id: format!("offline-{}", uuid::Uuid::new_v4().simple()),
        kind: AccountKind::Offline,
        username: clean_name,
        uuid,
        access_token: OFFLINE_ACCESS_TOKEN_PLACEHOLDER.to_string(),
        xuid: None,
        refresh_token: None,
        client_token: None,
        client_id: None,
        api_url: None,
        server_name: None,
        prefetched_meta_b64: None,
        skin: None,
        cape: None,
        has_game_ownership: false,
        expires_at: None,
        created_at: now,
        last_used_at: now,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_uuid_matches_java_name_uuid_from_bytes() {
        // Verified against Java UUID.nameUUIDFromBytes("OfflinePlayer:<name>".getBytes(UTF_8))
        assert_eq!(
            generate_offline_uuid("Steve"),
            "5627dd98-e6be-3c21-b8a8-e92344183641"
        );
        assert_eq!(
            generate_offline_uuid("Alex"),
            "36532b5e-c442-3dbb-a24c-c7e55d0f979a"
        );
        assert_eq!(
            generate_offline_uuid("Notch"),
            "b50ad385-829d-3141-a216-7e7d7539ba7f"
        );
    }

    #[test]
    fn create_offline_account_populates_placeholder_token() {
        let account = create_offline_account("Steve", None).expect("valid offline account");
        assert_eq!(account.username, "Steve");
        assert_eq!(account.uuid, "5627dd98-e6be-3c21-b8a8-e92344183641");
        assert_eq!(account.access_token, OFFLINE_ACCESS_TOKEN_PLACEHOLDER);
        assert_eq!(account.kind, AccountKind::Offline);
    }
}
