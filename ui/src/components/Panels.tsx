import * as React from "react";
import { api, type BehaviorJson, type BehaviorKey, type PeerJson, type PromptMode } from "@/lib/tauri";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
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
import type { Translations } from "@/lib/translations";

export function Behavior({
  behavior,
  prompts,
  autoPowerOff,
  autoPause,
  disabled,
  t,
  onChanged,
}: {
  behavior: BehaviorJson;
  prompts: PromptMode | null;
  autoPowerOff: number | null;
  autoPause: boolean | null;
  disabled: boolean;
  t: Translations;
  onChanged: () => void;
}) {
  const toggles: { key: BehaviorKey; label: string; value: boolean }[] = [
    { key: "on_head_detection", label: t.onHead, value: behavior.on_head_detection },
    { key: "smart_pause", label: t.smartPause, value: behavior.smart_pause },
    { key: "touch_control", label: t.touchControls, value: behavior.touch_control },
    { key: "auto_answer", label: t.autoAnswer, value: behavior.auto_answer },
    { key: "comfort_call", label: t.comfortCall, value: behavior.comfort_call },
  ];

  async function set(key: BehaviorKey, on: boolean) {
    await api.setBehavior(key, on).catch(() => {});
    onChanged();
  }

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-col divide-y divide-border/60 rounded-xl border border-border/60 bg-background/40">
        {toggles.map((item) => (
          <div key={item.key} className="flex items-center justify-between gap-4 px-3 py-2.5">
            <Label htmlFor={`behavior-${item.key}`} className="font-normal">
              {item.label}
            </Label>
            <Switch
              id={`behavior-${item.key}`}
              checked={item.value}
              disabled={disabled}
              onCheckedChange={(on) => void set(item.key, on)}
            />
          </div>
        ))}
      </div>

      <Separator />

      <div className="flex flex-col gap-2">
        <Label className="text-muted-foreground">{t.prompts}</Label>
        <Select
          value={prompts ?? "voice"}
          disabled={disabled}
          onValueChange={(value) => {
            void api.setPromptMode(value as PromptMode).catch(() => {});
            onChanged();
          }}
        >
          <SelectTrigger aria-label={t.prompts}>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="voice">{t.promptsVoice}</SelectItem>
            <SelectItem value="tones">{t.promptsTones}</SelectItem>
            <SelectItem value="off">{t.promptsOff}</SelectItem>
          </SelectContent>
        </Select>
      </div>

      <div className="flex flex-col gap-2">
        <Label className="text-muted-foreground">{t.autoPowerOff}</Label>
        <Select
          value={String(autoPowerOff ?? 0)}
          disabled={disabled}
          onValueChange={(value) => {
            void api.setAutoPowerOff(Number(value)).catch(() => {});
            onChanged();
          }}
        >
          <SelectTrigger aria-label={t.autoPowerOff}>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="0">{t.never}</SelectItem>
            <SelectItem value="900">{t.minutes(15)}</SelectItem>
            <SelectItem value="1800">{t.minutes(30)}</SelectItem>
            <SelectItem value="3600">{t.minutes(60)}</SelectItem>
          </SelectContent>
        </Select>
      </div>

      <div className="flex items-center justify-between gap-4 rounded-xl border border-border/60 bg-background/40 px-3 py-3">
        <Label htmlFor="auto-pause" className="font-normal">
          {t.autoPause}
        </Label>
        <Switch
          id="auto-pause"
          checked={autoPause ?? false}
          disabled={disabled}
          onCheckedChange={(on) => {
            void api.setAutoPause(on).catch(() => {});
            onChanged();
          }}
        />
      </div>
    </div>
  );
}

export function Devices({
  peers,
  disabled,
  t,
  onChanged,
}: {
  peers: PeerJson[];
  disabled: boolean;
  t: Translations;
  onChanged: () => void;
}) {
  const [name, setName] = React.useState("");

  async function connect(index: number) {
    await api.connectPeer(index).catch(() => {});
    onChanged();
  }

  async function rename() {
    if (!name.trim()) return;
    await api.rename(name.trim()).catch(() => {});
    setName("");
    onChanged();
  }

  return (
    <div className="flex flex-col gap-4">
      {peers.length === 0 ? <p className="text-xs text-muted-foreground">{t.empty}</p> : null}
      {peers.length > 0 ? (
        <div className="flex flex-col divide-y divide-border/60 rounded-xl border border-border/60 bg-background/40">
          {peers.map((peer) => (
            <div key={peer.index} className="flex items-center justify-between gap-3 px-3 py-2.5">
              <div className="min-w-0">
                <p className="truncate text-sm">{peer.name}</p>
                <p className="text-[11px] text-muted-foreground">
                  {peer.is_this_pc ? t.thisPc : peer.connected ? t.connected : t.disconnected}
                </p>
              </div>
              {!peer.is_this_pc && !peer.connected ? (
                <Button
                  size="sm"
                  variant="outline"
                  disabled={disabled}
                  onClick={() => connect(peer.index)}
                >
                  {t.connect}
                </Button>
              ) : null}
            </div>
          ))}
        </div>
      ) : null}
      <p className="text-xs leading-relaxed text-muted-foreground">{t.multipointHint}</p>

      <Separator />

      <div className="flex flex-col gap-2">
        <Label className="text-muted-foreground">{t.rename}</Label>
        <div className="flex gap-2">
          <Input
            aria-label={t.rename}
            placeholder={t.rename}
            value={name}
            maxLength={30}
            onChange={(event) => setName(event.target.value)}
            className="min-w-0 flex-1"
          />
          <Button size="sm" variant="outline" disabled={!name.trim() || disabled} onClick={rename}>
            {t.save}
          </Button>
        </div>
        <span className="text-[11px] text-muted-foreground">{t.renameHint}</span>
      </div>
    </div>
  );
}
