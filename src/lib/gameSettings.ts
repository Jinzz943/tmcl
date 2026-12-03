import type {
  ChatVisibility,
  CloudsMode,
  GameUserSettings,
  GraphicsMode,
  NarratorMode,
  ParticleMode,
} from "@/types/gameSettings";

/** 与 Rust `GameUserSettings::default` 保持一致。 */
export const DEFAULT_GAME_SETTINGS: GameUserSettings = {
  lang: "zh_cn",
  renderDistance: 12,
  simulationDistance: 12,
  maxFps: 120,
  enableVsync: true,
  fullscreen: false,
  fov: 70,
  guiScale: 0,
  brightness: 50,
  graphicsMode: "fancy",
  smoothLighting: true,
  clouds: "fancy",
  particles: "all",
  entityShadows: true,
  mipmapLevels: 4,
  biomeBlend: 2,
  soundMaster: 100,
  soundMusic: 100,
  soundRecord: 100,
  soundWeather: 100,
  soundBlock: 100,
  soundHostile: 100,
  soundNeutral: 100,
  soundPlayer: 100,
  soundAmbient: 100,
  soundVoice: 100,
  mouseSensitivity: 50,
  autoJump: true,
  showSubtitles: false,
  forceUnicodeFont: false,
  narrator: "off",
  chatVisibility: "shown",
  pauseOnLostFocus: true,
  windowWidth: 0,
  windowHeight: 0,
};

export const LANGUAGE_OPTIONS = [
  { value: "zh_cn", label: "简体中文" },
  { value: "zh_tw", label: "繁体中文" },
  { value: "en_us", label: "English (US)" },
  { value: "en_gb", label: "English (UK)" },
  { value: "ja_jp", label: "日本語" },
  { value: "ko_kr", label: "한국어" },
  { value: "ru_ru", label: "Русский" },
  { value: "de_de", label: "Deutsch" },
  { value: "fr_fr", label: "Français" },
  { value: "es_es", label: "Español" },
  { value: "pt_br", label: "Português (Brasil)" },
] as const;

export const GRAPHICS_MODE_OPTIONS: { value: GraphicsMode; label: string }[] = [
  { value: "fast", label: "流畅" },
  { value: "fancy", label: "高品质" },
  { value: "fabulous", label: "极佳" },
];

export const CLOUDS_OPTIONS: { value: CloudsMode; label: string }[] = [
  { value: "off", label: "关闭" },
  { value: "fast", label: "快速" },
  { value: "fancy", label: "高品质" },
];

export const PARTICLE_OPTIONS: { value: ParticleMode; label: string }[] = [
  { value: "all", label: "全部" },
  { value: "decreased", label: "减少" },
  { value: "minimal", label: "最少" },
];

export const GUI_SCALE_OPTIONS = [
  { value: 0, label: "自动" },
  { value: 1, label: "小" },
  { value: 2, label: "中" },
  { value: 3, label: "大" },
  { value: 4, label: "更大" },
];

export const NARRATOR_OPTIONS: { value: NarratorMode; label: string }[] = [
  { value: "off", label: "关闭" },
  { value: "all", label: "全部" },
  { value: "chat", label: "聊天" },
  { value: "system", label: "系统" },
];

export const CHAT_VISIBILITY_OPTIONS: {
  value: ChatVisibility;
  label: string;
}[] = [
  { value: "shown", label: "显示" },
  { value: "commands", label: "仅命令" },
  { value: "hidden", label: "隐藏" },
];

export const SOUND_FIELDS = [
  { key: "soundMaster", label: "主音量" },
  { key: "soundMusic", label: "音乐" },
  { key: "soundRecord", label: "唱片机" },
  { key: "soundWeather", label: "天气" },
  { key: "soundBlock", label: "方块" },
  { key: "soundHostile", label: "敌对生物" },
  { key: "soundNeutral", label: "友好生物" },
  { key: "soundPlayer", label: "玩家" },
  { key: "soundAmbient", label: "环境" },
  { key: "soundVoice", label: "语音" },
] as const;

export type SoundFieldKey = (typeof SOUND_FIELDS)[number]["key"];

const GRAPHICS_VALUES: readonly GraphicsMode[] = ["fast", "fancy", "fabulous"];
const CLOUDS_VALUES: readonly CloudsMode[] = ["off", "fast", "fancy"];
const PARTICLE_VALUES: readonly ParticleMode[] = [
  "all",
  "decreased",
  "minimal",
];
const NARRATOR_VALUES: readonly NarratorMode[] = [
  "off",
  "all",
  "chat",
  "system",
];
const CHAT_VALUES: readonly ChatVisibility[] = ["shown", "commands", "hidden"];

function clamp(
  value: number,
  min: number,
  max: number,
  fallback: number,
): number {
  if (!Number.isFinite(value)) return fallback;
  return Math.min(max, Math.max(min, Math.round(value)));
}

function oneOf<T extends string>(
  value: unknown,
  allowed: readonly T[],
  fallback: T,
): T {
  return typeof value === "string" && allowed.includes(value as T)
    ? (value as T)
    : fallback;
}

function asBool(value: unknown, fallback: boolean): boolean {
  return typeof value === "boolean" ? value : fallback;
}

export function normalizeLang(lang: string): string {
  const lowered = lang.trim().toLowerCase();
  if (
    lowered.length > 0 &&
    lowered.length <= 16 &&
    lowered.includes("_") &&
    /^[a-z0-9_]+$/.test(lowered)
  ) {
    return lowered;
  }
  return "zh_cn";
}

