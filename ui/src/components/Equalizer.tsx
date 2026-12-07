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

/** One band: an editable value plus a vertical slider, both staying in sync. */
function BandControl({
  band,
  min,
  max,
  disabled,
  formatHz,
  onChange,
}: {
  band: EqBandJson;
  min: number;
  max: number;
  disabled: boolean;
  formatHz: (hz: number) => string;
  onChange: (gain: number) => Promise<boolean>;
}) {
  const clamp = (value: number) =>
    Math.min(max, Math.max(min, Math.round(value * 10) / 10));
  const raw = clamp(band.gain);
  const [dragging, setDragging] = React.useState(false);
  const [local, setLocal] = React.useState(raw);
  const [draft, setDraft] = React.useState<string | null>(null);
  const committed = React.useRef<number | null>(null);
  const lastRaw = React.useRef(raw);

  // Follow the device value, except while the user drags or while a commit is
  // still waiting for the verified read-back.
  React.useEffect(() => {
    // Any change coming from the headset supersedes an optimistic value, so a
    // rejected write falls back to what the device really holds.
    if (raw !== lastRaw.current) {
      lastRaw.current = raw;
      committed.current = null;
    }
    if (dragging) return;
    if (committed.current !== null) {
      if (raw === committed.current) committed.current = null;
      else return;
    }
    setLocal(raw);
  }, [raw, dragging]);

  // A failed write leaves the band showing a value the headset never accepted;
  // `commit` snaps it back on its own, this only clears a stale draft.
  React.useEffect(() => {
    setDraft(null);
  }, [band.gain]);

  function commit(value: number) {
    setDragging(false);
    setLocal(value);
    if (Math.abs(value - raw) >= 0.05) {
      committed.current = value;
      void onChange(value).then((ok) => {
        // The headset refused the write: show what it actually holds.
        if (!ok) {
          committed.current = null;
          setLocal(raw);
        }
      });
    }
  }

  function commitDraft() {
    if (draft === null) return;
    const parsed = Number.parseFloat(draft.replace(",", "."));
    setDraft(null);
    if (!Number.isFinite(parsed)) return;
    commit(clamp(parsed));
  }

  const shown = draft ?? `${local > 0 ? "+" : ""}${local.toFixed(1)}`;

  return (
    <div className="flex w-12 flex-col items-center gap-2">
      <input
        aria-label={`${formatHz(band.frequency)} Hz`}
        inputMode="decimal"
        value={shown}
        disabled={disabled}
        onFocus={(event) => {
          setDraft(local.toFixed(1));
          event.currentTarget.select();
        }}
        onChange={(event) => setDraft(event.target.value)}
        onBlur={commitDraft}
        onKeyDown={(event) => {
          if (event.key === "Enter") {
            event.currentTarget.blur();
          } else if (event.key === "Escape") {
            setDraft(null);
            event.currentTarget.blur();
          }
        }}
        className={cn(
          "w-12 rounded-md border border-border/60 bg-muted/40 px-1 py-0.5 text-center text-[10px] font-medium tabular outline-none transition-colors duration-200 focus:border-foreground/40 focus:bg-muted/60 disabled:cursor-not-allowed disabled:opacity-50",
          local !== 0 ? "text-foreground" : "text-muted-foreground",
        )}
      />
      <Slider
        orientation="vertical"
        aria-label={`${formatHz(band.frequency)} Hz`}
        value={[local]}
        min={min}
        max={max}
        step={0.1}
        disabled={disabled}
        className="h-36"
        onPointerDown={() => {
          if (!disabled) setDragging(true);
        }}
        onPointerUp={() => setDragging(false)}
        onPointerCancel={() => setDragging(false)}
        // Controlled sliders need this: updating only on commit makes Radix
        // snap the thumb back to the stale value mid-drag.
        onValueChange={([value]) => setLocal(value)}
        onValueCommit={([value]) => commit(value)}
      />
      <span className="text-[10px] text-muted-foreground">{formatHz(band.frequency)}</span>
    </div>
  );
}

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
  onChangeBand: (band: EqBandJson, gain: number) => Promise<boolean>;
  onSoundMode: (mode: string) => void;
  onBassBoost: (on: boolean) => void;
  onApplyPreset: (name: string) => void;
}) {
  const [presets, setPresets] = React.useState<PresetJson[]>([]);
  const [presetName, setPresetName] = React.useState("");
  const [presetError, setPresetError] = React.useState("");

  const reload = React.useCallback(() => {
    void api
      .listPresets()
      .then(setPresets)
      .catch(() => setPresets([]));
  }, []);
  React.useEffect(reload, [reload]);

  const formatHz = (hz: number) =>
    hz >= 1000 ? `${(hz / 1000).toFixed(hz % 1000 === 0 ? 0 : 1)}k` : `${hz}`;

  // The preset the current curve came from, if any. Presets live in the app,
  // not the headset, so this is only a name for the curve the bands hold.
  const activePreset = React.useMemo(() => {
    if (eq.sound_mode !== "equalizer") return null;
    const gains = eq.bands.map((band) => band.gain);
    return (
      presets.find(
        (preset) =>
          preset.gains.length === gains.length &&
          preset.gains.every((gain, index) => Math.abs(gain - gains[index]) < 0.05),
      ) ?? null
    );
  }, [presets, eq, eq.bands]);

  // Sound mode wins while it is not the equalizer: the curve is stored either
  // way, but it is not what you hear in Podcast or Neutral.
  const selected = activePreset
    ? `preset:${activePreset.name}`
    : eq.sound_mode === "equalizer"
      ? "mode:custom"
      : `mode:${eq.sound_mode}`;

  // Saving and deleting only touch the local preset file: they must work with
  // the headset disconnected.
  async function save() {
    const name = presetName.trim();
    if (!name) return;
    setPresetError("");
    try {
      await api.savePreset(name, eq.bands.map((band) => band.gain));
      setPresetName("");
      reload();
    } catch (error) {
      setPresetError(String(error));
    }
  }

  async function remove() {
    const name = (activePreset?.name ?? presetName).trim();
    if (!name || activePreset?.built_in) return;
    setPresetError("");
    try {
      await api.deletePreset(name);
      setPresetName("");
      reload();
    } catch (error) {
      setPresetError(String(error));
    }
  }

  const min = Math.min(eq.min_db, -6);
  const max = Math.max(eq.max_db, 6);

  return (
    <div className="flex flex-col gap-5">
      <div className="rounded-xl border border-border/60 bg-background/40 p-3">
        <div className="flex items-end justify-center gap-3">
          {eq.bands.map((band) => (
            <BandControl
              key={band.index}
              band={band}
              min={min}
              max={max}
              disabled={disabled}
              formatHz={formatHz}
              onChange={(gain) => onChangeBand(band, gain)}
            />
          ))}
        </div>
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
        <Label className="text-muted-foreground">{t.soundMode}</Label>
        {/*
          One control for both notions. The headset has a sound mode (equalizer /
          podcast / neutral) and the app has EQ presets; a preset is just a curve,
          which only applies while the mode is "Equalizer". Picking a preset
          therefore selects the equalizer mode as well.
        */}
        <Select
          value={selected}
          onValueChange={(value) => {
            if (value.startsWith("preset:")) {
              const preset = value.slice("preset:".length);
              if (eq.sound_mode !== "equalizer") onSoundMode("equalizer");
              onApplyPreset(preset);
            } else if (value === "mode:custom") {
              onSoundMode("equalizer");
            } else {
              onSoundMode(value.slice("mode:".length));
            }
          }}
          disabled={disabled}
        >
          <SelectTrigger aria-label={t.soundMode}>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="mode:neutral">{t.neutral}</SelectItem>
            <SelectItem value="mode:podcast">{t.podcast}</SelectItem>
            <SelectItem value="mode:custom">{t.customCurve}</SelectItem>
            {presets.map((preset) => (
              <SelectItem key={preset.name} value={`preset:${preset.name}`}>
                {preset.built_in ? preset.name : `${preset.name} · ${t.customPreset}`}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <p className="text-[11px] leading-relaxed text-muted-foreground">{t.soundModeHint}</p>
      </div>

      <div className="flex gap-2">
        <Input
          aria-label={t.presetName}
          placeholder={activePreset ? activePreset.name : t.presetName}
          value={presetName}
          maxLength={40}
          onChange={(event) => setPresetName(event.target.value)}
          className="min-w-0 flex-1"
        />
        <Button
          variant="outline"
          size="sm"
          disabled={!presetName.trim()}
          onClick={() => void save()}
        >
          {t.savePreset}
        </Button>
        <Button
          variant="ghost"
          size="sm"
          disabled={!activePreset || activePreset.built_in}
          onClick={() => void remove()}
        >
          {t.deletePreset}
        </Button>
      </div>
      {presetError ? <p className="text-xs text-destructive">{presetError}</p> : null}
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
