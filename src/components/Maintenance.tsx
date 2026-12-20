import { useEffect, useState } from "react";
import { api, type CatalogItem, type NetStatus } from "../api";
import { t, type Lang } from "../i18n";

export function Stabilization({ lang }: { lang: Lang }) {
  const c = t(lang).maintenance;
  const [status, setStatus] = useState<NetStatus>();
  const [busy, setBusy] = useState(true);
  const [message, setMessage] = useState("");
  async function run(restore?: boolean) {
    setBusy(true);
    setMessage("");
    try {
      if (restore === undefined) setStatus(await api.netStatus());
      else {
        const result = await api.stabilize(restore);
        setStatus(result.status);
        setMessage(result.message);
      }
    } catch (error) { setMessage(String(error)); }
    finally { setBusy(false); }
  }
  useEffect(() => { void run(); }, []);
  function row(name: string, optimized: boolean | null, unknown = c.unknown as string) {
    return <div className="maintenance-row" key={name}>
      <span>{name}</span>
      <span className="maintenance-badge" data-good={optimized}>
        {optimized == null ? unknown : optimized ? c.good : c.fix}
      </span>
    </div>;
  }
  return <section className="panel maintenance">
    <div className="toolbar">
      <h2>{c.title}</h2>
      <button className="pill" disabled={busy} onClick={() => void run()}>{t(lang).refresh}</button>
    </div>
    {status?.available ? <>
      {row(c.fast, status.fastStartupDisabled)}
      {status.powercfgItems.map(p => row(c[p.id], p.acValue == null && p.dcValue == null ? null : p.optimized))}
      {row(`${c.wmi} · ${status.wmiDisabledCount}/${status.wmiTotalTargets}`,
        status.wmiRequiresAdmin || !status.wmiTotalTargets ? null : status.wmiDisabledCount === status.wmiTotalTargets,
        status.wmiRequiresAdmin ? c.admin : c.unknown)}
      {status.adapterProps.map(p => row(p.adapterName + " · " + (p.displayName || p.keyword), p.optimized))}
      <p className="section-hint">{c.battery} {!status.isElevated && c.uac}</p>
      <div className="mode-pills">
        <button className="pill active" disabled={busy} onClick={() => void run(false)}>{c.apply}</button>
        <button className="pill" disabled={busy} onClick={() => void run(true)}>{c.restore}</button>
      </div>
    </> : !busy && <p>{status ? c.windows : c.unknown}</p>}
    <output>{busy ? c.busy : message}</output>
  </section>;
}

export function Catalog({ lang }: { lang: Lang }) {
  const c = t(lang).maintenance;
  const [items, setItems] = useState<CatalogItem[]>();
  const [pending, setPending] = useState<CatalogItem>();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  async function run(item?: CatalogItem) {
    setBusy(true);
    setPending(undefined);
    setMessage("");
    try {
      if (item?.catalogUpdateId) {
        const result = await api.installCatalog(item.catalogUpdateId, item.isRealtekLan);
        setMessage([item.deviceName, result.message, result.signatureVerified && c.verified,
          result.signerSubject].filter(Boolean).join(" · "));
      } else setItems((await api.scanCatalog()).items);
    } catch (error) { setMessage(String(error)); }
    finally { setBusy(false); }
  }
  return <section className="panel maintenance">
    <div className="toolbar">
      <h2>{c.catalog}</h2>
      <button className="pill" disabled={busy} onClick={() => void run()}>{c.scan}</button>
    </div>
    {items?.length === 0 && <p>{c.empty}</p>}
    {items?.map(item => <div className="maintenance-row" key={item.hardwareId}>
      <div>
        <strong>{item.deviceName}</strong>
        <div className="section-hint">{c.installed} · {item.installedVersion} ({item.installedDate || "—"})</div>
        <div className="section-hint">{c.latest} · {item.catalogVersion || "—"} ({item.catalogDate || "—"})</div>
      </div>
      <span className="maintenance-badge" data-good={item.status === "up_to_date"}>{c[item.status]}</span>
      {item.status === "update_available" && item.catalogUpdateId && (pending === item ?
        <div className="mode-pills">
          <span>{c.confirm} {c.uac}</span>
          <button className="pill active" onClick={() => void run(item)}>{c.yes}</button>
          <button className="pill" onClick={() => setPending(undefined)}>{c.cancel}</button>
        </div> :
        <button className="pill" disabled={busy} onClick={() => setPending(item)}>{c.install}</button>)}
    </div>)}
    <output>{busy ? c.busy : message}</output>
  </section>;
}
