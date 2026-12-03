use std::fs;
use std::path::PathBuf;

use super::{
    ChatVisibility, CloudsMode, GameUserSettings, GraphicsMode, NarratorMode, ParticleMode,
    apply_to_game_dir, assign_instance_settings, build_view, effective_settings, load_global,
    save_global,
};
use crate::game_settings::options::merge_options_text;
use crate::models::{CreateInstanceRequest, InstanceProfile, ModLoader};

fn pair_value(settings: &GameUserSettings, key: &str) -> String {
    settings
        .option_pairs()
        .into_iter()
        .find(|(candidate, _)| candidate == key)
        .map(|(_, value)| value)
        .unwrap_or_else(|| panic!("missing option key {key}"))
}

fn sample_profile(inherit: bool, custom: Option<GameUserSettings>) -> InstanceProfile {
    InstanceProfile {
        id: "sample".to_string(),
        name: "Sample".to_string(),
        minecraft_version: "1.21.4".to_string(),
        loader: ModLoader::Vanilla,
        loader_version: String::new(),
        memory_mb: 4096,
        java_path: None,
        game_dir: "instances/sample".to_string(),
        created_at: 1,
        inherit_game_settings: inherit,
        game_settings: custom,
    }
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "tmcl_game_settings_{name}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn empty_settings_json_uses_vanilla_defaults() {
    let settings: GameUserSettings = serde_json::from_str("{}").unwrap();
    assert_eq!(settings, GameUserSettings::default());
    assert_eq!(pair_value(&settings, "lang"), "zh_cn");
    assert_eq!(pair_value(&settings, "fov"), "0.0");
    assert_eq!(pair_value(&settings, "gamma"), "0.5");
    assert_eq!(pair_value(&settings, "graphicsMode"), "1");
    assert_eq!(pair_value(&settings, "fancyGraphics"), "true");
    assert_eq!(pair_value(&settings, "renderClouds"), "\"true\"");
    assert_eq!(pair_value(&settings, "soundCategory_master"), "1.0");
    assert_eq!(pair_value(&settings, "mouseSensitivity"), "0.5");
    assert_eq!(pair_value(&settings, "overrideWidth"), "0");
    assert_eq!(settings.option_pairs().len(), 36);
}

#[test]
fn partial_json_keeps_unspecified_defaults() {
    let settings: GameUserSettings = serde_json::from_str(r#"{"fullscreen":true}"#).unwrap();
    assert!(settings.fullscreen);
    assert_eq!(settings.render_distance, 12);
    assert_eq!(settings.lang, "zh_cn");
}

#[test]
fn out_of_range_values_are_clamped() {
    let settings: GameUserSettings = serde_json::from_str(
        r#"{
            "renderDistance": 999,
            "simulationDistance": 1,
            "fov": 1,
            "maxFps": 10000,
            "brightness": 500,
            "guiScale": 9,
            "lang": "ZH_CN",
            "windowWidth": 100,
            "windowHeight": 0
        }"#,
    )
    .unwrap();
    assert_eq!(settings.render_distance, 32);
    assert_eq!(settings.simulation_distance, 5);
    assert_eq!(settings.fov, 30);
    assert_eq!(settings.max_fps, 260);
    assert_eq!(settings.brightness, 100);
    assert_eq!(settings.gui_scale, 4);
    assert_eq!(settings.lang, "zh_cn");
    assert_eq!(settings.window_width, 0);
    assert_eq!(settings.window_height, 0);
}

