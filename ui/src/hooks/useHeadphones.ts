import * as React from "react";
import { api, onStateChanged, type DeviceState, type NoiseMode } from "@/lib/tauri";
import { useBridge } from "./useBridge";
import type { Translations } from "@/lib/translations";

export type AmbientMode = "adaptive" | "custom" | "off";
export type AntiWindValue = "0" | "1" | "2";

export function useHeadphones(t: Translations) {
  const [status, setStatus] = React.useState<"idle" | "connecting" | "connected" | "error">("idle");
  const [statusText, setStatusText] = React.useState("");
  const [deviceState, setDeviceState] = React.useState<DeviceState | null>(null);
  const [log, setLog] = React.useState<string[]>([]);
  const [working, setWorking] = React.useState(false);
  const adjusting = React.useRef(false);

  const pushLog = (line: string) =>
    setLog((previous) => [...previous.slice(-199), `${new Date().toISOString()} ${line.slice(0, 4096)}`]);

  const onEvent = React.useCallback((event: string) => {
    // Writes already applied their own reply; re-read silently so the header
    // spinner and the log stay still.
    if (event === "state:changed") void refreshQuietly();
  }, []);

  const bridge = useBridge(pushLog, onEvent);

  function apply(reply: { ok: boolean; state?: DeviceState; error?: string }) {
    if (reply.ok && reply.state) {
      setDeviceState(reply.state);
      setStatus(reply.state.connection === "connected" ? "connected" : "error");
      setStatusText("");
    } else if (reply.error) {
      setStatus("error");
      setStatusText(reply.error);
      pushLog(reply.error);
    }
  }

  async function refresh() {
    const reply = await bridge.request("read state", () => api.snapshot());
    apply(reply);
  }

  /** Poll without a spinner or a log line so the UI stays still. */
  async function refreshQuietly() {
    const reply = await bridge.request("read state", () => api.snapshot(), true);
    apply(reply);
  }

  async function connect() {
    setStatus("connecting");
    setStatusText("");
    pushLog(t.connectingAuto);
    const reply = await bridge.request("connect", () => api.connect());
    apply(reply);
    if (reply.ok) pushLog(t.connectedLog);
  }

  async function run(label: string, action: () => Promise<{ state: DeviceState; json: string }>) {
    setWorking(true);
    const reply = await bridge.request(label, action);
    apply(reply);
    setWorking(false);
    return reply;
  }

  React.useEffect(() => {
    // The host opens the session in the background. A snapshot read joins it
    // instead of closing and reopening the RFCOMM channel.
    void refresh();
    const off = onStateChanged((event) => apply({ ok: true, state: event.state }));
    return () => off();
  }, []);

  React.useEffect(() => {
    if (status !== "connected") return;
    const timer = window.setInterval(() => {
      if (bridge.hasPending()) return;
      void refreshQuietly();
    }, 10_000);
    return () => window.clearInterval(timer);
  }, [status]);

  React.useEffect(() => {
    if (status !== "error") return;
    // The headset may be held by another device; retry with a capped delay.
    const timer = window.setTimeout(() => void connect(), 5_000);
    return () => window.clearTimeout(timer);
  }, [status]);

  const mode: NoiseMode | null = deviceState?.noise?.mode ?? null;
  const antiwind: AntiWindValue | null =
    deviceState?.noise?.anti_wind != null ? (String(deviceState.noise.anti_wind) as AntiWindValue) : null;
  const level = deviceState?.noise?.level ?? 0;

  const setAmbientMode = (value: AmbientMode) =>
    void run(value, () => api.setMode(value));
  const setAntiwindLevel = (value: AntiWindValue) => {
    const name = value === "0" ? "off" : value === "1" ? "max" : "auto";
    void run(name, () => api.setAntiWind(name as "off" | "max" | "auto"));
  };
  const setStrength = (strength: number) => void run(`${strength}`, () => api.setStrength(strength));
  const setTransparentHearing = (on: boolean) =>
    void run(`${on}`, () => api.setTransparentHearing(on));

  const connected = status === "connected";
  const busy = working || bridge.busy;
  return {
    status,
    statusText,
    deviceState,
    refreshQuietly,
    info: deviceState
      ? { battery: deviceState.battery != null ? [deviceState.battery] : null, firmware: deviceState.firmware }
      : null,
    mode,
    antiwind,
    level,
    log,
    pushLog,
    bridgeReady: bridge.ready,
    recovering: bridge.recovering,
    busy,
    connected,
    customControlsDisabled: !connected || busy || mode !== "custom",
    connect,
    refresh,
    run,
    setAmbientMode,
    setAntiwindLevel,
    setStrength,
    setTransparentHearing,
    suspend: async () => {},
    resume: () => {},
    applyProfile: async () => {},
  };
}
