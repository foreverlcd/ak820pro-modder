import { useCapabilities } from "../capabilities";
import { CABLE_ONLY } from "../link.ts";
import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Direction, LightingConfig, LightingModeInfo } from "../types";
import { Badge, Button, Card, ErrorBanner, Slider, Toggle } from "../components/ui";
import { PageHeader } from "../components/Layout";
import { CustomLightingPaint } from "./CustomLightingPaint";
import { formatError } from "../errors";

const ALL_DIRECTIONS: Direction[] = ["left", "down", "up", "right"];
const APPLY_DEBOUNCE_MS = 80;

/** Spanish display names for the lighting-mode identifiers sent by Rust. */
const MODE_LABELS: Record<string, string> = {
  off: "Apagado",
  static: "Estático",
  "single-on": "Encender al pulsar",
  "single-off": "Apagar al pulsar",
  glittering: "Destellos",
  falling: "Caída",
  colourful: "Multicolor",
  breath: "Respiración",
  spectrum: "Espectro",
  outward: "Expansión",
  scrolling: "Desplazamiento",
  rolling: "Rodante",
  rotating: "Rotación",
  explode: "Explosión",
  launch: "Lanzamiento",
  ripples: "Ondas",
  flowing: "Flujo",
  pulsating: "Pulsante",
  tilt: "Inclinación",
  shuttle: "Vaivén",
  custom: "Personalizado",
};

export function lightingModeLabel(name: string): string {
  return MODE_LABELS[name] ?? name;
}

const DIRECTION_LABELS: Record<Direction, string> = {
  left: "izquierda",
  down: "abajo",
  up: "arriba",
  right: "derecha",
};

function directionLabel(d: string): string {
  return DIRECTION_LABELS[d as Direction] ?? d;
}