#[test]
fn invalid_language_falls_back_to_zh_cn() {
    let settings: GameUserSettings = serde_json::from_str(r#"{"lang":"english"}"#).unwrap();
    assert_eq!(settings.lang, "zh_cn");
}

#[test]
fn custom_settings_roundtrip_without_dropping_fields() {
    let custom = GameUserSettings {
        lang: "en_us".to_string(),
        render_distance: 8,
        simulation_distance: 6,
        max_fps: 60,
        enable_vsync: false,
        fullscreen: true,
        fov: 90,
        gui_scale: 2,
        brightness: 80,
        graphics_mode: GraphicsMode::Fast,
        smooth_lighting: false,
        clouds: CloudsMode::Off,
        particles: ParticleMode::Minimal,
        entity_shadows: false,
        mipmap_levels: 1,
        biome_blend: 0,
        sound_master: 20,
        sound_music: 40,
        sound_record: 40,
        sound_weather: 40,
        sound_block: 40,
        sound_hostile: 40,
        sound_neutral: 40,
        sound_player: 40,
        sound_ambient: 40,
        sound_voice: 40,
        mouse_sensitivity: 30,
        auto_jump: false,
        show_subtitles: true,
        force_unicode_font: true,
        narrator: NarratorMode::Chat,
        chat_visibility: ChatVisibility::Hidden,
        pause_on_lost_focus: false,
        window_width: 1280,
        window_height: 720,
    };
    let json = serde_json::to_value(&custom).unwrap();
    let restored: GameUserSettings = serde_json::from_value(json).unwrap();
    assert_eq!(restored, custom);
    assert_eq!(pair_value(&custom, "fov"), "0.5");
    assert_eq!(pair_value(&custom, "graphicsMode"), "0");
    assert_eq!(pair_value(&custom, "fancyGraphics"), "false");
    assert_eq!(pair_value(&custom, "renderClouds"), "\"false\"");
    assert_eq!(pair_value(&custom, "particles"), "2");
    assert_eq!(pair_value(&custom, "narrator"), "2");
    assert_eq!(pair_value(&custom, "chatVisibility"), "2");
    assert_eq!(pair_value(&custom, "gamma"), "0.8");
    assert_eq!(pair_value(&custom, "overrideWidth"), "1280");
    assert_eq!(pair_value(&custom, "overrideHeight"), "720");
}

#[test]
fn option_values_do_not_break_the_line_format() {
    let mut settings = GameUserSettings::default();
    settings.fov = 30;
    settings.clouds = CloudsMode::Fast;
    settings.graphics_mode = GraphicsMode::Fabulous;
    for (key, value) in settings.option_pairs() {
        assert!(!key.contains(':') && !key.contains('\n'), "{key}");
        assert!(!value.contains('\n') && !value.contains('\r'), "{value}");
    }
    assert_eq!(pair_value(&settings, "fov"), "-1.0");
    assert_eq!(pair_value(&settings, "renderClouds"), "\"fast\"");
    assert_eq!(pair_value(&settings, "graphicsMode"), "2");
    assert_eq!(pair_value(&settings, "fancyGraphics"), "true");
}

#[test]
fn normalized_is_idempotent() {
    let once = GameUserSettings {
        render_distance: 1_000,
        lang: " EN_US ".to_string(),
        window_width: 10,
        window_height: 800,
        ..GameUserSettings::default()
    }
    .normalized();
    assert_eq!(once.clone().normalized(), once);
    assert_eq!(once.lang, "en_us");
    assert_eq!(once.window_width, 320);
    assert_eq!(once.window_height, 800);
}

#[test]
fn merge_preserves_unmanaged_lines_and_is_stable() {
    let existing = "\u{feff}version:3955\nkey_key.attack:key.mouse.left\nrenderDistance:8\n\nlastServer:play.example.com:25565\n";
    let updates = GameUserSettings::default().option_pairs();
    let merged = merge_options_text(existing, &updates);
    let again = merge_options_text(&merged, &updates);
    assert_eq!(again, merged);
    let lines: Vec<_> = merged.lines().collect();
    assert_eq!(lines[0], "version:3955");
    assert_eq!(lines[1], "key_key.attack:key.mouse.left");
    assert_eq!(lines[2], "renderDistance:12");
    assert_eq!(lines[3], "");
    assert_eq!(lines[4], "lastServer:play.example.com:25565");
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.starts_with("renderDistance:"))
            .count(),
        1
    );
    assert!(lines.iter().any(|line| *line == "lang:zh_cn"));
    assert!(!merged.starts_with('\u{feff}'));
}

