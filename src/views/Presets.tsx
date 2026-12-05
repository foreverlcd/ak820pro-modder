/**
 * Presets view — curated cross-cutting profiles (lighting + keymap
 * overrides) for common use-cases like FPS gaming,
 * dev workflows, office days.
 *
 * Apply flow:
 *   1. User picks a preset card.
 *   2. Modal opens with per-component toggles (lighting / keymap / fn)
 *      so the user can take just the parts they want.
 *   3. Confirm → backend executes via `apply_preset` and returns a report.
 *   4. Report is rendered inline so the user sees exactly what changed.
 *
 * Applying is **additive**: it patches the current state, doesn't wipe
 * anything first. Keymap overrides only touch the listed slots — the
 * user's other remaps survive.
 */

import { useEffect, useMemo, useState } from "react";
import { useCapabilities } from "../capabilities";
import { CABLE_ONLY } from "../link.ts";
import { invoke } from "@tauri-apps/api/core";
import { Badge, Button, Card, ErrorBanner } from "../components/ui";
import { PageHeader } from "../components/Layout";
import type {
  ApplyPresetOptions,
  ApplyPresetReport,
  Preset,
} from "../types";
import { formatError } from "../errors";
import { lightingModeLabel } from "./Lighting";
import {
  Briefcase,
  Crosshair,
  Layers,
  Music,
  Radio,
  Terminal,
  X,
  type LucideIcon,
} from "lucide-react";

/** Category ids come from Rust in English; these are display-only labels. */
const ALL_CATEGORIES = "All";
const CATEGORY_LABELS: Record<string, string> = {
  [ALL_CATEGORIES]: "Todos",
  Gaming: "Juegos",
  Dev: "Desarrollo",
  Office: "Oficina",
  Creative: "Creativo",
  Lifestyle: "Estilo de vida",
};
const CATEGORY_ICONS: Record<string, LucideIcon> = {
  Gaming: Crosshair,
  Dev: Terminal,
  Office: Briefcase,
  Creative: Music,
  Lifestyle: Radio,
};

function categoryLabel(category: string): string {
  return CATEGORY_LABELS[category] ?? category;
}

function CategoryIcon({ category, size }: { category: string; size: number }) {
  const Icon = CATEGORY_ICONS[category] ?? Layers;
  return <Icon size={size} strokeWidth={1.6} className="shrink-0 text-fg-1" aria-hidden />;
}


