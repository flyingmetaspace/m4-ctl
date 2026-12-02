import * as React from "react";
import { api, type Settings } from "@/lib/tauri";
import { translations, type Language } from "@/lib/translations";

export type Profile = {
  id: string;
  name: string;
  mode: "adaptive" | "custom" | "off";
  antiwind: number;
  transparency: number;
};

export function usePreferences() {
  const [language, setLanguage] = React.useState<Language>(() => {
    const value = localStorage.getItem("m4-language");
    return value === "en" || value === "ru" ? value : navigator.language.startsWith("ru") ? "ru" : "en";
  });
  const [closeToTray, setCloseToTray] = React.useState(() => localStorage.getItem("m4-close-to-tray") === "true");
  const [settings, setSettings] = React.useState<Settings | null>(null);

  React.useEffect(() => {
    void api.getSettings().then(setSettings).catch(() => setSettings(null));
  }, []);

  React.useEffect(() => {
    localStorage.setItem("m4-language", language);
    document.documentElement.lang = language;
    if (settings) void api.setSettings({ ...settings, language }).catch(() => {});
  }, [language, settings]);

  React.useEffect(() => {
    localStorage.setItem("m4-close-to-tray", String(closeToTray));
    if (settings) void api.setSettings({ ...settings, close_to_tray: closeToTray }).catch(() => {});
  }, [closeToTray, settings]);

  const t = translations[language];
  return { language, setLanguage, closeToTray, setCloseToTray, settings, setSettings, t };
}