export function normalizeGameSettings(
  input: Partial<GameUserSettings> | null | undefined,
): GameUserSettings {
  const source = input ?? {};
  let windowWidth =
    source.windowWidth === 0
      ? 0
      : clamp(Number(source.windowWidth), 320, 16384, 0);
  let windowHeight =
    source.windowHeight === 0
      ? 0
      : clamp(Number(source.windowHeight), 240, 8640, 0);
  if (windowWidth === 0 || windowHeight === 0) {
    windowWidth = 0;
    windowHeight = 0;
  }

  return {
    lang: normalizeLang(
      typeof source.lang === "string"
        ? source.lang
        : DEFAULT_GAME_SETTINGS.lang,
    ),
    renderDistance: clamp(Number(source.renderDistance), 2, 32, 12),
    simulationDistance: clamp(Number(source.simulationDistance), 5, 32, 12),
    maxFps: clamp(Number(source.maxFps), 10, 260, 120),
    enableVsync: asBool(source.enableVsync, true),
    fullscreen: asBool(source.fullscreen, false),
    fov: clamp(Number(source.fov), 30, 110, 70),
    guiScale: clamp(Number(source.guiScale), 0, 4, 0),
    brightness: clamp(Number(source.brightness), 0, 100, 50),
    graphicsMode: oneOf(source.graphicsMode, GRAPHICS_VALUES, "fancy"),
    smoothLighting: asBool(source.smoothLighting, true),
    clouds: oneOf(source.clouds, CLOUDS_VALUES, "fancy"),
    particles: oneOf(source.particles, PARTICLE_VALUES, "all"),
    entityShadows: asBool(source.entityShadows, true),
    mipmapLevels: clamp(Number(source.mipmapLevels), 0, 4, 4),
    biomeBlend: clamp(Number(source.biomeBlend), 0, 7, 2),
    soundMaster: clamp(Number(source.soundMaster), 0, 100, 100),
    soundMusic: clamp(Number(source.soundMusic), 0, 100, 100),
    soundRecord: clamp(Number(source.soundRecord), 0, 100, 100),
    soundWeather: clamp(Number(source.soundWeather), 0, 100, 100),
    soundBlock: clamp(Number(source.soundBlock), 0, 100, 100),
    soundHostile: clamp(Number(source.soundHostile), 0, 100, 100),
    soundNeutral: clamp(Number(source.soundNeutral), 0, 100, 100),
    soundPlayer: clamp(Number(source.soundPlayer), 0, 100, 100),
    soundAmbient: clamp(Number(source.soundAmbient), 0, 100, 100),
    soundVoice: clamp(Number(source.soundVoice), 0, 100, 100),
    mouseSensitivity: clamp(Number(source.mouseSensitivity), 0, 100, 50),
    autoJump: asBool(source.autoJump, true),
    showSubtitles: asBool(source.showSubtitles, false),
    forceUnicodeFont: asBool(source.forceUnicodeFont, false),
    narrator: oneOf(source.narrator, NARRATOR_VALUES, "off"),
    chatVisibility: oneOf(source.chatVisibility, CHAT_VALUES, "shown"),
    pauseOnLostFocus: asBool(source.pauseOnLostFocus, true),
    windowWidth,
    windowHeight,
  };
}

export function gameSettingsEqual(
  left: GameUserSettings,
  right: GameUserSettings,
): boolean {
  return (
    Object.keys(DEFAULT_GAME_SETTINGS) as (keyof GameUserSettings)[]
  ).every((key) => left[key] === right[key]);
}

export function languageLabel(lang: string): string {
  return LANGUAGE_OPTIONS.find((item) => item.value === lang)?.label ?? lang;
}

export function graphicsModeLabel(mode: GraphicsMode): string {
  return (
    GRAPHICS_MODE_OPTIONS.find((item) => item.value === mode)?.label ?? mode
  );
}

export function guiScaleLabel(scale: number): string {
  return (
    GUI_SCALE_OPTIONS.find((item) => item.value === scale)?.label ??
    String(scale)
  );
}

export function formatMaxFps(maxFps: number): string {
  return maxFps >= 260 ? "无限制" : `${maxFps} FPS`;
}

export function formatBiomeBlend(value: number): string {
  return value <= 0 ? "关闭" : String(value * 2);
}

export function describeGameSettings(
  settings: GameUserSettings,
): { label: string; value: string }[] {
  return [
    { label: "语言", value: languageLabel(settings.lang) },
    { label: "视距", value: `${settings.renderDistance} 区块` },
    { label: "模拟距离", value: `${settings.simulationDistance} 区块` },
    { label: "最高帧率", value: formatMaxFps(settings.maxFps) },
    { label: "垂直同步", value: settings.enableVsync ? "开启" : "关闭" },
    { label: "显示", value: settings.fullscreen ? "全屏" : "窗口" },
    { label: "视野", value: `${settings.fov}°` },
    { label: "画质", value: graphicsModeLabel(settings.graphicsMode) },
    { label: "界面缩放", value: guiScaleLabel(settings.guiScale) },
    { label: "主音量", value: `${settings.soundMaster}%` },
    {
      label: "窗口大小",
      value:
        settings.windowWidth > 0
          ? `${settings.windowWidth}×${settings.windowHeight}`
          : "游戏默认",
    },
  ];
}
