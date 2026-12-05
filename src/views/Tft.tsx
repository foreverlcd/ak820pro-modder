/**
 * TFT Display view (Phase 5c/5d).
 *
 * Three top-level controls:
 *
 * 1. **Preset picker** — 12 entries: 2 diagnostic patterns at the top
 *    (Quadrants, Border) so a contributor verifying a fresh build sees
 *    them first, then 10 decorative test colours / gradients / cycles.
 * 2. **Custom image upload** — pick a PNG / JPEG / GIF from disk; the
 *    backend decodes, resizes (Fill / Contain / Stretch), quantises to
 *    RGB565, and uploads via the same chunked-write path the presets
 *    use. GIFs become multi-frame animations up to the device's
 *    `tftMaxFrames` budget (≈ 30 frames).
 * 3. **Factory Default** — restore the firmware's boot-time animation
 *    (`SET_TFT_BUILT_IN_INDEX(0)`). Useful when an upload looks broken
 *    and you want the panel back to a known state.
 * 4. **Clock sync** — set the keyboard RTC behind the stock clock page.
 *
 * Uploads run against a different HID interface (0xFF67) than the rest
 * of the app and are serialised in the backend (`tft_io.rs`). Each
 * upload returns a report saying whether the keyboard acknowledged the
 * chunks or the backend fell back to pacing them, which is shown in the
 * Status card for hardware testing.
 */
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useCapabilities } from "../capabilities";
import { CABLE_ONLY } from "../link.ts";
import type { DeviceInfo } from "../types";
import { confirm, open as openDialog } from "@tauri-apps/plugin-dialog";
import { Badge, Button, Card, ErrorBanner } from "../components/ui";
import { PageHeader } from "../components/Layout";
import { formatError } from "../errors";

interface TftPresetInfo {
  id: string;
  display_name: string;
  description: string;
  frame_count: number;
  total_ms: number;
}

type FitMode = "fill" | "contain" | "stretch";

const FIT_LABELS: Record<FitMode, string> = {
  fill: "Rellenar",
  contain: "Contener",
  stretch: "Estirar",
};

/** Mirrors `ak820_protocol::commands::tft::TftUploadReport`. */
interface TftUploadReport {
  chunks: number;
  acknowledged: number;
  paced_ms: number | null;
  elapsed_ms: number;
}

/** Mirrors `ak820_protocol::commands::clock::TftDateTime`. */
interface TftDateTime {
  year: number;
  month: number;
  day: number;
  hour: number;
  minute: number;
  second: number;
  weekday: number;
}

function uploadSummary(r: TftUploadReport): string {
  const took = formatDuration(r.elapsed_ms);
  return r.paced_ms === null
    ? `${r.chunks} bloques, todos confirmados por el teclado, en ${took}.`
    : `${r.chunks} bloques en ${took}; el teclado confirmó ${r.acknowledged} y el resto se envió con pausas de ${r.paced_ms} ms.`;
}

const pad2 = (n: number) => String(n).padStart(2, "0");

function formatDuration(ms: number): string {
  if (ms < 1000) return `${ms} ms`;
  const s = ms / 1000;
  if (s < 60) return `${s.toFixed(1)} s`;
  const m = Math.floor(s / 60);
  return `${m}m ${Math.round(s - m * 60)}s`;
}

