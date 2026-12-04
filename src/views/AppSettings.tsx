import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Badge, Button, Card, ErrorBanner, KVList, Toggle } from "../components/ui";
import { PageHeader } from "../components/Layout";
import { formatError } from "../errors";
import { THEMES, getTheme, setTheme, type ThemeId } from "../theme";

interface AppSettingsView {
  close_to_tray: boolean;
  autostart: boolean;
  tray_available: boolean;
}

type Link = "cable" | "receiver" | "bluetooth" | "none";

interface ClockStatus {
  link: Link;
  last_ok_local: string | null;
  last_route: "cable" | "receiver" | null;
  last_error: string | null;
  last_any_unix: number | null;
}

const LINK_LABEL: Record<Link, string> = {
  cable: "Cable USB",
  receiver: "Receptor 2.4G",
  bluetooth: "Bluetooth (no admite ajustes)",
  none: "No conectado",
};

/** Fixed sample colours per theme, so each option previews its own look. */
const SWATCHES: Record<ThemeId, string[]> = {
  plasma: ["#202326", "#31363b", "#1793d1"],
  panel: ["#0a0a0a", "#1c1c1c", "#46d160"],
  ambar: ["#151210", "#2c2620", "#f58c14"],
};

function formatStamp(unix: number | null): string | null {
  if (!unix) return null;
  return new Date(unix * 1000).toLocaleString("es", {
    day: "2-digit",
    month: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function AppSettings() {
  const [theme, setThemeState] = useState<ThemeId>(getTheme());
  const [settings, setSettings] = useState<AppSettingsView | null>(null);
  const [clock, setClock] = useState<ClockStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    invoke<AppSettingsView>("get_app_settings").then(setSettings).catch((e) => setError(formatError(e)));
    invoke<ClockStatus>("get_clock_status").then(setClock).catch(() => {});
  }, []);

  const chooseTheme = (id: ThemeId) => {
    setTheme(id);
    setThemeState(id);
  };

  async function call<T>(command: string, args: Record<string, unknown>, apply: (v: T) => void) {
    setBusy(true);
    setError(null);
    try {
      apply(await invoke<T>(command, args));
    } catch (e) {
      setError(formatError(e));
    } finally {
      setBusy(false);
    }
  }

  const lastSync = clock?.last_ok_local
    ? `Hoy a las ${clock.last_ok_local}${clock.last_route === "receiver" ? " (receptor 2.4G)" : " (cable)"}`
    : formatStamp(clock?.last_any_unix ?? null) ?? "Sin registro en esta sesión";

  return (
    <>
      <PageHeader
        title="Aplicación"
        description="Apariencia, bandeja del sistema y sincronización automática de la hora."
      />
      <ErrorBanner>{error}</ErrorBanner>
      <div className="grid gap-6">
        <Card title="Tema">
          <div role="radiogroup" aria-label="Tema de la interfaz" className="grid grid-cols-3 gap-3">
            {THEMES.map((t) => {
              const active = t.id === theme;
              return (
                <button
                  key={t.id}
                  role="radio"
                  aria-checked={active}
                  onClick={() => chooseTheme(t.id)}
                  className={[
                    "flex flex-col gap-2 rounded border p-3 text-left transition-colors",
                    active
                      ? "border-accent-500 bg-accent-glow"
                      : "border-line bg-surface-base hover:border-line-strong",
                  ].join(" ")}
                >
                  <span className="flex h-6 overflow-hidden rounded-sm border border-line" aria-hidden>
                    {SWATCHES[t.id].map((c, i) => (
                      <span key={c} className={i === 2 ? "w-1/5" : "flex-1"} style={{ background: c }} />
                    ))}
                  </span>
                  <span className="flex items-center justify-between text-sm font-medium text-fg-0">
                    {t.label}
                    {active && <Badge tone="accent">Activo</Badge>}
                  </span>
                  <span className="text-xs text-fg-2">{t.description}</span>
                </button>
              );
            })}
          </div>
        </Card>

        <Card title="Bandeja del sistema">
          <div className="flex flex-col gap-4">
            <Toggle
              checked={!!settings?.close_to_tray}
              disabled={busy || !settings?.tray_available}
              onChange={(enabled) => call<AppSettingsView>("set_close_to_tray", { enabled }, setSettings)}
            >
              Al cerrar la ventana, seguir en la bandeja
            </Toggle>
            <Toggle
              checked={!!settings?.autostart}
              disabled={busy || !settings}
              onChange={(enabled) => call<AppSettingsView>("set_autostart", { enabled }, setSettings)}
            >
              Iniciar con la sesión (oculta en la bandeja)
            </Toggle>
            <p className="text-xs text-fg-3">
              {settings && !settings.tray_available
                ? "No se encontró una bandeja del sistema: al cerrar la ventana la aplicación se cierra."
                : "En la bandeja la ventana se cierra del todo para no gastar memoria; ábrala de nuevo desde el icono."}
            </p>
          </div>
        </Card>

        <Card title="Hora del teclado">
          <KVList
            rows={[
              { label: "Conexión", value: clock ? LINK_LABEL[clock.link] : "…" },
              { label: "Última sincronización", value: clock ? lastSync : "…" },
              ...(clock?.last_error ? [{ label: "Último error", value: clock.last_error }] : []),
            ]}
          />
          <p className="mb-4 mt-4 text-sm text-fg-2">
            La hora se ajusta sola al conectar el teclado o el receptor, al volver de la suspensión, una vez al
            día y cuando cambia el horario (verano/invierno o zona horaria), mientras la aplicación esté abierta
            o en la bandeja.
          </p>
          <Button
            variant="primary"
            disabled={busy || !clock || clock.link === "none" || clock.link === "bluetooth"}
            onClick={() => call<ClockStatus>("sync_clock_now", {}, setClock)}
          >
            Sincronizar hora ahora
          </Button>
        </Card>
      </div>
    </>
  );
}