export function Lighting() {
  const caps = useCapabilities();
  const legacy = caps?.protocol === "legacy_feature";
  const receiver = caps?.link === "receiver";
  const [modes, setModes] = useState<LightingModeInfo[] | null>(null);
  const [cfg, setCfg] = useState<LightingConfig>({
    mode: "static",
    color: "1793D1",
    secondary: null,
    color_mode: 0,
    effect_mode_type: 0,
    brightness: 3,
    speed: 3,
    direction: "left",
  });
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [autoApplyChoice, setAutoApply] = useState(true);
  // Family B saves every lighting write to flash: dragging a slider or the
  // colour picker would write dozens of times, so only Apply writes there.
  // Unknown counts as family B: caps is null while a board re-enumerates.
  const autoApply = autoApplyChoice && caps?.protocol === "web_output";
  const [lastApplied, setLastApplied] = useState<string | null>(null);

  const pendingTimer = useRef<number | null>(null);
  const inflight = useRef(false);
  const queued = useRef<LightingConfig | null>(null);

  useEffect(() => {
    invoke<LightingModeInfo[]>("list_lighting_modes")
      .then(setModes)
      .catch((e) => setErr(formatError(e)));
  }, []);

  const currentMode = useMemo(
    () => modes?.find((m) => m.name === cfg.mode),
    [modes, cfg.mode],
  );

  async function applyNow(next: LightingConfig) {
    if (inflight.current) {
      queued.current = next;
      return;
    }
    inflight.current = true;
    setBusy(true);
    setErr(null);
    try {
      await invoke("apply_lighting", { config: next });
      setLastApplied(new Date().toLocaleTimeString());
    } catch (e) {
      setErr(formatError(e));
    } finally {
      setBusy(false);
      inflight.current = false;
      const drain = queued.current;
      queued.current = null;
      if (drain) void applyNow(drain);
    }
  }

  function scheduleApply(next: LightingConfig) {
    if (pendingTimer.current !== null) window.clearTimeout(pendingTimer.current);
    pendingTimer.current = window.setTimeout(() => {
      pendingTimer.current = null;
      void applyNow(next);
    }, APPLY_DEBOUNCE_MS);
  }

  function update<K extends keyof LightingConfig>(key: K, value: LightingConfig[K]) {
    const next = { ...cfg, [key]: value };
    setCfg(next);
    if (autoApply) scheduleApply(next);
  }

  function updateColor(v: string) {
    const next = { ...cfg, color: v };
    setCfg(next);
    if (autoApply && v.length === 6) scheduleApply(next);
  }

  if (modes === null) {
    return <p className="text-sm text-fg-2">Cargando modos de iluminación…</p>;
  }

  const hasSecondary = cfg.secondary !== null && cfg.secondary !== undefined;
  const isCustomMode = cfg.mode === "custom";

  return (
    <>
      <PageHeader
        title="Iluminación"
        description={
          isCustomMode
            ? "RGB personalizado por tecla: haga clic en cualquier tecla de la distribución inferior para pintarla."
            : legacy
              ? "Elija un efecto y pulse Aplicar. Este teclado guarda cada cambio en su memoria, así que no se envía nada mientras realiza ajustes."
              : "Efectos globales del teclado. Con la aplicación automática activada, los cambios se aplican al instante."
        }
        action={
          isCustomMode ? null : (
            <div className="flex items-center gap-4">
              {!legacy && (
                <Toggle checked={autoApply} onChange={setAutoApply}>
                  Aplicar automáticamente
                </Toggle>
              )}
              <Button variant="primary" onClick={() => void applyNow(cfg)} disabled={busy}>
                {busy ? "Enviando…" : "Aplicar"}
              </Button>
            </div>
          )
        }
      />

      <ErrorBanner>{err}</ErrorBanner>
      {receiver
        ? <p className="mb-5 text-sm text-fg-2">Conectado por el receptor 2.4G: se admiten los efectos integrados. La pintura por tecla (Personalizado) está disponible solo con cable USB.</p>
        : legacy && <p className="mb-5 text-sm text-fg-2">Esta revisión admite los efectos integrados y la pintura por tecla (Personalizado, distribución ANSI).</p>}

      <div className="grid gap-6">
        <div className="grid gap-6">
        <Card
          title="Modo"
          action={
            lastApplied ? (
              <span className="text-xs text-fg-3">última aplicación: {lastApplied}</span>
            ) : null
          }
        >
          <div className="flex flex-wrap gap-2">
            {modes.filter((m) => receiver || !legacy || caps?.per_key_rgb || m.name !== "custom").map((m) => {
              const isActive = m.name === cfg.mode;
              const cableOnly = receiver && m.name === "custom";
              return (
                <Button
                  key={m.name}
                  variant={isActive ? "ghost-active" : "ghost"}
                  size="sm"
                  onClick={() => update("mode", m.name)}
                  disabled={cableOnly}
                  title={cableOnly ? CABLE_ONLY : m.supports_direction ? `direcciones: ${m.directions.map(directionLabel).join(", ")}` : "sin dirección"}
                >
                  {lightingModeLabel(m.name)}
                </Button>
              );
            })}
          </div>
        </Card>

        {isCustomMode && receiver ? (
          <Card title="Personalizado"><p className="text-sm text-fg-2">{CABLE_ONLY}.</p></Card>
        ) : isCustomMode ? (
          <CustomLightingPaint inheritedConfig={cfg} />
        ) : (
        <>
        <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
          <Card title="Color">
            <div className="flex items-center gap-3">
              <input
                type="color"
                value={"#" + cfg.color}
                onChange={(e) => updateColor(e.target.value.replace("#", "").toUpperCase())}
                className="h-10 w-14"
              />
              <input
                type="text"
                value={cfg.color}
                onChange={(e) => {
                  const v = e.target.value.replace(/[^0-9a-fA-F]/g, "").toUpperCase().slice(0, 6);
                  updateColor(v);
                }}
                placeholder="FFFFFF"
                className="w-28 font-mono uppercase"
              />
              <Badge tone="neutral">principal</Badge>
            </div>

            {!legacy && <div className="mt-5 border-t border-line/60 pt-4">
              <Toggle
                checked={hasSecondary}
                onChange={(v) => update("secondary", v ? "000000" : null)}
              >
                Color secundario (modos bicolor)
              </Toggle>
              {hasSecondary && (
                <div className="mt-3 flex items-center gap-3">
                  <input
                    type="color"
                    value={"#" + (cfg.secondary ?? "000000")}
                    onChange={(e) => update("secondary", e.target.value.replace("#", "").toUpperCase())}
                    className="h-10 w-14"
                  />
                  <input
                    type="text"
                    value={cfg.secondary ?? ""}
                    onChange={(e) => {
                      const v = e.target.value.replace(/[^0-9a-fA-F]/g, "").toUpperCase().slice(0, 6);
                      update("secondary", v);
                    }}
                    placeholder="000000"
                    className="w-28 font-mono uppercase"
                  />
                  <Badge tone="neutral">secundario</Badge>
                </div>
              )}
            </div>}
          </Card>

          <Card
            title="Dirección"
            action={
              !currentMode?.supports_direction && (
                <span className="text-xs text-fg-3">no se usa en este modo</span>
              )
            }
          >
            <div className="flex flex-wrap gap-2">
              {ALL_DIRECTIONS.map((d) => {
                const supported = !currentMode?.supports_direction || currentMode.directions.includes(d);
                const isActive = d === cfg.direction;
                return (
                  <Button
                    key={d}
                    variant={isActive ? "ghost-active" : "ghost"}
                    size="sm"
                    onClick={() => update("direction", d)}
                    disabled={!supported}
                  >
                    {DIRECTION_LABELS[d]}
                  </Button>
                );
              })}
            </div>

            <div className="mt-5 border-t border-line/60 pt-4">
              <p className="mb-2 text-xs uppercase tracking-wider text-fg-2">
                colorMode <span className="ml-1 normal-case text-fg-3">(0 = un color, &gt;0 alterna según el modo)</span>
              </p>
              <input
                type="number"
                min={0}
                max={legacy ? 1 : 255}
                value={cfg.color_mode}
                onChange={(e) =>
                  update("color_mode", Math.max(0, Math.min(legacy ? 1 : 255, Number(e.target.value) || 0)))
                }
                className="w-24 font-mono"
              />
            </div>
          </Card>
        </div>

        <Card title="Niveles">
          <div className="grid grid-cols-1 gap-6 sm:grid-cols-2">
            <Slider label="Brillo" value={cfg.brightness} max={5} onChange={(v) => update("brightness", v)} />
            <Slider label="Velocidad" value={cfg.speed} max={5} onChange={(v) => update("speed", v)} />
          </div>
        </Card>
        </>
        )}
        </div>

      </div>
    </>
  );
}