export function Presets() {
  const [presets, setPresets] = useState<Preset[] | null>(null);
  const [activeCategory, setActiveCategory] = useState<string>(ALL_CATEGORIES);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [reviewing, setReviewing] = useState<Preset | null>(null);
  const [lastReport, setLastReport] = useState<{ preset: Preset; report: ApplyPresetReport } | null>(null);

  useEffect(() => {
    invoke<Preset[]>("list_presets")
      .then(setPresets)
      .catch((e) => setErr(formatError(e)));
  }, []);

  const categories = useMemo(() => {
    if (!presets) return [ALL_CATEGORIES];
    const set = new Set(presets.map((p) => p.category));
    return [ALL_CATEGORIES, ...Array.from(set)];
  }, [presets]);

  const visible = useMemo(() => {
    if (!presets) return [];
    if (activeCategory === ALL_CATEGORIES) return presets;
    return presets.filter((p) => p.category === activeCategory);
  }, [presets, activeCategory]);

  async function commit(preset: Preset, opts: ApplyPresetOptions) {
    setBusy(true);
    setErr(null);
    try {
      const report = await invoke<ApplyPresetReport>("apply_preset", {
        id: preset.id,
        options: opts,
      });
      setLastReport({ preset, report });
      setReviewing(null);
    } catch (e) {
      setErr(formatError(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <PageHeader
        title="Preajustes"
        description="Perfiles completos con un solo clic. Cada preajuste ajusta la iluminación y (en los teclados compatibles) la reasignación de teclas para un uso concreto. Se aplica de forma aditiva: el resto de sus ajustes se conserva."
      />

      <ErrorBanner>{err}</ErrorBanner>

      {lastReport && <ReportBanner report={lastReport.report} preset={lastReport.preset} onDismiss={() => setLastReport(null)} />}

      {presets === null ? (
        <p className="text-sm text-fg-2">Cargando preajustes…</p>
      ) : (
        <>
          <div className="mb-5 flex flex-wrap gap-2">
            {categories.map((c) => (
              <Button
                key={c}
                size="sm"
                variant={activeCategory === c ? "ghost-active" : "ghost"}
                onClick={() => setActiveCategory(c)}
              >
                {categoryLabel(c)}
              </Button>
            ))}
          </div>

          <div className="grid grid-cols-1 gap-4 md:grid-cols-2 xl:grid-cols-3">
            {visible.map((p) => (
              <PresetCard key={p.id} preset={p} onPick={() => setReviewing(p)} disabled={busy} />
            ))}
          </div>
        </>
      )}

      {reviewing && (
        <ApplyModal
          preset={reviewing}
          busy={busy}
          onCancel={() => setReviewing(null)}
          onApply={(opts) => void commit(reviewing, opts)}
        />
      )}
    </>
  );
}

/* ---------------------------------------------------- card -- */

function PresetCard({
  preset,
  onPick,
  disabled,
}: {
  preset: Preset;
  onPick: () => void;
  disabled: boolean;
}) {
  const componentBadges: string[] = [];
  if (preset.lighting) componentBadges.push("Iluminación");
  if (preset.keymap_overrides.length > 0) componentBadges.push(`Teclas (${preset.keymap_overrides.length})`);
  if (preset.fn_keymap_overrides.length > 0) componentBadges.push(`Fn (${preset.fn_keymap_overrides.length})`);

  return (
    <Card>
      <div className="flex items-start gap-3">
        <span className="pt-0.5"><CategoryIcon category={preset.category} size={22} /></span>
        <div className="min-w-0 flex-1">
          <div className="mb-1 flex items-baseline gap-2">
            <h3 className="truncate text-base font-medium text-fg-0">{preset.name}</h3>
            <Badge tone="neutral">{categoryLabel(preset.category)}</Badge>
          </div>
          <p className="mb-3 text-sm text-fg-2">{preset.description}</p>
          <div className="mb-3 flex flex-wrap gap-1.5">
            {componentBadges.map((b) => (
              <span key={b} className="rounded-sm border border-line/60 bg-surface-base px-1.5 py-0.5 text-[10px] uppercase tracking-wider text-fg-3">
                {b}
              </span>
            ))}
          </div>
          <Button size="sm" variant="primary" onClick={onPick} disabled={disabled}>
            Revisar y aplicar
          </Button>
        </div>
      </div>
    </Card>
  );
}

/* ---------------------------------------------------- apply modal -- */

function ApplyModal({
  preset,
  busy,
  onCancel,
  onApply,
}: {
  preset: Preset;
  busy: boolean;
  onCancel: () => void;
  onApply: (opts: ApplyPresetOptions) => void;
}) {
  const caps = useCapabilities();
  const receiver = caps?.link === "receiver";
  const keymapAvailable = !receiver && caps?.keymap !== false;
  const keymapMissing = receiver ? CABLE_ONLY : "No compatible con esta revisión del teclado";
  const [opts, setOpts] = useState<ApplyPresetOptions>({
    lighting: preset.lighting !== null,
    keymap: keymapAvailable && preset.keymap_overrides.length > 0,
    fn_keymap: keymapAvailable && preset.fn_keymap_overrides.length > 0,
  });
  const nothingPicked = !opts.lighting && !opts.keymap && !opts.fn_keymap;

  return (
    <div
      role="dialog"
      aria-modal
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 px-4 py-8"
      onClick={onCancel}
    >
      <div
        className="w-full max-w-lg rounded-lg border border-line bg-surface-elevated shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <header className="border-b border-line px-5 pb-3 pt-4">
          <div className="flex items-baseline gap-2">
            <span className="self-center"><CategoryIcon category={preset.category} size={18} /></span>
            <h2 className="text-base font-medium text-fg-0">Aplicar: {preset.name}</h2>
          </div>
          <p className="mt-1 text-xs text-fg-3">{preset.description}</p>
        </header>

        <div className="space-y-3 px-5 py-4">
          <p className="text-xs text-fg-2">Elija qué aplicar: las partes sin marcar del teclado no se modifican.</p>
          <Option
            label="Iluminación"
            available={preset.lighting !== null}
            checked={opts.lighting}
            onToggle={(v) => setOpts({ ...opts, lighting: v })}
            detail={preset.lighting ? `Modo ${lightingModeLabel(preset.lighting.mode)}, #${preset.lighting.color}, brillo ${preset.lighting.brightness}/5` : "El preajuste no define iluminación"}
          />
          <Option
            label="Reasignaciones de la capa base"
            available={keymapAvailable && preset.keymap_overrides.length > 0}
            checked={opts.keymap}
            onToggle={(v) => setOpts({ ...opts, keymap: v })}
            detail={!keymapAvailable ? keymapMissing : preset.keymap_overrides.length > 0 ? `Se modificarán ${preset.keymap_overrides.length} ranura(s). Las demás quedan como están.` : "El preajuste no cambia teclas de la capa base"}
          />
          <Option
            label="Reasignaciones de la capa Fn"
            available={keymapAvailable && preset.fn_keymap_overrides.length > 0}
            checked={opts.fn_keymap}
            onToggle={(v) => setOpts({ ...opts, fn_keymap: v })}
            detail={!keymapAvailable ? keymapMissing : preset.fn_keymap_overrides.length > 0 ? `Se modificarán ${preset.fn_keymap_overrides.length} ranura(s) de la capa Fn.` : "El preajuste no cambia teclas de la capa Fn"}
          />
        </div>

        <footer className="flex items-center justify-end gap-2 border-t border-line px-5 py-3">
          <Button size="sm" variant="ghost" onClick={onCancel} disabled={busy}>
            Cancelar
          </Button>
          <Button size="sm" variant="primary" onClick={() => onApply(opts)} disabled={busy || nothingPicked}>
            {busy ? "Aplicando…" : "Aplicar"}
          </Button>
        </footer>
      </div>
    </div>
  );
}

function Option({
  label,
  available,
  checked,
  detail,
  onToggle,
}: {
  label: string;
  available: boolean;
  checked: boolean;
  detail: string;
  onToggle: (v: boolean) => void;
}) {
  return (
    <label
      className={[
        "flex cursor-pointer items-start gap-3 rounded-md border px-3 py-2",
        available ? "border-line bg-surface-base hover:border-line-strong" : "border-line/40 bg-surface-base/40 opacity-50",
      ].join(" ")}
    >
      <input
        type="checkbox"
        checked={available && checked}
        disabled={!available}
        onChange={(e) => onToggle(e.target.checked)}
        className="mt-0.5 h-4 w-4 accent-accent-500"
      />
      <div className="min-w-0 flex-1">
        <p className="text-sm font-medium text-fg-0">{label}</p>
        <p className="mt-0.5 text-xs text-fg-3">{detail}</p>
      </div>
    </label>
  );
}

/* ---------------------------------------------------- report -- */

function ReportBanner({
  report,
  preset,
  onDismiss,
}: {
  report: ApplyPresetReport;
  preset: Preset;
  onDismiss: () => void;
}) {
  const parts: string[] = [];
  if (report.lighting_applied) parts.push("iluminación aplicada");
  if (report.keymap_slots_changed > 0) parts.push(`${report.keymap_slots_changed} ${report.keymap_slots_changed === 1 ? "tecla reasignada" : "teclas reasignadas"} en la capa base`);
  if (report.fn_keymap_slots_changed > 0) parts.push(`${report.fn_keymap_slots_changed} ${report.fn_keymap_slots_changed === 1 ? "tecla reasignada" : "teclas reasignadas"} en la capa Fn`);
  const summary = parts.length === 0 ? "No se aplicó nada (no se seleccionó ningún componente)." : parts.join(", ") + ".";

  return (
    <div className="mb-4 flex items-start gap-3 rounded-md border border-good/40 bg-good/10 px-3 py-2">
      <span className="pt-0.5"><CategoryIcon category={preset.category} size={16} /></span>
      <div className="min-w-0 flex-1">
        <p className="text-sm font-medium text-fg-0">Aplicado: {preset.name}</p>
        <p className="mt-0.5 text-xs text-fg-2">{summary}</p>
      </div>
      <button onClick={onDismiss} className="shrink-0 text-fg-3 hover:text-fg-0" aria-label="Descartar">
        <X size={14} strokeWidth={1.8} />
      </button>
    </div>
  );
}
