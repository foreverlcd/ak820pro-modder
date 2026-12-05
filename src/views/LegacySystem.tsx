import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { DeviceInfo } from "../types";
import { Badge, Button, Card, ErrorBanner, KVList, Mono, hex4 } from "../components/ui";
import { PageHeader } from "../components/Layout";
import { formatError } from "../errors";
import { linkLabel, type Link } from "../link.ts";

/** `device` is the cable control endpoint, absent over the receiver. */
interface Status { link: Link; device: DeviceInfo | null; battery: { percent: number | null; wired_full: boolean } }

export function LegacySystem() {
  const [status, setStatus] = useState<Status | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  async function refresh() {
    setBusy(true); setError(null);
    try { setStatus(await invoke<Status>("get_legacy_status")); }
    catch (e) { setError(formatError(e)); }
    finally { setBusy(false); }
  }
  useEffect(() => { void refresh(); }, []);

  async function apply(command: string, args: Record<string, unknown>, message: string) {
    setBusy(true); setError(null); setNotice(null);
    try { await invoke(command, args); setNotice(message); }
    catch (e) { setError(formatError(e)); }
    finally { setBusy(false); }
  }

  return <>
    <PageHeader title="Sistema" description="Estado del teclado, reloj y temporizador de suspensión." action={<Button onClick={refresh} disabled={busy}>Actualizar</Button>} />
    <ErrorBanner>{error}</ErrorBanner>
    <div className="grid gap-6">
      {notice && <Card title="Estado"><p className="text-sm text-fg-2">{notice}</p></Card>}
      <Card title="Dispositivo">
        {!status ? <p className="text-sm text-fg-2">{busy ? "Leyendo…" : "Estado no disponible. Pulse Actualizar."}</p> : <KVList rows={[
          { label: "Producto", value: status.device?.product ?? "AK820 Pro" },
          status.device
            ? { label: "VID:PID", value: <Mono>{hex4(status.device.vid)}:{hex4(status.device.pid)}</Mono> }
            : { label: "Receptor", value: <Mono>0C45:FDFD</Mono> },
          { label: "Conexión", value: <Badge tone={status.link === "receiver" ? "accent" : "good"}>{linkLabel(status.link)}</Badge> },
          { label: "Batería", value: status.battery.wired_full ? "Con cable / llena" : status.battery.percent === null ? (status.link === "receiver" ? "No informada (el teclado puede estar dormido)" : "No informada") : `${status.battery.percent}%` },
          { label: "Versión de firmware", value: "Este firmware no la informa" },
        ]} />}
      </Card>
      <Card title="Reloj">
        <p className="mb-4 text-sm text-fg-2">Ajusta el reloj del teclado a la fecha y hora locales de este equipo. Para verlo, seleccione la pantalla del reloj en el teclado.</p>
        <Button disabled={busy} onClick={() => apply("sync_legacy_clock", {}, "Reloj sincronizado con la fecha y hora locales de este equipo.")}>Sincronizar reloj</Button>
      </Card>
      <Card title="Temporizador de suspensión">
        <p className="mb-4 text-sm text-fg-2">Elija cuánto tiempo permanece encendida la iluminación del teclado en reposo.</p>
        <div className="flex flex-wrap gap-2">{[0,1,5,30].map((minutes) => <Button key={minutes} disabled={busy}
          onClick={() => apply("set_legacy_sleep", { minutes }, `Temporizador de suspensión enviado: ${minutes === 0 ? "nunca" : `${minutes} minuto(s)`}. Este firmware no devuelve el valor actual.`)}>
          {minutes === 0 ? "Nunca" : `${minutes} min`}
        </Button>)}</div>
        <p className="mt-4 text-xs text-fg-3">Esta revisión no permite leer el valor actual. Un envío correcto no equivale a una verificación por lectura.</p>
        {status?.link === "receiver" && <p className="mt-2 text-xs text-fg-3">Por el receptor 2.4G este ajuste no está comprobado en un teclado real: si no surte efecto, envíelo con el cable USB.</p>}
      </Card>
    </div>
  </>;
}
