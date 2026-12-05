import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { DeviceInfo, ProbeReport } from "../types";
import { Badge, Button, Card, ErrorBanner, KVList, Mono, hex4, prettyProduct } from "../components/ui";
import { PageHeader } from "../components/Layout";
import { formatError } from "../errors";
import { linkLabel } from "../link.ts";


export function Connect({ onReconnect }: { onReconnect?: () => void }) {
  const [devices, setDevices] = useState<DeviceInfo[] | null>(null);
  const [probe, setProbe] = useState<ProbeReport | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function refresh() {
    setBusy(true);
    setErr(null);
    try {
      const list = await invoke<DeviceInfo[]>("list_devices");
      setDevices(list);
      const p = await invoke<ProbeReport>("probe_device");
      setProbe(p.connected ? p : null);
    } catch (e) {
      setErr(formatError(e));
    } finally {
      setBusy(false);
    }
  }

  async function reconnect() {
    onReconnect?.();
    await refresh();
  }

  useEffect(() => {
    refresh();
  }, []);

  return (
    <>
      <PageHeader
        title="Conectividad"
        description="Enumeración HID y estado de la interfaz de control."
        action={
          <div className="flex gap-2">
            <Button onClick={reconnect} disabled={busy} title="Descarta el identificador HID en caché y vuelve a abrir el dispositivo">
              Reconectar
            </Button>
            <Button variant="primary" onClick={refresh} disabled={busy}>
              {busy ? "Sondeando…" : "Volver a sondear"}
            </Button>
          </div>
        }
      />

      <ErrorBanner>{err}</ErrorBanner>

      <div className="grid gap-6">
        <Card title="Interfaz de control">
          {probe === null ? (
            <p className="text-sm text-fg-2">Esperando una interfaz del fabricante…</p>
          ) : (
            <KVList
              rows={[
                {
                  label: "Estado",
                  value: probe.connected ? <Badge tone="good">conectado</Badge> : <Badge tone="bad">desconectado</Badge>,
                },
                { label: "Conexión", value: <Badge tone={probe.link === "receiver" ? "accent" : "good"}>{linkLabel(probe.link)}</Badge> },
                { label: "Producto", value: prettyProduct(probe.product) },
                { label: "Interfaz HID", value: <Mono>{probe.interface}</Mono>, mono: true },
                {
                  label: "Firmware",
                  value: probe.firmware_version ? <Mono>{probe.firmware_version}</Mono> : <span className="text-fg-2">{devices?.some((d) => d.is_control && d.protocol === "legacy_feature") ? "este firmware no lo informa" : "(consulte la pestaña Sistema)"}</span>,
                },
              ]}
            />
          )}
          {probe?.link === "receiver" && (
            <p className="mt-4 text-sm text-fg-2">
              Por el receptor 2.4G (0C45:FDFD) se pueden cambiar la iluminación, el temporizador de
              suspensión y el reloj. La iluminación por tecla y la pantalla requieren el cable USB.
              Si el teclado lleva un rato sin usarse se duerme: pulse una tecla antes de enviar un cambio.
            </p>
          )}
        </Card>

        <Card title={`Endpoints HID detectados${devices ? ` · ${devices.length}` : ""}`}>
          {devices === null ? (
            <p className="text-sm text-fg-2">Buscando…</p>
          ) : devices.length === 0 ? (
            <p className="text-sm text-fg-2">No se encontró ningún AK820.</p>
          ) : (
            <div className="overflow-x-auto">
              <table className="w-full text-sm">
                <thead>
                  <tr className="text-left text-xs uppercase tracking-wider text-fg-2">
                    <th className="px-2 py-2 font-normal">interfaz</th>
                    <th className="px-2 py-2 font-normal">página de uso</th>
                    <th className="px-2 py-2 font-normal">vid:pid</th>
                    <th className="px-2 py-2 font-normal">producto</th>
                    <th className="px-2 py-2 font-normal">función</th>
                  </tr>
                </thead>
                <tbody>
                  {devices.map((d) => {
                    const isControl = d.is_control;
                    return (
                      <tr
                        key={`${d.path}:${d.interface}:${d.usage_page}`}
                        className="border-t border-line/60"
                      >
                        <td className="px-2 py-2 font-mono">{d.interface}</td>
                        <td className="px-2 py-2 font-mono">{hex4(d.usage_page)}</td>
                        <td className="px-2 py-2 font-mono">
                          {hex4(d.vid)}:{hex4(d.pid)}
                        </td>
                        <td className="px-2 py-2">{d.product ?? "—"}</td>
                        <td className="px-2 py-2">
                          {isControl ? (
                            <Badge tone="accent">control</Badge>
                          ) : (
                            <span className="text-xs text-fg-3">{d.is_tft ? "carga TFT" : "HID estándar"}</span>
                          )}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          )}
        </Card>
      </div>
    </>
  );
}
