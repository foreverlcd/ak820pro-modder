import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Connect } from "./views/Connect";
import { Keymap } from "./views/Keymap";
import { Lighting } from "./views/Lighting";
import { Macros } from "./views/Macros";
import { Presets } from "./views/Presets";
import { System } from "./views/System";
import { Tft } from "./views/Tft";
import { CableOnlyFeature, CapabilityContext, DeviceCapabilities, UnavailableFeature } from "./capabilities";
import type { Link } from "./link.ts";
import { LegacySystem } from "./views/LegacySystem";
import { AppSettings } from "./views/AppSettings";
import {
  Layout,
  Plug,
  Bulb,
  Settings,
  Keyboard,
  Macro,
  Screen,
  Preset,
  AppSettingsIcon,
  type NavItem,
} from "./components/Layout";

type Tab =
  | "connect"
  | "lighting"
  | "system"
  | "keymap"
  | "macros"
  | "presets"
  | "tft"
  | "app";

const ICON_PROPS = { size: 16, strokeWidth: 1.6 } as const;

const NAV: NavItem<Tab>[] = [
  { id: "connect", label: "Conectividad", icon: <Plug {...ICON_PROPS} /> },
  { id: "lighting", label: "Iluminación", icon: <Bulb {...ICON_PROPS} /> },
  { id: "system", label: "Sistema", icon: <Settings {...ICON_PROPS} /> },
  { id: "keymap", label: "Teclas y rueda", icon: <Keyboard {...ICON_PROPS} /> },
  { id: "macros", label: "Macros", icon: <Macro {...ICON_PROPS} /> },
  { id: "presets", label: "Preajustes", icon: <Preset {...ICON_PROPS} /> },
  { id: "tft", label: "Pantalla TFT", icon: <Screen {...ICON_PROPS} /> },
  { id: "app", label: "Aplicación", icon: <AppSettingsIcon {...ICON_PROPS} /> },
];

interface ProbeReport {
  connected: boolean;
  interface: number;
  product: string | null;
  link: Link | null;
}

export default function App() {
  const [tab, setTab] = useState<Tab>("connect");
  const [capabilities, setCapabilities] = useState<DeviceCapabilities | null>(null);
  const [probe, setProbe] = useState<ProbeReport | null>(null);

  useEffect(() => {
    let alive = true;

    // Defer first probe by a frame so React finishes mounting cleanly before
    // the first IPC call. Without this we have seen WKWebView freezes that
    // we can't reproduce in Chromium — likely a startup-time ordering issue.
    const start = window.setTimeout(async function tick() {
      if (!alive) return;
      try {
        const p = await invoke<ProbeReport>("probe_device");
        const caps = p.connected ? await invoke<DeviceCapabilities>("get_capabilities") : null;
        if (alive) { setProbe(p); setCapabilities(caps); }
      } catch {
        if (alive) setProbe(null);
      }
      if (alive) window.setTimeout(tick, 4000);
    }, 200);

    return () => {
      alive = false;
      window.clearTimeout(start);
    };
  }, []);

  // Keymap and Macros only exist on family-A firmware. Once the board is
  // known to lack them, drop the tabs instead of showing dead pages; the
  // views still guard themselves while capabilities are unknown. Over the
  // 2.4 GHz receiver the board's family is unknown: the tabs stay and say
  // they need the cable.
  const receiver = capabilities?.link === "receiver";
  const nav = useMemo(
    () =>
      NAV.filter(
        (item) =>
          !capabilities ||
          receiver ||
          (item.id !== "keymap" || capabilities.keymap) &&
            (item.id !== "macros" || capabilities.macros),
      ),
    [capabilities, receiver],
  );
  useEffect(() => {
    if (!nav.some((item) => item.id === tab)) setTab("connect");
  }, [nav, tab]);

  const reconnect = async () => {
    try { await invoke("force_reconnect"); } catch { /* ignored */ }
  };

  return (
    <CapabilityContext.Provider value={capabilities}><Layout
      nav={nav}
      active={tab}
      onSelect={setTab}
      connection={probe ? { connected: probe.connected, product: probe.product, link: probe.link } : undefined}
      onReconnect={reconnect}
      wide={tab === "keymap"}
    >
      {tab === "connect" && <Connect onReconnect={reconnect} />}
      {tab === "lighting" && <Lighting />}
      {tab === "system" && (capabilities?.protocol === "legacy_feature" ? <LegacySystem /> : <System />)}
      {tab === "keymap" && (receiver ? <CableOnlyFeature name="Teclas y rueda" /> : capabilities && !capabilities.keymap ? <UnavailableFeature name="Reasignación de teclas en el teclado" /> : <Keymap />)}
      {tab === "macros" && (receiver ? <CableOnlyFeature name="Macros" /> : capabilities && !capabilities.macros ? <UnavailableFeature name="Macros en el teclado" /> : <Macros />)}
      {tab === "presets" && <Presets />}
      {tab === "tft" && <Tft />}
      {tab === "app" && <AppSettings />}
    </Layout></CapabilityContext.Provider>
  );
}