export function Tft() {
  const caps = useCapabilities();
  const legacy = caps?.protocol === "legacy_feature";
  // The screen can't be reached through the 2.4 GHz receiver; the clock can.
  const noScreen = caps?.tft_upload === false;
  const [presets, setPresets] = useState<TftPresetInfo[] | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [info, setInfo] = useState<string | null>(null);
  const [fit, setFit] = useState<FitMode>("fill");

  useEffect(() => {
    invoke<TftPresetInfo[]>("list_tft_presets")
      .then((list) => {
        setPresets(list);
        if (list.length > 0) setSelected(list[0].id);
      })
      .catch((e) => setErr(formatError(e)));
  }, []);

  async function confirmLegacyUpload(): Promise<boolean | null> {
    const devices = await invoke<DeviceInfo[]>("list_devices");
    const legacy = devices.some((d) => d.is_tft && d.protocol === "legacy_feature");
    if (!legacy) return false;
    const accepted = await confirm(
      "Este teclado usa el protocolo de pantalla antiguo. La carga reemplazará la animación guardada. Si la transferencia falla, puede perderse la animación anterior y será necesario volver a cargarla. ¿Desea continuar?",
      { title: "Reemplazar animación TFT", kind: "warning" },
    );
    return accepted ? true : null;
  }

  async function applyPreset() {
    if (!selected) return;
    setBusy(true);
    setErr(null);
    setInfo(null);
    try {
      const allowLegacy = await confirmLegacyUpload();
      if (allowLegacy === null) return;
      const report = await invoke<TftUploadReport>("apply_tft_preset", {
        id: selected,
        allowLegacy,
      });
      const p = presets?.find((x) => x.id === selected);
      setInfo(
        p
          ? `Se cargó ${p.display_name} (${p.frame_count} ${p.frame_count === 1 ? "fotograma" : "fotogramas"}, ${formatDuration(p.total_ms)}). ${uploadSummary(report)}`
          : `Carga completada. ${uploadSummary(report)}`,
      );
    } catch (e) {
      setErr(formatError(e));
    } finally {
      setBusy(false);
    }
  }

  async function uploadImage() {
    setBusy(true);
    setErr(null);
    setInfo(null);
    try {
      const path = await openDialog({
        multiple: false,
        directory: false,
        filters: [
          {
            name: "Imagen",
            extensions: ["png", "jpg", "jpeg", "gif"],
          },
        ],
      });
      if (typeof path !== "string") {
        // User cancelled.
        return;
      }
      const allowLegacy = await confirmLegacyUpload();
      if (allowLegacy === null) return;
      const report = await invoke<TftUploadReport>("apply_tft_image", { path, fit, allowLegacy });
      const name = path.split("/").pop() ?? path;
      setInfo(`Se cargó ${name} (ajuste: ${FIT_LABELS[fit].toLowerCase()}). ${uploadSummary(report)}`);
    } catch (e) {
      setErr(formatError(e));
    } finally {
      setBusy(false);
    }
  }

  async function factoryDefault() {
    setBusy(true);
    setErr(null);
    setInfo(null);
    try {
      await invoke("tft_factory_default");
      setInfo("Se restauró la animación predeterminada del firmware.");
    } catch (e) {
      setErr(formatError(e));
    } finally {
      setBusy(false);
    }
  }

  async function syncClock() {
    setBusy(true);
    setErr(null);
    setInfo(null);
    try {
      const t = await invoke<TftDateTime>("tft_sync_clock");
      setInfo(
        `Reloj del teclado ajustado a ${t.year}-${pad2(t.month)}-${pad2(t.day)} ${pad2(t.hour)}:${pad2(t.minute)}:${pad2(t.second)}.`,
      );
    } catch (e) {
      setErr(formatError(e));
    } finally {
      setBusy(false);
    }
  }

  const current = presets?.find((p) => p.id === selected);

  return (
    <>
      <PageHeader
        title="Pantalla TFT"
        description={
          "Elija un preajuste, cargue su propia imagen o GIF, o restaure la animación de fábrica."
        }
        action={
          <div className="flex items-center gap-2">
            <Button variant="ghost" onClick={() => void factoryDefault()} disabled={busy || legacy || noScreen} title={noScreen ? CABLE_ONLY : undefined}>
              Restaurar de fábrica
            </Button>
            {current && (
              <Button variant="primary" onClick={() => void applyPreset()} disabled={busy || !selected || noScreen} title={noScreen ? CABLE_ONLY : undefined}>
                {busy ? "Procesando…" : `Aplicar · ${current.display_name}`}
              </Button>
            )}
          </div>
        }
      />

      <ErrorBanner>{err}</ErrorBanner>
      {noScreen && <p className="mb-5 rounded-md border border-line bg-surface-base px-3 py-2 text-sm text-fg-1">{CABLE_ONLY}: imágenes, GIF y animaciones de la pantalla. El teclado está conectado por el receptor 2.4G; el reloj sí se puede sincronizar.</p>}
      {legacy && !noScreen && <p className="mb-5 text-sm text-fg-2">Se admite la carga de imágenes y GIF. La selección de la animación de fábrica no está disponible en esta revisión.</p>}

      <div className="grid gap-6">
        <Card
          title={
            <span className="inline-flex items-center gap-2">
              <span>Imagen personalizada</span>
              <Badge tone="neutral">Beta</Badge>
            </span>
          }
        >
          <p className="text-sm text-fg-2">
            Elija un archivo <code>.png</code>, <code>.jpg</code> o <code>.gif</code> del disco:
            se decodifica, se redimensiona a 128 × 128, se cuantiza a RGB565 y se carga.
            Los GIF se convierten en animaciones de varios fotogramas (recortadas a
            ≈ 30 fotogramas, el límite del firmware por carga).
          </p>
          <div className="mt-3 flex flex-wrap items-center gap-3">
            <Button variant="primary" onClick={() => void uploadImage()} disabled={busy || noScreen} title={noScreen ? CABLE_ONLY : undefined}>
              {busy ? "Procesando…" : "Elegir imagen…"}
            </Button>
            <span className="text-xs uppercase tracking-wider text-fg-3">Ajuste:</span>
            <div className="inline-flex overflow-hidden rounded-md border border-line">
              {(["fill", "contain", "stretch"] as FitMode[]).map((mode) => (
                <button
                  key={mode}
                  type="button"
                  onClick={() => setFit(mode)}
                  disabled={busy || noScreen}
                  className={[
                    "px-3 py-1.5 text-xs font-medium uppercase tracking-wider transition",
                    fit === mode
                      ? "bg-accent-500/30 text-fg-0"
                      : "bg-surface-raised text-fg-2 hover:bg-surface-elevated",
                  ].join(" ")}
                >
                  {FIT_LABELS[mode]}
                </button>
              ))}
            </div>
          </div>
          <p className="mt-3 text-xs text-fg-3">
            <strong>Rellenar</strong> = recorta el centro en un cuadrado (de borde
            a borde, como la herramienta web de AJAZZ). <strong>Contener</strong> =
            añade franjas negras para conservar la imagen completa.
            <strong> Estirar</strong> = escala cada eje por separado (solo es útil
            si ya recortó la imagen en un cuadrado).
          </p>
        </Card>

        <Card
          title={
            <span className="inline-flex items-center gap-2">
              <span>Preajustes</span>
              <Badge tone="neutral">Beta</Badge>
            </span>
          }
        >
          {presets === null ? (
            <p className="text-sm text-fg-3">Cargando preajustes…</p>
          ) : (
            <>
              <p className="text-sm text-fg-2">
                12 animaciones generadas: primero 2 patrones de diagnóstico
                (Quadrants, Border) para comprobar que la pantalla muestra toda el
                área de 128 × 128, y después 10 colores, degradados y ciclos de
                prueba decorativos. En una compilación nueva, empiece con{" "}
                <span className="font-medium text-fg-1">Diagnostic · Quadrants</span>:
                si se ven los 4 cuadrantes de color, la pila de protocolo y las
                dimensiones son correctas.
              </p>
              <div className="mt-4 grid grid-cols-1 gap-2 sm:grid-cols-2">
                {presets.map((p) => {
                  const isActive = p.id === selected;
                  const isDiagnostic = p.id.startsWith("diagnostic-");
                  return (
                    <button
                      key={p.id}
                      type="button"
                      onClick={() => setSelected(p.id)}
                      className={[
                        "flex flex-col items-start rounded-lg border px-3 py-2.5 text-left transition",
                        isActive
                          ? "border-accent-500/60 bg-accent-500/15 text-fg-0"
                          : isDiagnostic
                          ? "border-warn/40 bg-warn/5 text-fg-1 hover:border-warn/60"
                          : "border-line bg-surface-raised text-fg-1 hover:border-line-strong",
                      ].join(" ")}
                    >
                      <span className="flex w-full items-center justify-between">
                        <span className="font-medium">{p.display_name}</span>
                        <span className="text-[10px] uppercase tracking-wider text-fg-3">
                          {p.frame_count} fot. · {formatDuration(p.total_ms)}
                        </span>
                      </span>
                      <span className="mt-1 text-xs text-fg-2">{p.description}</span>
                    </button>
                  );
                })}
              </div>
            </>
          )}
        </Card>

        {info && (
          <Card title="Estado">
            <p className="text-sm text-fg-1">{info}</p>
          </Card>
        )}

        <Card
          title={
            <span className="inline-flex items-center gap-2">
              <span>Reloj y página de pantalla</span>
              <Badge tone="neutral">Beta</Badge>
            </span>
          }
        >
          <p className="text-sm text-fg-2">
            El teclado tiene su propio reloj para la página de reloj de fábrica de
            la pantalla TFT. <strong>Sincronizar reloj</strong> lo ajusta a la hora
            local de este equipo.
          </p>
          <p className="mt-2 text-sm text-fg-2">
            ¿Sigue viendo la animación de fábrica o el reloj después de una carga?
            Con el firmware de fábrica, <strong>Fn + Delete</strong> (<strong>Fn + Entf</strong>{" "}
            en teclados alemanes) cambia la página de la pantalla entre el reloj y
            su animación.
          </p>
          <div className="mt-3">
            <Button variant="ghost" onClick={() => void syncClock()} disabled={busy}>
              {busy ? "Procesando…" : "Sincronizar reloj"}
            </Button>
          </div>
        </Card>
      </div>
    </>
  );
}
