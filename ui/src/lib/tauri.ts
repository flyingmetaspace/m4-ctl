// Typed wrappers around the Tauri commands exposed by `ui/src-tauri`.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type NoiseMode = "off" | "adaptive" | "custom" | "transparency";
export type AntiWind = "off" | "max" | "auto";
export type SoundModeName = "neutral" | "equalizer" | "podcast";
export type PromptMode = "off" | "tones" | "voice";
export type BehaviorKey =
  | "on_head_detection"
  | "smart_pause"
  | "auto_answer"
  | "comfort_call"
  | "touch_control";

export interface NoiseJson {
  anc_enabled: boolean;
  mode: NoiseMode;
  anti_wind: number | null;
  level: number;
  transparent_hearing: boolean;
}

export interface BehaviorJson {
  on_head_detection: boolean;
  smart_pause: boolean;
  auto_answer: boolean;
  comfort_call: boolean;
  touch_control: boolean;
}

export interface EqBandJson {
  index: number;
  frequency: number;
  gain: number;
}

export interface EqJson {
  bands: EqBandJson[];
  min_db: number;
  max_db: number;
  bass_boost: boolean;
  sound_mode: string;
}

export interface PeerJson {
  index: number;
  name: string;
  connected: boolean;
  is_this_pc: boolean;
}

export interface DeviceState {
  connection: string;
  model: string | null;
  firmware: string | null;
  product_name: string;
  battery: number | null;
  charging: boolean | null;
  device_name: string | null;
  codec: string | null;
  prompt_language: string | null;
  prompt_mode: PromptMode | null;
  auto_power_off: number | null;
  auto_pause: boolean | null;
  bt_compatibility: string | null;
  wear: string | null;
  noise: NoiseJson | null;
  behavior: BehaviorJson | null;
  equalizer: EqJson | null;
  peers: PeerJson[];
  max_connections: number | null;
  own_index: number | null;
}

export interface StateReply {
  state: DeviceState;
  json: string;
}

export interface StatusReply {
  status: "idle" | "connecting" | "connected" | "error";
  error: string | null;
}

/** The frequently refreshed slice of the device state. */
export interface Vitals {
  battery: number | null;
  charging: boolean | null;
  codec: string | null;
}

export interface PresetJson {
  name: string;
  gains: number[];
  built_in: boolean;
}

export interface Settings {
  language: string;
  refresh_seconds: number;
  start_minimized: boolean;
  battery_in_tooltip: boolean;
  close_to_tray: boolean;
  protocol_logging: boolean;
  check_for_updates: boolean;
}

export interface ZonePreset {
  name: string;
  model: string;
  frequencies: number[];
  gains_tenths: number[];
}

export interface SoundZone {
  name: string;
  device_address: string;
  latitude: number;
  longitude: number;
  radius_m: number;
  preset: ZonePreset;
}

export interface ZoneData {
  enabled: boolean;
  zones: SoundZone[];
}

export interface SoundCheckReply {
  stage: string;
  running: boolean;
  candidate_a: number[];
  candidate_b: number[];
}

export const api = {
  connect: () => invoke<StateReply>("connect"),
  disconnect: () => invoke<null>("disconnect"),
  snapshot: () => invoke<StateReply>("get_snapshot"),
  vitals: () => invoke<Vitals>("get_vitals"),
  status: () => invoke<StatusReply>("get_status"),
  setMode: (mode: NoiseMode) => invoke<StateReply>("set_mode", { mode }),
  setStrength: (strength: number) => invoke<StateReply>("set_strength", { strength }),
  setAntiWind: (level: AntiWind) => invoke<StateReply>("set_anti_wind", { level }),
  setTransparentHearing: (on: boolean) => invoke<StateReply>("set_transparent_hearing", { on }),
  setBehavior: (setting: BehaviorKey, on: boolean) =>
    invoke<StateReply>("set_behavior", { setting, on }),
  setEqGains: (gains: number[]) => invoke<StateReply>("set_eq_gains", { gains }),
  setEqBand: (band: number, gain: number) => invoke<StateReply>("set_eq_band", { band, gain }),
  setBassBoost: (on: boolean) => invoke<StateReply>("set_bass_boost", { on }),
  setSoundMode: (mode: SoundModeName) => invoke<StateReply>("set_sound_mode", { mode }),
  setAutoPowerOff: (seconds: number) => invoke<StateReply>("set_auto_power_off", { seconds }),
  setAutoPause: (on: boolean) => invoke<StateReply>("set_auto_pause", { on }),
  setPromptMode: (mode: PromptMode) => invoke<StateReply>("set_prompt_mode", { mode }),
  setBtCompatibility: (mode: "audio" | "compat") =>
    invoke<StateReply>("set_bt_compatibility", { mode }),
  rename: (name: string) => invoke<StateReply>("rename", { name }),
  connectPeer: (index: number) => invoke<StateReply>("connect_peer", { index }),
  listPresets: () => invoke<PresetJson[]>("list_presets"),
  savePreset: (name: string, gains: number[]) => invoke<null>("save_preset", { name, gains }),
  deletePreset: (name: string) => invoke<boolean>("delete_preset", { name }),
  applyPreset: (name: string) => invoke<StateReply>("apply_preset", { name }),
  soundCheck: () => invoke<SoundCheckReply>("sound_check_start"),
  getZones: () => invoke<ZoneData>("get_zones"),
  setZones: (data: ZoneData) => invoke<null>("set_zones", { data }),
  getSettings: () => invoke<Settings>("get_settings"),
  setSettings: (settings: Settings) => invoke<null>("set_settings", { settings }),
  getLog: () => invoke<string[]>("get_log"),
  exportDiagnostics: (path: string, uiLog: string[]) =>
    invoke<string | null>("export_diagnostics", { path, uiLog }),
};

/** Subscribe to device state broadcasts; returns an unsubscribe function. */
export function onStateChanged(callback: (reply: StateReply) => void): () => void {
  const pending = listen<StateReply>("state:changed", (event) => callback(event.payload));
  return () => {
    void pending.then((off) => off());
  };
}
