import * as React from "react";
import {
  AudioWaveform,
  Bluetooth,
  Download,
  FingerprintPattern,
  Loader2,
  RefreshCw,
  Settings2,
  SlidersHorizontal,
  Terminal,
  VolumeX,
  Wind,
  Zap,
  type LucideIcon,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { Switch } from "@/components/ui/switch";
import { BipolarSlider } from "@/components/ui/bipolar-slider";
import { Label } from "@/components/ui/label";
import { Badge } from "@/components/ui/badge";
import { Separator } from "@/components/ui/separator";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { Equalizer } from "@/components/Equalizer";
import { Behavior, Devices } from "@/components/Panels";
import { cn } from "@/lib/utils";
import { translations, type Language } from "@/lib/translations";
import { api } from "@/lib/tauri";
import { usePreferences } from "@/hooks/usePreferences";
import { useHeadphones } from "@/hooks/useHeadphones";
import { useWindowFit } from "@/hooks/useWindowFit";
import { describeLink } from "@/lib/connection";
import { colourLabel, headphoneArt, resolveColour } from "@/lib/headphones";

const TABS = ["controls", "equalizer", "behavior", "devices", "settings", "diagnostics"] as const;
type Tab = (typeof TABS)[number];

const TAB_ICONS: Record<Tab, LucideIcon> = {
  controls: SlidersHorizontal,
  equalizer: AudioWaveform,
  behavior: FingerprintPattern,
  devices: Bluetooth,
  settings: Settings2,
  diagnostics: Terminal,
};

function Meta({ label, value }: { label: string; value: React.ReactNode }) {
  return (
    <div className="flex min-w-0 flex-col">
      <span className="label-caps">{label}</span>
      <span
        className="mt-0.5 truncate text-[13px] font-medium tabular text-foreground"
        title={typeof value === "string" ? value : undefined}
      >
        {value}
      </span>
    </div>
  );
}

function StatusDot({ status }: { status: string }) {
  const connected = status === "connected";
  const connecting = status === "connecting";
  return (
    <span className="relative flex h-2 w-2 items-center justify-center">
      {connecting ? (
        <span className="absolute h-2 w-2 animate-pulse-ring rounded-full bg-muted-foreground" />
      ) : null}
      <span
        className={cn(
          "relative h-2 w-2 rounded-full transition-colors duration-300",
          connected ? "bg-foreground" : connecting ? "bg-muted-foreground" : "bg-muted-foreground/40",
        )}
      />
    </span>
  );
}

/**
 * One two-sided slider, as in the official app: the centre is zero. Left of it
 * is ANC (up to 100%), right of it is transparency (up to 100%).
 * The device's raw level is 0 = strongest ANC, 50 = neutral, 100 = full
 * transparency.
 */
function NoiseBalance({
  level,
  disabled,
  inactive,
  ancLabel,
  transparencyLabel,
  onCommit,
}: {
  level: number;
  disabled: boolean;
  /** Pinned to the centre and greyed out (Adaptive chooses its own mix). */
  inactive: boolean;
  ancLabel: string;
  transparencyLabel: string;
  onCommit: (level: number) => void;
}) {
  const raw = Math.min(100, Math.max(0, Math.round(level)));
  const [dragging, setDragging] = React.useState(false);
  const [local, setLocal] = React.useState(raw);
  const committed = React.useRef<number | null>(null);

  // Follow the device value unless the user is mid-drag or a commit is still
  // waiting for the verified read-back.
  React.useEffect(() => {
    if (dragging) return;
    if (committed.current !== null) {
      if (raw === committed.current) committed.current = null;
      else return;
    }
    setLocal(raw);
  }, [raw, dragging]);

  const anc = inactive ? 0 : local < 50 ? (50 - local) * 2 : 0;
  const transparency = inactive ? 0 : local > 50 ? (local - 50) * 2 : 0;

  return (
    <div className="flex flex-col gap-3 rounded-xl border border-border/60 bg-background/40 px-3 py-3">
      <div className="flex items-baseline justify-between gap-3">
        <span
          className={cn(
            "text-xs tabular transition-colors duration-200",
            !inactive && anc > 0 ? "font-medium text-foreground" : "text-muted-foreground",
          )}
        >
          {ancLabel} {anc}%
        </span>
        <span
          className={cn(
            "text-xs tabular transition-colors duration-200",
            !inactive && transparency > 0
              ? "font-medium text-foreground"
              : "text-muted-foreground",
          )}
        >
          {transparency}% {transparencyLabel}
        </span>
      </div>
      <BipolarSlider
        aria-label={`${ancLabel} / ${transparencyLabel}`}
        value={[local]}
        min={0}
        max={100}
        step={1}
        disabled={disabled}
        inactive={inactive}
        onPointerDown={() => {
          if (!disabled) setDragging(true);
        }}
        onPointerUp={() => setDragging(false)}
        onPointerCancel={() => setDragging(false)}
        onValueChange={([value]) => setLocal(value)}
        onValueCommit={([value]) => {
          setDragging(false);
          if (value !== raw) {
            committed.current = value;
            onCommit(value);
          }
        }}
      />
    </div>
  );
}

export default function App() {
  const prefs = usePreferences();
  const { language, setLanguage } = prefs;
  const t = translations[language];
  const headphones = useHeadphones(t);
  const {
    status,
    statusText,
    deviceState,
    mode,
    antiwind,
    level,
    busy,
    connected,
    connect,
    setAmbientMode,
    setAntiwindLevel,
    setStrength,
    refresh,
    run,
  } = headphones;
  const [tab, setTab] = React.useState<Tab>("controls");
  // The page shell and the tab pane: the window is sized to their content.
  const shellRef = React.useRef<HTMLDivElement>(null);
  const scrollerRef = React.useRef<HTMLDivElement>(null);
  // The window is sized once; every other tab scrolls inside the pane.
  useWindowFit(shellRef, scrollerRef, [tab]);
  const [exporting, setExporting] = React.useState(false);
  const [exportStatus, setExportStatus] = React.useState<{ ok: boolean; text: string } | null>(
    null,
  );

  const colour = resolveColour(deviceState?.model);
  const equalizer = deviceState?.equalizer ?? null;
  const battery = deviceState?.battery ?? null;

  async function exportDiagnostics() {
    setExporting(true);
    setExportStatus(null);
    try {
      const stamp = new Date().toISOString().replace(/[:.]/g, "-");
      const saved = await api.exportDiagnostics(`${stamp}-diagnostics.json`, headphones.log);
      setExportStatus(
        saved
          ? { ok: true, text: `${t.exportSaved}: ${saved}` }
          : null,
      );
    } catch (error) {
      setExportStatus({ ok: false, text: `${t.error}: ${String(error)}` });
    } finally {
      setExporting(false);
    }
  }

  const busyOrOffline = !connected || busy;
  // A human headline; the raw error goes to the tooltip and the Diagnostics tab.
  const link = describeLink(status, statusText, t);

  const tabLabel: Record<Tab, string> = {
    controls: t.controls,
    equalizer: t.equalizer,
    behavior: t.behavior,
    devices: t.devices,
    settings: t.settingsTab,
    diagnostics: t.diagnostics,
  };

  return (
    <TooltipProvider delayDuration={250}>
      <div
        ref={shellRef}
        className="app-shell relative mx-auto flex w-full max-w-md flex-col px-4 pb-4 pt-4"
      >
        <header className="flex items-center justify-end">
          <div className="flex items-center gap-1.5 animate-fade-up">
            <Select value={language} onValueChange={(value) => setLanguage(value as Language)}>
              <SelectTrigger
                aria-label={t.language}
                className="h-8 w-[104px] rounded-lg border-border/70 bg-background/50 text-xs"
              >
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="en">{t.english}</SelectItem>
                <SelectItem value="ru">{t.russian}</SelectItem>
              </SelectContent>
            </Select>
            <Tooltip>
              <TooltipTrigger asChild>
                <Button
                  variant="outline"
                  size="icon"
                  className="h-8 w-8 border-border/70 bg-background/50"
                  aria-label={t.refresh}
                  onClick={() => void refresh()}
                  disabled={busy}
                >
                  <RefreshCw className={cn("h-3.5 w-3.5", busy && "animate-spin")} />
                </Button>
              </TooltipTrigger>
              <TooltipContent>{t.refresh}</TooltipContent>
            </Tooltip>
          </div>
        </header>

        {/* Hero */}
        <Card className="mt-3 animate-fade-up overflow-hidden [animation-delay:90ms]">
          <div className="pointer-events-none absolute inset-0 surface-grid opacity-60" />
          <div className="pointer-events-none absolute inset-x-0 -top-20 h-52 hero-vignette" />
          <CardContent className="relative flex flex-col items-center gap-2 px-4 pb-3 pt-4">
            <div className="relative flex h-24 w-40 items-center justify-center">
              <div className="absolute bottom-0 h-5 w-28 rounded-[100%] bg-black/70 blur-lg" />
              <img
                src={headphoneArt(colour)}
                alt={deviceState?.product_name ?? "MOMENTUM 4"}
                className="relative h-24 w-40 object-contain drop-shadow-[0_16px_28px_rgba(0,0,0,0.5)] transition-transform duration-500 ease-out hover:scale-[1.03]"
              />
            </div>

            <div className="flex flex-wrap items-center justify-center gap-2">
              <h1 className="text-lg font-semibold tracking-tight">
                {deviceState?.product_name ?? "MOMENTUM 4"}
              </h1>
              <Badge variant="outline">{colourLabel(colour)}</Badge>
            </div>

            {/* The row keeps one height whether or not the button is shown. */}
            <div className="flex min-h-6 items-center gap-2 text-xs">
              <StatusDot status={status} />
              {link.hint ? (
                <Tooltip>
                  <TooltipTrigger asChild>
                    <span
                      className="max-w-[230px] truncate text-muted-foreground underline decoration-dotted decoration-muted-foreground/60 underline-offset-4"
                      aria-live="polite"
                    >
                      {link.label}
                    </span>
                  </TooltipTrigger>
                  <TooltipContent
                    side="top"
                    className="flex max-w-[300px] flex-col items-start gap-1 text-left"
                  >
                    <span className="leading-relaxed">{link.hint}</span>
                    {link.detail ? (
                      <span className="break-words font-mono text-[10px] leading-relaxed text-muted-foreground">
                        {link.detail}
                      </span>
                    ) : null}
                  </TooltipContent>
                </Tooltip>
              ) : (
                <span
                  className={cn(
                    "max-w-[230px] truncate",
                    connected ? "text-foreground" : "text-muted-foreground",
                  )}
                  aria-live="polite"
                >
                  {link.label}
                </span>
              )}
              {busy ? <Loader2 className="h-3 w-3 animate-spin text-muted-foreground" /> : null}
              {status !== "connected" && status !== "connecting" ? (
                <Button
                  size="sm"
                  variant="outline"
                  className="ml-1 h-6 px-2.5 text-xs"
                  onClick={() => void connect()}
                >
                  {t.reconnect}
                </Button>
              ) : null}
            </div>

            <div className="mt-1 grid w-full grid-cols-3 gap-2 rounded-xl border border-border/60 bg-background/40 px-3 py-2">
              {/* Battery and codec are live values: never show the last reading
                  from a session that has already ended. */}
              <Meta
                label={t.battery}
                value={connected && battery != null ? `${battery}%` : t.unknown}
              />
              <Meta label={t.firmware} value={deviceState?.firmware ?? t.unknown} />
              <Meta
                label={t.codec}
                value={connected ? (deviceState?.codec ?? t.unknown) : t.unknown}
              />
            </div>
          </CardContent>
        </Card>

        <Tabs
          value={tab}
          onValueChange={(value) => setTab(value as Tab)}
          className="flex min-h-0 flex-1 flex-col gap-3 pt-3"
        >
          <TabsList className="grid w-full animate-fade-up grid-cols-3 gap-1 [animation-delay:140ms]">
            {TABS.map((view) => {
              const Icon = TAB_ICONS[view];
              return (
                <TabsTrigger key={view} value={view} className="h-auto flex-col gap-1 py-1.5">
                  <Icon className="h-4 w-4" />
                  <span className="text-[9.5px] leading-none">{tabLabel[view]}</span>
                </TabsTrigger>
              );
            })}
          </TabsList>

          <div
            ref={scrollerRef}
            className="app-scroll relative min-h-0 flex-1 overflow-y-scroll"
          >
            {/* Controls */}
            <TabsContent value="controls" className="flex flex-col gap-3">
              <Card className="animate-fade-up [animation-delay:40ms]">
                <CardHeader>
                  <CardTitle>{t.ambient}</CardTitle>
                </CardHeader>
                <CardContent className="flex flex-col gap-3">
                  <ToggleGroup
                    type="single"
                    value={mode ?? ""}
                    onValueChange={(value) =>
                      value && setAmbientMode(value as "adaptive" | "custom" | "off")
                    }
                    disabled={busyOrOffline}
                    className="grid grid-cols-3 gap-1 rounded-xl border border-border/60 bg-muted/30 p-1"
                  >
                    <ToggleGroupItem value="adaptive" className="flex-col gap-1.5 py-2">
                      <AudioWaveform className="h-4 w-4" />
                      {t.adaptive}
                    </ToggleGroupItem>
                    <ToggleGroupItem value="custom" className="flex-col gap-1.5 py-2">
                      <VolumeX className="h-4 w-4" />
                      {t.custom}
                    </ToggleGroupItem>
                    <ToggleGroupItem value="off" className="flex-col gap-1.5 py-2">
                      <VolumeX className="h-4 w-4" />
                      {t.off}
                    </ToggleGroupItem>
                  </ToggleGroup>

                  <NoiseBalance
                    level={level}
                    // Adaptive picks its own mix; the headset ignores (and the
                    // official app hides) a manual ANC/transparency balance.
                    disabled={busyOrOffline || mode === "adaptive"}
                    inactive={mode === "adaptive"}
                    ancLabel={t.ancLabel}
                    transparencyLabel={t.transparencyLabel}
                    onCommit={(value) => void run(`${value}`, () => api.setStrength(100 - value))}
                  />
                </CardContent>
              </Card>

              <Card className="animate-fade-up [animation-delay:90ms]">
                <CardHeader>
                  <CardTitle>{t.antiWind}</CardTitle>
                </CardHeader>
                <CardContent>
                  <ToggleGroup
                    type="single"
                    value={antiwind ?? ""}
                    onValueChange={(value) => value && setAntiwindLevel(value as "0" | "1" | "2")}
                    disabled={busyOrOffline}
                    className="grid grid-cols-3 gap-1 rounded-xl border border-border/60 bg-muted/30 p-1"
                  >
                    <ToggleGroupItem value="0">
                      <Wind className="h-4 w-4" />
                      {t.off}
                    </ToggleGroupItem>
                    <ToggleGroupItem value="1">
                      <Zap className="h-4 w-4" />
                      {t.max}
                    </ToggleGroupItem>
                    <ToggleGroupItem value="2">
                      <Zap className="h-4 w-4" />
                      {t.auto}
                    </ToggleGroupItem>
                  </ToggleGroup>
                </CardContent>
              </Card>
            </TabsContent>

            {/* Equalizer */}
            <TabsContent value="equalizer">
              <Card className="animate-fade-up">
                <CardHeader>
                  <CardTitle>{t.equalizer}</CardTitle>
                </CardHeader>
                <CardContent>
                  {equalizer ? (
                    <div className="flex flex-col gap-4">
                      <Equalizer
                        eq={equalizer}
                        disabled={busyOrOffline}
                        t={t}
                        onChangeBand={(band, gain) =>
                          run(`eq ${band.index}`, () => api.setEqBand(band.index, gain)).then(
                            (reply) => reply.ok,
                          )
                        }
                        onSoundMode={(value) =>
                          void run(value, () =>
                            api.setSoundMode(value as "equalizer" | "podcast" | "neutral"),
                          )
                        }
                        onBassBoost={(on) => void run(`${on}`, () => api.setBassBoost(on))}
                        onApplyPreset={(name) =>
                          void run(`preset ${name}`, () => api.applyPreset(name))
                        }
                      />
                    </div>
                  ) : (
                    <p className="text-xs text-muted-foreground">{t.empty}</p>
                  )}
                </CardContent>
              </Card>
            </TabsContent>

            {/* Behavior */}
            <TabsContent value="behavior">
              <Card className="animate-fade-up">
                <CardHeader>
                  <CardTitle>{t.behavior}</CardTitle>
                </CardHeader>
                <CardContent>
                  {deviceState?.behavior ? (
                    <Behavior
                      behavior={deviceState.behavior}
                      prompts={deviceState.prompt_mode}
                      autoPowerOff={deviceState.auto_power_off}
                      autoPause={deviceState.auto_pause}
                      disabled={busyOrOffline}
                      t={t}
                      onChanged={() => void refresh()}
                    />
                  ) : (
                    <p className="text-xs text-muted-foreground">{t.empty}</p>
                  )}
                </CardContent>
              </Card>
            </TabsContent>

            {/* Devices */}
            <TabsContent value="devices">
              <Card className="animate-fade-up">
                <CardHeader>
                  <CardTitle>{t.deviceList}</CardTitle>
                </CardHeader>
                <CardContent>
                  <Devices
                    peers={deviceState?.peers ?? []}
                    disabled={busyOrOffline}
                    t={t}
                    onChanged={() => void refresh()}
                  />
                </CardContent>
              </Card>
            </TabsContent>

            {/* Settings */}
            <TabsContent value="settings">
              <Card className="animate-fade-up">
                <CardHeader>
                  <CardTitle>{t.settings}</CardTitle>
                </CardHeader>
                <CardContent className="flex flex-col gap-4">
                  <div className="flex items-center justify-between gap-4 rounded-xl border border-border/60 bg-background/40 px-3 py-3">
                    <Label htmlFor="close-to-tray" className="font-normal">
                      {t.closeToTray}
                    </Label>
                    <Switch
                      id="close-to-tray"
                      checked={prefs.closeToTray}
                      onCheckedChange={prefs.setCloseToTray}
                    />
                  </div>
                  <p className="text-xs leading-relaxed text-muted-foreground">
                    {t.autoConnectHint}
                  </p>
                </CardContent>
              </Card>
            </TabsContent>

            {/* Diagnostics */}
            <TabsContent value="diagnostics">
              <Card className="animate-fade-up">
                <CardHeader>
                  <CardTitle>{t.log}</CardTitle>
                </CardHeader>
                <CardContent className="flex flex-col gap-3">
                  <Button
                    variant="outline"
                    className="w-full"
                    disabled={exporting}
                    onClick={exportDiagnostics}
                  >
                    {exporting ? (
                      <Loader2 className="h-4 w-4 animate-spin" />
                    ) : (
                      <Download className="h-4 w-4" />
                    )}
                    {t.exportLog}
                  </Button>
                  {exportStatus ? (
                    <p
                      className={cn(
                        "break-all text-[10px] leading-relaxed",
                        exportStatus.ok ? "text-muted-foreground" : "text-destructive",
                      )}
                    >
                      {exportStatus.text}
                    </p>
                  ) : null}
                  <div className="h-56 overflow-y-auto rounded-xl border border-border/60 bg-black/50 p-3 font-mono text-[11px] leading-relaxed text-muted-foreground">
                    {headphones.log.length === 0 ? (
                      <span>{t.empty}</span>
                    ) : (
                      headphones.log.map((line, index) => (
                        <div key={index} className="flex gap-2">
                          <span className="select-none tabular text-muted-foreground/40">
                            {String(index + 1).padStart(3, "0")}
                          </span>
                          <span className="min-w-0 break-words">{line}</span>
                        </div>
                      ))
                    )}
                  </div>
                </CardContent>
              </Card>
            </TabsContent>
          </div>
        </Tabs>

        {!headphones.bridgeReady ? (
          <p className="text-center text-xs text-destructive">{t.bridgeUnavailable}</p>
        ) : null}
      </div>
    </TooltipProvider>
  );
}
