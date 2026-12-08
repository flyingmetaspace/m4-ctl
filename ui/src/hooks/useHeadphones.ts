import * as React from "react";
import { api, onStateChanged, type DeviceState, type NoiseMode } from "@/lib/tauri";
import { useBridge } from "./useBridge";
import type { Translations } from "@/lib/translations";

export type AmbientMode = "adaptive" | "custom" | "off";
export type AntiWindValue = "0" | "1" | "2";

/** Pause before the next automatic attempt after a failed one. */
const RETRY_DELAY_MS = 5_000;

export function useHeadphones(t: Translations) {
  const [status, setStatus] = React.useState<"idle" | "connecting" | "connected" | "error">("idle");
  const [statusText, setStatusText] = React.useState("");
  // Counts failed automatic attempts so the retry timer is armed again.
  const [retryTick, setRetryTick] = React.useState(0);
  const [deviceState, setDeviceState] = React.useState<DeviceState | null>(null);
  const [log, setLog] = React.useState<string[]>([]);
  const [working, setWorking] = React.useState(false);
  const adjusting = React.useRef(false);
  // The status poll runs outside the bridge, so it reads the current status
  // from a ref instead of a stale effect closure.
  const statusRef = React.useRef(status);
  React.useEffect(() => {
    statusRef.current = status;
  }, [status]);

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
      if (reply.state.connection === "connected") {
        setStatus("connected");
        setStatusText("");
      } else {
        // "Not connected" says nothing about why; keep the last reason so the
        // headline does not degrade to a generic "connection failed".
        setStatus("error");
      }
    } else if (reply.error) {
      setStatus("error");
      setStatusText(reply.error);
      pushLog(reply.error);
    }
  }

  async function refresh() {
    // The first read opens the session, so say so instead of "not connected".
    setStatus((current) => (current === "idle" ? "connecting" : current));
    const reply = await bridge.request("read state", () => api.snapshot());
    apply(reply);
  }

  /** Poll without a spinner or a log line so the UI stays still. */
  async function refreshQuietly() {
    const reply = await bridge.request("read state", () => api.snapshot(), true);
    apply(reply);
  }

  /**
   * Battery and codec change while the app sits open (the codec is negotiated
   * when audio starts), so they get their own cheap poll. `null` means the
   * read failed: keep the previous value instead of blanking the header.
   */
  const vitalsPending = React.useRef(false);
  const refreshVitals = React.useCallback(async () => {
    if (vitalsPending.current) return;
    vitalsPending.current = true;
    try {
      const vitals = await api.vitals();
      setDeviceState((current) =>
        current
          ? {
              ...current,
              battery: vitals.battery ?? current.battery,
              charging: vitals.charging ?? current.charging,
              codec: vitals.codec ?? current.codec,
            }
          : current,
      );
    } catch {
      // The status poll reports a dropped channel; one failed read is not fatal.
    } finally {
      vitalsPending.current = false;
    }
  }, []);

  /**
   * `quiet` is an automatic retry: the headline stays "can't reach" instead of
   * flipping to "connecting" every few seconds, and nothing spins or is logged.
   */
  async function connect({ quiet = false }: { quiet?: boolean } = {}) {
    if (!quiet) {
      setStatus("connecting");
      setStatusText("");
      pushLog(t.connectingAuto);
    }
    const reply = await bridge.request("connect", () => api.connect(), quiet);
    apply(reply);
    if (reply.ok) pushLog(t.connectedLog);
    else if (quiet) setRetryTick((tick) => tick + 1);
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
    if (status !== "connected") return;
    const timer = window.setInterval(() => {
      if (bridge.hasPending()) return;
      void refreshVitals();
    }, 5_000);
    return () => window.clearInterval(timer);
  }, [status, refreshVitals]);

  // The host knows whether the Bluetooth link is still up. Asking it is cheap
  // and catches a headset that was switched off long before the next full
  // snapshot would time out.
  const probing = React.useRef(false);
  React.useEffect(() => {
    const timer = window.setInterval(async () => {
      if (probing.current || bridge.hasPending()) return;
      probing.current = true;
      try {
        const reply = await api.status();
        if (reply.status === "connected") {
          setStatus("connected");
          setStatusText("");
        } else if (reply.status === "connecting") {
          setStatus("connecting");
          setStatusText("");
        } else if (reply.status === "error") {
          setStatus("error");
          setStatusText(reply.error ?? "");
        } else if (statusRef.current === "connected") {
          // The host holds no session (a failed command dropped it): do not
          // keep claiming "connected" until the next snapshot notices.
          setStatus("error");
          setStatusText("");
        }
      } catch {
        // The host is restarting; the snapshot path will report the failure.
      } finally {
        probing.current = false;
      }
    }, 2_000);
    return () => window.clearInterval(timer);
  }, []);

  React.useEffect(() => {
    if (status !== "error") return;
    // The headset may be off or held by another device; retry with a capped delay.
    const timer = window.setTimeout(() => void connect({ quiet: true }), RETRY_DELAY_MS);
    return () => window.clearTimeout(timer);
  }, [status, retryTick]);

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
