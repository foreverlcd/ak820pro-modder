import { createContext, useContext } from "react";

export interface DeviceCapabilities {
  protocol: "web_output" | "legacy_feature";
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
