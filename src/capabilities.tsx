import { createContext, useContext } from "react";
import { CABLE_ONLY, type Link } from "./link.ts";

export interface DeviceCapabilities {
  protocol: "web_output" | "legacy_feature";
  /** Cable, or the 2.4 GHz receiver (lighting, sleep timer and clock only). */
  link: Link;
  lighting: boolean;
  clock_sync: boolean;
  sleep_timer: boolean;
  device_info: boolean;
  game_mode: boolean;
  keymap: boolean;
  fn_keymap: boolean;
  macros: boolean;
  per_key_rgb: boolean;
  tft_builtin: boolean;
  /** Image/GIF upload to the screen (cable only). */
  tft_upload: boolean;
}

export const CapabilityContext = createContext<DeviceCapabilities | null>(null);
export const useCapabilities = () => useContext(CapabilityContext);

export function UnavailableFeature({ name }: { name: string }) {
  return <div className="rounded-lg border border-line bg-surface p-6">
    <h1 className="mb-3 text-xl font-medium">{name}</h1>
    <p className="text-sm text-fg-2">Este teclado usa un protocolo de firmware distinto. {name} aún no es compatible con esta revisión. No se cambió ningún ajuste del teclado.</p>
    <p className="mt-3 text-sm text-fg-2">Están disponibles la iluminación, el reloj, el temporizador de suspensión y la carga de imágenes/GIF.</p>
  </div>;
}

/** Over the 2.4 GHz receiver? */
export const useReceiver = () => useCapabilities()?.link === "receiver";

/** A feature the receiver can't carry: kept visible, explained, inert. */
export function CableOnlyFeature({ name, detail }: { name: string; detail?: string }) {
  return <div className="rounded-lg border border-line bg-surface p-6">
    <h1 className="mb-3 text-xl font-medium">{name}</h1>
    <p className="text-sm text-fg-1">{CABLE_ONLY}.</p>
    <p className="mt-2 text-sm text-fg-2">{detail ?? "El teclado está conectado por el receptor 2.4G. Conéctelo con el cable USB para usar esta función."}</p>
  </div>;
}

/** One-line notice for a disabled control. */
export function CableOnlyNote({ className = "" }: { className?: string }) {
  return <p className={`text-xs text-fg-3 ${className}`}>{CABLE_ONLY}.</p>;
}
