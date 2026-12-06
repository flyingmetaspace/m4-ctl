import * as React from "react";
import { api, onStateChanged, type DeviceState, type StateReply } from "@/lib/tauri";

type Pending = { resolve: (reply: Reply) => void; timer: number };

export interface Reply {
  ok: boolean;
  error?: string;
  state?: DeviceState;
  json?: string;
}

/**
 * Tauri transport for the UI. Keeps the shape the hooks used with the old
 * Electron bridge (request/ready/recovering) so components stay unchanged.
 */
export function useBridge(onLog: (text: string) => void, onEvent: (event: string) => void) {
  const [ready, setReady] = React.useState(true);
  const [busy, setBusy] = React.useState(false);
  const [recovering, setRecovering] = React.useState(false);
  const pending = React.useRef(new Map<string, Pending>());
  const count = React.useRef(0);
  const sequence = React.useRef(0);
  const callbacks = React.useRef({ onLog, onEvent });
  callbacks.current = { onLog, onEvent };

  const settleAll = React.useCallback((reply: Reply) => {
    for (const item of pending.current.values()) {
      window.clearTimeout(item.timer);
      item.resolve(reply);
    }
    pending.current.clear();
  }, []);

  React.useEffect(() => {
    const off = onStateChanged(() => {
      // The command path already resolves its own promise; this broadcast only
      // keeps the UI in sync when the tray changes something.
      callbacks.current.onEvent("state:changed");
    });
    return () => {
      off();
      settleAll({ ok: false, error: "cancelled" });
    };
  }, [settleAll]);

  const run = React.useCallback(
    async (label: string, action: () => Promise<StateReply>, silent = false): Promise<Reply> => {
      count.current++;
      if (!silent) setBusy(true);
      if (!silent) callbacks.current.onLog(`[ui] ${label}`);
      try {
        const reply = await action();
        return { ok: true, state: reply.state, json: reply.json };
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error);
        // An automatic retry fails every few seconds offline; keep it out of the log.
        if (!silent) callbacks.current.onLog(`[ui] ${label}: ${message}`);
        return { ok: false, error: message };
      } finally {
        count.current--;
        if (count.current === 0) setBusy(false);
      }
    },
    [],
  );

  const request = React.useCallback(
    async (label: string, action: () => Promise<StateReply>, silent = false): Promise<Reply> => {
      const id = `${++sequence.current}`;
      return new Promise((resolve) => {
        const timer = window.setTimeout(() => {
          if (!pending.current.delete(id)) return;
          resolve({ ok: false, error: "timeout" });
        }, 65000);
        pending.current.set(id, { resolve, timer });
        void run(label, action, silent).then((reply) => {
          const item = pending.current.get(id);
          if (!item) return;
          window.clearTimeout(item.timer);
          pending.current.delete(id);
          item.resolve(reply);
        });
      });
    },
    [run],
  );

  const cancel = React.useCallback(async () => {
    settleAll({ ok: false, error: "cancelled" });
    setRecovering(false);
  }, [settleAll]);

  return {
    request,
    api,
    cancel,
    ready,
    busy,
    recovering,
    hasPending: () => pending.current.size > 0,
    setRecovering,
  };
}