#[test]
fn apply_writes_options_without_dropping_existing_keys() {
    let dir = temp_dir("apply");
    fs::write(dir.join("options.txt"), "version:1\nrenderDistance:4\n").unwrap();
    apply_to_game_dir(&dir, &GameUserSettings::default()).unwrap();
    let text = fs::read_to_string(dir.join("options.txt")).unwrap();
    assert!(text.lines().next().unwrap() == "version:1");
    assert!(text.contains("renderDistance:12\n"));
    assert_eq!(
        text.lines()
            .filter(|line| line.starts_with("renderDistance:"))
            .count(),
        1
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn global_settings_file_roundtrip() {
    let dir = temp_dir("global");
    assert_eq!(load_global(&dir), GameUserSettings::default());
    let mut settings = GameUserSettings::default();
    settings.fullscreen = true;
    settings.max_fps = 260;
    save_global(&dir, &settings).unwrap();
    assert_eq!(load_global(&dir).fullscreen, true);
    assert_eq!(load_global(&dir).max_fps, 260);
    fs::write(dir.join("game_settings.json"), "{not json").unwrap();
    assert_eq!(load_global(&dir), GameUserSettings::default());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn inheritance_uses_global_until_opt_out() {
    let global = GameUserSettings::default();
    let mut custom = global.clone();
    custom.render_distance = 24;
    let inheriting = sample_profile(true, Some(custom.clone()));
    assert_eq!(effective_settings(&inheriting, &global).render_distance, 12);

    let independent = sample_profile(false, Some(custom.clone()));
    assert_eq!(
        effective_settings(&independent, &global).render_distance,
        24
    );

    let missing_custom = sample_profile(false, None);
    assert_eq!(
        effective_settings(&missing_custom, &global).render_distance,
        12
    );
}

#[test]
fn opting_out_snapshots_global_and_opting_in_keeps_the_copy() {
    let global = GameUserSettings::default();
    let mut profile = sample_profile(true, None);
    let written = assign_instance_settings(&mut profile, &global, false, None);
    assert!(!profile.inherit_game_settings);
    assert_eq!(profile.game_settings.as_ref(), Some(&written));
    assert_eq!(written.render_distance, 12);

    let mut edited = written.clone();
    edited.fov = 100;
    let written = assign_instance_settings(&mut profile, &global, false, Some(edited));
    assert_eq!(written.fov, 100);
    assert_eq!(profile.game_settings.as_ref().unwrap().fov, 100);

    let written = assign_instance_settings(&mut profile, &global, true, None);
    assert!(profile.inherit_game_settings);
    assert_eq!(written.fov, 70);
    assert_eq!(profile.game_settings.as_ref().unwrap().fov, 100);
    let view = build_view(&profile, &global);
    assert!(view.inherit);
    assert_eq!(view.effective.fov, 70);
    assert_eq!(view.custom.unwrap().fov, 100);
}

#[test]
fn legacy_instance_and_create_request_inherit_by_default() {
    let profile: InstanceProfile = serde_json::from_str(
        r#"{
            "id":"legacy",
            "name":"Legacy",
            "minecraftVersion":"1.21.4",
            "loader":"vanilla",
            "loaderVersion":"",
            "memoryMb":4096,
            "javaPath":null,
            "gameDir":"C:/games/legacy",
            "createdAt":1
        }"#,
    )
    .unwrap();
    assert!(profile.inherit_game_settings);
    assert!(profile.game_settings.is_none());

    let request: CreateInstanceRequest = serde_json::from_str(
        r#"{
            "name":"A",
            "minecraftVersion":"1.21.1",
            "loader":"fabric",
            "loaderVersion":null,
            "memoryMb":null
        }"#,
    )
    .unwrap();
    assert!(request.inherit_game_settings);

    let request: CreateInstanceRequest = serde_json::from_str(
        r#"{
            "name":"A",
            "minecraftVersion":"1.21.1",
            "loader":"fabric",
            "loaderVersion":null,
            "memoryMb":null,
            "inheritGameSettings":false
        }"#,
    )
    .unwrap();
    assert!(!request.inherit_game_settings);
}
