import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Connect } from "./views/Connect";
import { Keymap } from "./views/Keymap";
import { Lighting } from "./views/Lighting";
import { Macros } from "./views/Macros";
import { Presets } from "./views/Presets";
import { System } from "./views/System";
import { Tft } from "./views/Tft";
import { CapabilityContext, DeviceCapabilities, UnavailableFeature } from "./capabilities";
import { LegacySystem } from "./views/LegacySystem";
import {
  Layout,
  Plug,
  Bulb,
  Settings,
  Keyboard,
  Macro,
  Screen,
  Preset,
  type NavItem,
} from "./components/Layout";

type Tab =
  | "connect"
  | "lighting"
  | "system"
  | "keymap"
  | "macros"
  | "presets"
  | "tft";

const ICON_PROPS = { size: 16, strokeWidth: 1.6 } as const;

const NAV: NavItem<Tab>[] = [
  { id: "connect", label: "Connectivity", icon: <Plug {...ICON_PROPS} /> },
  { id: "lighting", label: "Lighting", icon: <Bulb {...ICON_PROPS} /> },
  { id: "system", label: "System", icon: <Settings {...ICON_PROPS} /> },
  { id: "keymap", label: "Keymap & Knob", icon: <Keyboard {...ICON_PROPS} /> },
  { id: "macros", label: "Macros", icon: <Macro {...ICON_PROPS} /> },
  { id: "presets", label: "Presets", icon: <Preset {...ICON_PROPS} /> },
  { id: "tft", label: "TFT Display", icon: <Screen {...ICON_PROPS} /> },
];

interface ProbeReport {
  connected: boolean;
  interface: number;
  product: string | null;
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
  // views still guard themselves while capabilities are unknown.
  const nav = useMemo(
    () =>
      NAV.filter(
        (item) =>
          !capabilities ||
          (item.id !== "keymap" || capabilities.keymap) &&
            (item.id !== "macros" || capabilities.macros),
      ),
    [capabilities],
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
      connection={probe ? { connected: probe.connected, product: probe.product } : undefined}
      onReconnect={reconnect}
      wide={tab === "keymap"}
    >
      {tab === "connect" && <Connect onReconnect={reconnect} />}
      {tab === "lighting" && <Lighting />}
      {tab === "system" && (capabilities?.protocol === "legacy_feature" ? <LegacySystem /> : <System />)}
      {tab === "keymap" && (capabilities && !capabilities.keymap ? <UnavailableFeature name="Onboard key remapping" /> : <Keymap />)}
      {tab === "macros" && (capabilities && !capabilities.macros ? <UnavailableFeature name="Onboard macros" /> : <Macros />)}
      {tab === "presets" && <Presets />}
      {tab === "tft" && <Tft />}
    </Layout></CapabilityContext.Provider>
  );
}
