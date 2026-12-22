import { useEffect, useState } from "react";
import { api, type ChargeLimitStatus } from "../api";
import { t, type Lang } from "../i18n";

const LIMITS = [60, 80, 100];

export function ChargeLimit({
  lang,
  elevated,
  definitionMissing,
}: {
  lang: Lang;
  elevated: boolean;
  definitionMissing: boolean;
}) {
  const copy = t(lang);
  const [status, setStatus] = useState<ChargeLimitStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let live = true;
    void api
      .chargeLimit()
      .then((next) => live && setStatus(next))
      .catch((err) => live && setError(String(err)));
    return () => {
      live = false;
    };
  }, []);

  const apply = async (percent: number) => {
    setBusy(true);
    setError(null);
    try {
      setStatus(await api.setChargeLimit(percent));
    } catch (err) {
      setError(`${copy.chargeFailed} ${String(err)}`);
      // The write may have gone through in part: show what the BIOS holds now.
      await api
        .chargeLimit()
        .then(setStatus)
        .catch(() => undefined);
    } finally {
      setBusy(false);
    }
  };

  const active = status?.active ?? null;
  const shown = active === null ? copy.chargeUnknown : active === 100 ? copy.chargeFull : `${active}%`;
  const problem = error ?? status?.error;

  return (
    <section className="panel">
      <h3>{copy.chargeTitle}</h3>
      <p className="section-hint">{copy.chargeHint}</p>
      <div className="mode-pills">
        {LIMITS.map((percent) => (
          <button
            key={percent}
            className={`pill ${active === percent ? "active" : ""}`}
            disabled={busy || !status?.available}
            onClick={() => void apply(percent)}
          >
            {percent}%
          </button>
        ))}
      </div>
      {status && (
        <p className="section-hint">
          {busy
            ? copy.applying
            : status.available
              ? `${copy.chargeNow}: ${shown}`
              : definitionMissing
                ? copy.wmiMissing
                : elevated
                  ? copy.chargeUnsupported
                  : copy.chargeAdmin}
        </p>
      )}
      {problem && <p className="elevation-error">{problem}</p>}
    </section>
  );
}
