import { Badge } from "@/components/ui/badge";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Slider } from "@/components/ui/slider";
import { Switch } from "@/components/ui/switch";
import {
  CHAT_VISIBILITY_OPTIONS,
  CLOUDS_OPTIONS,
  formatBiomeBlend,
  formatMaxFps,
  GRAPHICS_MODE_OPTIONS,
  GUI_SCALE_OPTIONS,
  LANGUAGE_OPTIONS,
  NARRATOR_OPTIONS,
  PARTICLE_OPTIONS,
  SOUND_FIELDS,
  type SoundFieldKey,
} from "@/lib/gameSettings";
import { cn } from "@/lib/utils";
import type { GameUserSettings } from "@/types/gameSettings";

interface GameSettingsFormProps {
  settings: GameUserSettings;
  onChange: (settings: GameUserSettings) => void;
  disabled?: boolean;
  idPrefix: string;
}

export function GameSettingsForm({
  settings,
  onChange,
  disabled = false,
  idPrefix,
}: GameSettingsFormProps) {
  function patch(partial: Partial<GameUserSettings>) {
    onChange({ ...settings, ...partial });
  }

  function setSound(key: SoundFieldKey, value: number) {
    const next = { ...settings };
    next[key] = value;
    onChange(next);
  }

  const languageOptions = LANGUAGE_OPTIONS.some(
    (item) => item.value === settings.lang,
  )
    ? LANGUAGE_OPTIONS
    : [{ value: settings.lang, label: settings.lang }, ...LANGUAGE_OPTIONS];
  const customWindow = settings.windowWidth > 0 && settings.windowHeight > 0;

  return (
    <div
      className={cn("space-y-6", disabled && "pointer-events-none opacity-60")}
    >
      <Card>
        <CardHeader>
          <CardTitle className="text-base">画面</CardTitle>
          <CardDescription>
            视距、帧率、画质与窗口。1.18
            之前的版本会忽略模拟距离，更早的版本会把极佳画质当作高品质。
          </CardDescription>
        </CardHeader>
        <CardContent className="grid grid-cols-1 gap-5 md:grid-cols-2">
          <SliderField
            label="渲染距离"
            value={settings.renderDistance}
            min={2}
            max={32}
            step={1}
            display={`${settings.renderDistance} 区块`}
            disabled={disabled}
            onChange={(value) => patch({ renderDistance: value })}
          />
          <SliderField
            label="模拟距离"
            value={settings.simulationDistance}
            min={5}
            max={32}
            step={1}
            display={`${settings.simulationDistance} 区块`}
            disabled={disabled}
            onChange={(value) => patch({ simulationDistance: value })}
          />
          <SliderField
            label="最高帧率"
            description="260 表示不限制帧率，与游戏内滑块的最大值一致。"
            value={settings.maxFps}
            min={10}
            max={260}
            step={5}
            display={formatMaxFps(settings.maxFps)}
            disabled={disabled}
            onChange={(value) => patch({ maxFps: value })}
          />
          <SliderField
            label="视野"
            value={settings.fov}
            min={30}
            max={110}
            step={1}
            display={`${settings.fov}°`}
            disabled={disabled}
            onChange={(value) => patch({ fov: value })}
          />
          <SliderField
            label="亮度"
            value={settings.brightness}
            min={0}
            max={100}
            step={1}
            display={`${settings.brightness}%`}
            disabled={disabled}
            onChange={(value) => patch({ brightness: value })}
          />
          <SliderField
            label="Mipmap 级别"
            value={settings.mipmapLevels}
            min={0}
            max={4}
            step={1}
            display={String(settings.mipmapLevels)}
            disabled={disabled}
            onChange={(value) => patch({ mipmapLevels: value })}
          />
          <SliderField
            label="生物群系混合"
            value={settings.biomeBlend}
            min={0}
            max={7}
            step={1}
            display={formatBiomeBlend(settings.biomeBlend)}
            disabled={disabled}
            onChange={(value) => patch({ biomeBlend: value })}
          />
          <SelectField
            id={`${idPrefix}-gui-scale`}
            label="界面缩放"
            value={String(settings.guiScale)}
            disabled={disabled}
            onChange={(value) => patch({ guiScale: Number(value) })}
            options={GUI_SCALE_OPTIONS.map((item) => ({
              value: String(item.value),
              label: item.label,
            }))}
          />
          <SelectField
            id={`${idPrefix}-graphics`}
            label="画质"
            value={settings.graphicsMode}
            disabled={disabled}
            onChange={(value) =>
              patch({ graphicsMode: value as GameUserSettings["graphicsMode"] })
            }
            options={GRAPHICS_MODE_OPTIONS}
          />
          <SelectField
            id={`${idPrefix}-clouds`}
            label="云"
            value={settings.clouds}
            disabled={disabled}
            onChange={(value) =>
              patch({ clouds: value as GameUserSettings["clouds"] })
            }
            options={CLOUDS_OPTIONS}
          />
          <SelectField
            id={`${idPrefix}-particles`}
            label="粒子"
            value={settings.particles}
            disabled={disabled}
            onChange={(value) =>
              patch({ particles: value as GameUserSettings["particles"] })
            }
            options={PARTICLE_OPTIONS}
          />
          <div className="grid grid-cols-1 gap-3 md:col-span-2 sm:grid-cols-2">
            <SwitchField
              id={`${idPrefix}-vsync`}
              label="垂直同步"
              checked={settings.enableVsync}
              disabled={disabled}
              onCheckedChange={(checked) => patch({ enableVsync: checked })}
            />
            <SwitchField
              id={`${idPrefix}-fullscreen`}
              label="全屏"
              checked={settings.fullscreen}
              disabled={disabled}
              onCheckedChange={(checked) => patch({ fullscreen: checked })}
            />
            <SwitchField
              id={`${idPrefix}-ao`}
              label="平滑光照"
              checked={settings.smoothLighting}
              disabled={disabled}
              onCheckedChange={(checked) => patch({ smoothLighting: checked })}
            />
            <SwitchField
              id={`${idPrefix}-shadows`}
              label="实体阴影"
              checked={settings.entityShadows}
              disabled={disabled}
              onCheckedChange={(checked) => patch({ entityShadows: checked })}
            />
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle className="text-base">声音</CardTitle>
          <CardDescription>各项音量按 0% 到 100% 写入游戏。</CardDescription>
        </CardHeader>
        <CardContent className="grid grid-cols-1 gap-5 md:grid-cols-2">
          {SOUND_FIELDS.map((field) => (
            <SliderField
              key={field.key}
              label={field.label}
              value={settings[field.key]}
              min={0}
              max={100}
              step={5}
              display={`${settings[field.key]}%`}
              disabled={disabled}
              onChange={(value) => setSound(field.key, value)}
            />
          ))}
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle className="text-base">界面与操作</CardTitle>
          <CardDescription>
            语言、灵敏度、聊天和窗口大小。按键绑定不在这里修改。
          </CardDescription>
        </CardHeader>
        <CardContent className="grid grid-cols-1 gap-5 md:grid-cols-2">
          <SelectField
            id={`${idPrefix}-lang`}
            label="语言"
            value={settings.lang}
            disabled={disabled}
            onChange={(value) => patch({ lang: value })}
            options={languageOptions}
          />
          <SelectField
            id={`${idPrefix}-chat`}
            label="聊天显示"
            value={settings.chatVisibility}
            disabled={disabled}
            onChange={(value) =>
              patch({
                chatVisibility: value as GameUserSettings["chatVisibility"],
              })
            }
            options={CHAT_VISIBILITY_OPTIONS}
          />
          <SelectField
            id={`${idPrefix}-narrator`}
            label="旁白"
            value={settings.narrator}
            disabled={disabled}
            onChange={(value) =>
              patch({ narrator: value as GameUserSettings["narrator"] })
            }
            options={NARRATOR_OPTIONS}
          />
          <SliderField
            label="鼠标灵敏度"
            value={settings.mouseSensitivity}
            min={0}
            max={100}
            step={1}
            display={`${settings.mouseSensitivity}%`}
            disabled={disabled}
            onChange={(value) => patch({ mouseSensitivity: value })}
          />
          <div className="grid grid-cols-1 gap-3 md:col-span-2 sm:grid-cols-2">
            <SwitchField
              id={`${idPrefix}-auto-jump`}
              label="自动跳跃"
              description="与原版默认一致。关闭后需要自己按跳跃键。"
              checked={settings.autoJump}
              disabled={disabled}
              onCheckedChange={(checked) => patch({ autoJump: checked })}
            />
            <SwitchField
              id={`${idPrefix}-subtitles`}
              label="显示字幕"
              checked={settings.showSubtitles}
              disabled={disabled}
              onCheckedChange={(checked) => patch({ showSubtitles: checked })}
            />
            <SwitchField
              id={`${idPrefix}-unicode`}
              label="强制 Unicode 字体"
              checked={settings.forceUnicodeFont}
              disabled={disabled}
              onCheckedChange={(checked) =>
                patch({ forceUnicodeFont: checked })
              }
            />
            <SwitchField
              id={`${idPrefix}-pause`}
              label="失去焦点时暂停"
              checked={settings.pauseOnLostFocus}
              disabled={disabled}
              onCheckedChange={(checked) =>
                patch({ pauseOnLostFocus: checked })
              }
            />
          </div>

          <div className="space-y-3 rounded-lg border p-3 md:col-span-2">
            <SwitchField
              id={`${idPrefix}-window`}
              label="自定义窗口大小"
              description="关闭时使用游戏自己的默认窗口。全屏开启后，游戏会忽略这项。"
              checked={customWindow}
              disabled={disabled}
              onCheckedChange={(checked) => {
                if (checked) {
                  patch({
                    windowWidth: settings.windowWidth || 1280,
                    windowHeight: settings.windowHeight || 720,
                  });
                } else {
                  patch({ windowWidth: 0, windowHeight: 0 });
                }
              }}
            />
            {customWindow && (
              <div className="grid grid-cols-2 gap-3">
                <div className="space-y-2">
                  <Label htmlFor={`${idPrefix}-width`}>宽度</Label>
                  <Input
                    id={`${idPrefix}-width`}
                    type="number"
                    min={320}
                    max={16384}
                    value={settings.windowWidth}
                    disabled={disabled}
                    onChange={(event) => {
                      const parsed = Number.parseInt(event.target.value, 10);
                      if (Number.isNaN(parsed)) return;
                      patch({ windowWidth: parsed });
                    }}
                  />
                </div>
                <div className="space-y-2">
                  <Label htmlFor={`${idPrefix}-height`}>高度</Label>
                  <Input
                    id={`${idPrefix}-height`}
                    type="number"
                    min={240}
                    max={8640}
                    value={settings.windowHeight}
                    disabled={disabled}
                    onChange={(event) => {
                      const parsed = Number.parseInt(event.target.value, 10);
                      if (Number.isNaN(parsed)) return;
                      patch({ windowHeight: parsed });
                    }}
                  />
                </div>
              </div>
            )}
          </div>
        </CardContent>
      </Card>
    </div>
  );
}

