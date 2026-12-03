import type { InstanceProfile } from "@/types/launcher";

export type GraphicsMode = "fast" | "fancy" | "fabulous";
export type CloudsMode = "off" | "fast" | "fancy";
export type ParticleMode = "all" | "decreased" | "minimal";
export type ChatVisibility = "shown" | "commands" | "hidden";
export type NarratorMode = "off" | "all" | "chat" | "system";

/** 与 Rust `GameUserSettings` 对齐的基础游戏内用户设置。 */
export interface GameUserSettings {
  lang: string;
  renderDistance: number;
  simulationDistance: number;
  maxFps: number;
  enableVsync: boolean;
  fullscreen: boolean;
  fov: number;
  guiScale: number;
  brightness: number;
  graphicsMode: GraphicsMode;
  smoothLighting: boolean;
  clouds: CloudsMode;
  particles: ParticleMode;
  entityShadows: boolean;
  mipmapLevels: number;
  biomeBlend: number;
  soundMaster: number;
  soundMusic: number;
  soundRecord: number;
  soundWeather: number;
  soundBlock: number;
  soundHostile: number;
  soundNeutral: number;
  soundPlayer: number;
  soundAmbient: number;
  soundVoice: number;
  mouseSensitivity: number;
  autoJump: boolean;
  showSubtitles: boolean;
  forceUnicodeFont: boolean;
  narrator: NarratorMode;
  chatVisibility: ChatVisibility;
  pauseOnLostFocus: boolean;
  windowWidth: number;
  windowHeight: number;
}

export interface GlobalGameSettingsUpdate {
  settings: GameUserSettings;
  appliedInstanceCount: number;
  failedInstances: string[];
}

export interface InstanceGameSettingsView {
  instanceId: string;
  inherit: boolean;
  effective: GameUserSettings;
  custom: GameUserSettings | null;
}

export interface UpdateInstanceGameSettingsRequest {
  instanceId: string;
  inherit: boolean;
  settings?: GameUserSettings | null;
}

export interface InstanceGameSettingsUpdate {
  instance: InstanceProfile;
  view: InstanceGameSettingsView;
}
