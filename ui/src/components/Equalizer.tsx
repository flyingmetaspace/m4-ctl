import * as React from "react";
import { api, type EqBandJson, type EqJson, type PresetJson } from "@/lib/tauri";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Slider } from "@/components/ui/slider";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { Separator } from "@/components/ui/separator";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { cn } from "@/lib/utils";
import type { Translations } from "@/lib/translations";

/** Five vertical band sliders with the device's own frequencies. */
export function Equalizer({
  eq,
  disabled,
  t,
  onChangeBand,
  onSoundMode,
  onBassBoost,
  onApplyPreset,
}: {
  eq: EqJson;
  disabled: boolean;
  t: Translations;
  onChangeBand: (band: EqBandJson, gain: number) => void;
  onSoundMode: (mode: string) => void;
  onBassBoost: (on: boolean) => void;
  onApplyPreset: (name: string) => void;
}) {
  const [presets, setPresets] = React.useState<PresetJson[]>([]);
  const [presetName, setPresetName] = React.useState("");

  const reload = React.useCallback(() => {
    void api
      .listPresets()
      .then(setPresets)
      .catch(() => setPresets([]));
  }, []);
  React.useEffect(reload, [reload]);

  const formatHz = (hz: number) =>
    hz >= 1000 ? `${(hz / 1000).toFixed(hz % 1000 === 0 ? 0 : 1)}k` : `${hz}`;

  async function save() {
    if (!presetName.trim()) return;
    const gains = eq.bands.map((band) => band.gain);
    await api.savePreset(presetName.trim(), gains).catch(() => {});
    setPresetName("");
    reload();
  }

  async function remove() {
    const name = presetName.trim();
    if (!name) return;
    await api.deletePreset(name).catch(() => {});
    reload();
  }

  const min = Math.min(eq.min_db, -6);
  const max = Math.max(eq.max_db, 6);

  return (
    <div className="flex flex-col gap-5">
      <div className="rounded-xl border border-border/60 bg-background/40 p-3">
        <div className="flex items-end justify-center gap-3">
          {eq.bands.map((band) => (
            <div key={band.index} className="flex w-11 flex-col items-center gap-2">
              <span
                className={cn(
                  "rounded-md border border-border/60 bg-muted/40 px-1.5 py-0.5 text-[10px] font-medium tabular transition-colors duration-200",
                  band.gain !== 0 ? "text-foreground" : "text-muted-foreground",
                )}
              >
                {band.gain > 0 ? "+" : ""}
                {band.gain.toFixed(1)}
              </span>
              <Slider
                orientation="vertical"
                aria-label={`${formatHz(band.frequency)} Hz`}
                value={[band.gain]}
                min={min}
                max={max}
                step={0.1}
                disabled={disabled}
                className="h-36"
                onValueCommit={([value]) => {
                  if (Math.abs(value - band.gain) >= 0.05) onChangeBand(band, value);
                }}
              />
              <span className="text-[10px] text-muted-foreground">{formatHz(band.frequency)}</span>
            </div>
          ))}
        </div>
      </div>

      <div className="flex flex-col gap-2">
        <Label className="text-muted-foreground">{t.soundMode}</Label>
        <Select value={eq.sound_mode} onValueChange={onSoundMode} disabled={disabled}>
          <SelectTrigger aria-label={t.soundMode}>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="equalizer">{t.equalizerMode}</SelectItem>
            <SelectItem value="podcast">{t.podcast}</SelectItem>
            <SelectItem value="neutral">{t.neutral}</SelectItem>
          </SelectContent>
        </Select>
      </div>

      <div className="flex items-center justify-between gap-4 rounded-xl border border-border/60 bg-background/40 px-3 py-3">
        <Label htmlFor="bass-boost" className="font-normal">
          {t.bassBoost}
        </Label>
        <Switch
          id="bass-boost"
          checked={eq.bass_boost}
          disabled={disabled}
          onCheckedChange={onBassBoost}
        />
      </div>

      <Separator />

      <div className="flex flex-col gap-2">
        <Label className="text-muted-foreground">{t.preset}</Label>
        <Select
          value=""
          onValueChange={(value) => value && onApplyPreset(value)}
          disabled={disabled}
        >
          <SelectTrigger className="flex-1" aria-label={t.preset}>
            <SelectValue placeholder={t.customCurve} />
          </SelectTrigger>
          <SelectContent>
            {presets.map((preset) => (
              <SelectItem key={preset.name} value={preset.name}>
                {preset.name}
                {preset.built_in ? " ·" : ""}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </div>

      <div className="flex gap-2">
        <Input
          aria-label={t.presetName}
          placeholder={t.presetName}
          value={presetName}
          maxLength={40}
          onChange={(event) => setPresetName(event.target.value)}
          className="min-w-0 flex-1"
        />
        <Button variant="outline" size="sm" disabled={!presetName.trim() || disabled} onClick={save}>
          {t.savePreset}
        </Button>
        <Button variant="ghost" size="sm" disabled={!presetName.trim() || disabled} onClick={remove}>
          {t.deletePreset}
        </Button>
      </div>
    </div>
  );
}

/** Local A/B sound check. */
export function SoundCheck({ t }: { t: Translations }) {
  const [check, setCheck] = React.useState<{
    stage: string;
    candidate_a: number[];
    candidate_b: number[];
  } | null>(null);
  const [message, setMessage] = React.useState("");

  async function start() {
    try {
      setCheck(await api.soundCheck());
      setMessage("");
    } catch (error) {
      setMessage(String(error));
    }
  }

  async function listen(gains: number[]) {
    try {
      await api.setEqGains(gains);
    } catch (error) {
      setMessage(String(error));
    }
  }

  return (
    <div className="flex flex-col gap-3">
      <p className="text-xs leading-relaxed text-muted-foreground">{t.soundCheckIntro}</p>
      {check ? (
        <div className="animate-scale-in flex flex-col gap-2 rounded-xl border border-border/60 bg-background/40 p-3">
          <span className="label-caps">{check.stage}</span>
          <div className="flex gap-2">
            <Button
              variant="outline"
              size="sm"
              className="flex-1"
              onClick={() => listen(check.candidate_a)}
            >
              {t.soundCheckA}
            </Button>
            <Button
              variant="outline"
              size="sm"
              className="flex-1"
              onClick={() => listen(check.candidate_b)}
            >
              {t.soundCheckB}
            </Button>
          </div>
        </div>
      ) : null}
      <Button size="sm" onClick={start}>
        {t.soundCheck}
      </Button>
      {message ? <p className="text-xs text-destructive">{message}</p> : null}
    </div>
  );
}