function SliderField({
  label,
  description,
  value,
  min,
  max,
  step,
  display,
  disabled,
  onChange,
}: {
  label: string;
  description?: string;
  value: number;
  min: number;
  max: number;
  step: number;
  display: string;
  disabled?: boolean;
  onChange: (value: number) => void;
}) {
  return (
    <div className="space-y-3">
      <div className="flex items-start justify-between gap-3">
        <div className="space-y-0.5">
          <Label>{label}</Label>
          {description && (
            <p className="text-xs text-muted-foreground">{description}</p>
          )}
        </div>
        <Badge variant="secondary" className="shrink-0 font-mono">
          {display}
        </Badge>
      </div>
      <Slider
        min={min}
        max={max}
        step={step}
        value={[value]}
        disabled={disabled}
        onValueChange={([next]) => {
          if (typeof next === "number") onChange(next);
        }}
      />
    </div>
  );
}

function SelectField({
  id,
  label,
  value,
  options,
  disabled,
  onChange,
}: {
  id: string;
  label: string;
  value: string;
  options: readonly { value: string; label: string }[];
  disabled?: boolean;
  onChange: (value: string) => void;
}) {
  return (
    <div className="space-y-2">
      <Label htmlFor={id}>{label}</Label>
      <Select value={value} onValueChange={onChange} disabled={disabled}>
        <SelectTrigger id={id} className="w-full">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          {options.map((option) => (
            <SelectItem key={option.value} value={option.value}>
              {option.label}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    </div>
  );
}

function SwitchField({
  id,
  label,
  description,
  checked,
  disabled,
  onCheckedChange,
}: {
  id: string;
  label: string;
  description?: string;
  checked: boolean;
  disabled?: boolean;
  onCheckedChange: (checked: boolean) => void;
}) {
  return (
    <div className="flex items-center justify-between gap-3 rounded-lg border px-3 py-3">
      <div className="space-y-0.5">
        <Label htmlFor={id}>{label}</Label>
        {description && (
          <p className="text-xs text-muted-foreground">{description}</p>
        )}
      </div>
      <Switch
        id={id}
        checked={checked}
        disabled={disabled}
        onCheckedChange={onCheckedChange}
      />
    </div>
  );
}
