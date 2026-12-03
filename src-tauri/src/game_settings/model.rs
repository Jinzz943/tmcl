//! 基础游戏内用户设置。
//!
//! 这些字段对应 Minecraft `options.txt` 里玩家可直接感知的选项（语言、画面、声音、界面）。
//! 按键绑定、资源包等未列出的项目不在管理范围内，写入时会原样保留。

use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphicsMode {
    Fast,
    Fancy,
    Fabulous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CloudsMode {
    Off,
    Fast,
    Fancy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ParticleMode {
    All,
    Decreased,
    Minimal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChatVisibility {
    Shown,
    Commands,
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NarratorMode {
    Off,
    All,
    Chat,
    System,
}

macro_rules! define_game_user_settings {
    ($($field:ident : $ty:ty = $default:expr,)*) => {
        #[derive(Debug, Clone, PartialEq, Eq, Serialize)]
        #[serde(rename_all = "camelCase")]
        pub struct GameUserSettings {
            $(pub $field: $ty,)*
        }

        impl Default for GameUserSettings {
            fn default() -> Self {
                Self {
                    $($field: $default,)*
                }
            }
        }

        #[derive(Debug, Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct GameUserSettingsPatch {
            $(
                #[serde(default)]
                $field: Option<$ty>,
            )*
        }

        impl<'de> Deserialize<'de> for GameUserSettings {
            fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
            where
                D: Deserializer<'de>,
            {
                let patch = GameUserSettingsPatch::deserialize(deserializer)?;
                let mut settings = Self::default();
                $(
                    if let Some(value) = patch.$field {
                        settings.$field = value;
                    }
                )*
                Ok(settings.normalized())
            }
        }
    };
}

define_game_user_settings! {
    lang: String = "zh_cn".to_string(),
    render_distance: u32 = 12,
    simulation_distance: u32 = 12,
    max_fps: u32 = 120,
    enable_vsync: bool = true,
    fullscreen: bool = false,
    fov: u32 = 70,
    gui_scale: u32 = 0,
    brightness: u32 = 50,
    graphics_mode: GraphicsMode = GraphicsMode::Fancy,
    smooth_lighting: bool = true,
    clouds: CloudsMode = CloudsMode::Fancy,
    particles: ParticleMode = ParticleMode::All,
    entity_shadows: bool = true,
    mipmap_levels: u32 = 4,
    biome_blend: u32 = 2,
    sound_master: u32 = 100,
    sound_music: u32 = 100,
    sound_record: u32 = 100,
    sound_weather: u32 = 100,
    sound_block: u32 = 100,
    sound_hostile: u32 = 100,
    sound_neutral: u32 = 100,
    sound_player: u32 = 100,
    sound_ambient: u32 = 100,
    sound_voice: u32 = 100,
    mouse_sensitivity: u32 = 50,
    auto_jump: bool = true,
    show_subtitles: bool = false,
    force_unicode_font: bool = false,
    narrator: NarratorMode = NarratorMode::Off,
    chat_visibility: ChatVisibility = ChatVisibility::Shown,
    pause_on_lost_focus: bool = true,
    window_width: u32 = 0,
    window_height: u32 = 0,
}

impl GameUserSettings {
    /// 把数值收束到 Minecraft 能接受的范围。重复调用结果不变。
    pub fn normalized(mut self) -> Self {
        self.lang = normalize_lang(&self.lang);
        self.render_distance = self.render_distance.clamp(2, 32);
        self.simulation_distance = self.simulation_distance.clamp(5, 32);
        self.max_fps = self.max_fps.clamp(10, 260);
        self.fov = self.fov.clamp(30, 110);
        self.gui_scale = self.gui_scale.clamp(0, 4);
        self.brightness = self.brightness.clamp(0, 100);
        self.mipmap_levels = self.mipmap_levels.clamp(0, 4);
        self.biome_blend = self.biome_blend.clamp(0, 7);
        self.mouse_sensitivity = self.mouse_sensitivity.clamp(0, 100);

        for sound in [
            &mut self.sound_master,
            &mut self.sound_music,
            &mut self.sound_record,
            &mut self.sound_weather,
            &mut self.sound_block,
            &mut self.sound_hostile,
            &mut self.sound_neutral,
            &mut self.sound_player,
            &mut self.sound_ambient,
            &mut self.sound_voice,
        ] {
            *sound = (*sound).clamp(0, 100);
        }

        self.window_width = normalize_window_edge(self.window_width, 320, 16384);
        self.window_height = normalize_window_edge(self.window_height, 240, 8640);
        if self.window_width == 0 || self.window_height == 0 {
            self.window_width = 0;
            self.window_height = 0;
        }
        self
    }

    /// 生成要合并进 `options.txt` 的键值。键的顺序稳定，值不含换行。
    pub fn option_pairs(&self) -> Vec<(String, String)> {
        let settings = self.clone().normalized();
        let mut pairs = Vec::with_capacity(36);
        pairs.push(("lang".to_string(), settings.lang.clone()));
        pairs.push((
            "renderDistance".to_string(),
            settings.render_distance.to_string(),
        ));
        pairs.push((
            "simulationDistance".to_string(),
            settings.simulation_distance.to_string(),
        ));
        pairs.push(("maxFps".to_string(), settings.max_fps.to_string()));
        pairs.push(("enableVsync".to_string(), bool_str(settings.enable_vsync)));
        pairs.push(("fullscreen".to_string(), bool_str(settings.fullscreen)));
        pairs.push((
            "fov".to_string(),
            format_decimal(fov_to_option(settings.fov)),
        ));
        pairs.push(("guiScale".to_string(), settings.gui_scale.to_string()));
        pairs.push((
            "gamma".to_string(),
            format_decimal(settings.brightness as f64 / 100.0),
        ));
        pairs.push((
            "graphicsMode".to_string(),
            graphics_mode_index(settings.graphics_mode).to_string(),
        ));
        pairs.push((
            "fancyGraphics".to_string(),
            bool_str(settings.graphics_mode != GraphicsMode::Fast),
        ));
        pairs.push(("ao".to_string(), bool_str(settings.smooth_lighting)));
        pairs.push(("renderClouds".to_string(), clouds_option(settings.clouds)));
        pairs.push((
            "particles".to_string(),
            particle_index(settings.particles).to_string(),
        ));
        pairs.push((
            "entityShadows".to_string(),
            bool_str(settings.entity_shadows),
        ));
        pairs.push((
            "mipmapLevels".to_string(),
            settings.mipmap_levels.to_string(),
        ));
        pairs.push((
            "biomeBlendRadius".to_string(),
            settings.biome_blend.to_string(),
        ));

        for (key, percent) in [
            ("soundCategory_master", settings.sound_master),
            ("soundCategory_music", settings.sound_music),
            ("soundCategory_record", settings.sound_record),
            ("soundCategory_weather", settings.sound_weather),
            ("soundCategory_block", settings.sound_block),
            ("soundCategory_hostile", settings.sound_hostile),
            ("soundCategory_neutral", settings.sound_neutral),
            ("soundCategory_player", settings.sound_player),
            ("soundCategory_ambient", settings.sound_ambient),
            ("soundCategory_voice", settings.sound_voice),
        ] {
            pairs.push((key.to_string(), format_decimal(percent as f64 / 100.0)));
        }

        pairs.push((
            "mouseSensitivity".to_string(),
            format_decimal(settings.mouse_sensitivity as f64 / 100.0),
        ));
        pairs.push(("autoJump".to_string(), bool_str(settings.auto_jump)));
        pairs.push((
            "showSubtitles".to_string(),
            bool_str(settings.show_subtitles),
        ));
        pairs.push((
            "forceUnicodeFont".to_string(),
            bool_str(settings.force_unicode_font),
        ));
        pairs.push((
            "narrator".to_string(),
            narrator_index(settings.narrator).to_string(),
        ));
        pairs.push((
            "chatVisibility".to_string(),
            chat_visibility_index(settings.chat_visibility).to_string(),
        ));
        pairs.push((
            "pauseOnLostFocus".to_string(),
            bool_str(settings.pause_on_lost_focus),
        ));
        pairs.push((
            "overrideWidth".to_string(),
            settings.window_width.to_string(),
        ));
        pairs.push((
            "overrideHeight".to_string(),
            settings.window_height.to_string(),
        ));
        pairs
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalGameSettingsUpdate {
    pub settings: GameUserSettings,
    pub applied_instance_count: u32,
    pub failed_instances: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceGameSettingsView {
    pub instance_id: String,
    pub inherit: bool,
    pub effective: GameUserSettings,
    pub custom: Option<GameUserSettings>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInstanceGameSettingsRequest {
    pub instance_id: String,
    pub inherit: bool,
    #[serde(default)]
    pub settings: Option<GameUserSettings>,
}

fn normalize_lang(lang: &str) -> String {
    let lowered = lang.trim().to_ascii_lowercase();
    let valid = !lowered.is_empty()
        && lowered.len() <= 16
        && lowered.contains('_')
        && lowered
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_');
    if valid { lowered } else { "zh_cn".to_string() }
}

fn normalize_window_edge(value: u32, min: u32, max: u32) -> u32 {
    if value == 0 { 0 } else { value.clamp(min, max) }
}

/// Minecraft 把视野存成相对 70° 的偏移：`(fov - 70) / 40`，范围约 -1.0 到 1.0。
fn fov_to_option(fov: u32) -> f64 {
    (f64::from(fov) - 70.0) / 40.0
}

fn format_decimal(value: f64) -> String {
    let rounded = (value * 10_000.0).round() / 10_000.0;
    let negative = rounded < 0.0;
    let scaled = (rounded.abs() * 10_000.0).round() as u32;
    let whole = scaled / 10_000;
    let frac = scaled % 10_000;
    let sign = if negative { "-" } else { "" };
    if frac == 0 {
        return format!("{sign}{whole}.0");
    }
    let mut frac_str = format!("{frac:04}");
    while frac_str.ends_with('0') {
        frac_str.pop();
    }
    format!("{sign}{whole}.{frac_str}")
}

fn bool_str(value: bool) -> String {
    if value {
        "true".to_string()
    } else {
        "false".to_string()
    }
}

fn graphics_mode_index(mode: GraphicsMode) -> u8 {
    match mode {
        GraphicsMode::Fast => 0,
        GraphicsMode::Fancy => 1,
        GraphicsMode::Fabulous => 2,
    }
}

fn clouds_option(mode: CloudsMode) -> String {
    match mode {
        CloudsMode::Off => "\"false\"".to_string(),
        CloudsMode::Fast => "\"fast\"".to_string(),
        CloudsMode::Fancy => "\"true\"".to_string(),
    }
}

fn particle_index(mode: ParticleMode) -> u8 {
    match mode {
        ParticleMode::All => 0,
        ParticleMode::Decreased => 1,
        ParticleMode::Minimal => 2,
    }
}

fn narrator_index(mode: NarratorMode) -> u8 {
    match mode {
        NarratorMode::Off => 0,
        NarratorMode::All => 1,
        NarratorMode::Chat => 2,
        NarratorMode::System => 3,
    }
}

fn chat_visibility_index(mode: ChatVisibility) -> u8 {
    match mode {
        ChatVisibility::Shown => 0,
        ChatVisibility::Commands => 1,
        ChatVisibility::Hidden => 2,
    }
}
