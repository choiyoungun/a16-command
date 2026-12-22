import { useState } from "react";
import { api, type AppConfig, type GameStatus, type OpenProgram, type PerfMode } from "../api";
import { t, type Lang } from "../i18n";

const fileName = (path: string) => path.split("\\").pop() ?? path;

export function GameMode({
  lang,
  config,
  game,
  modeLabel,
  onConfig,
}: {
  lang: Lang;
  config: AppConfig | null;
  game: GameStatus | null;
  modeLabel: Record<PerfMode, string>;
  onConfig: (config: AppConfig) => void;
}) {
  const copy = t(lang);
  const [programs, setPrograms] = useState<OpenProgram[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const enabled = config?.autoGameMode ?? false;
  const paths = config?.gamePaths ?? [];

  const run = async (work: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await work();
    } catch (err) {
      setError(`${copy.gameFailed} ${String(err)}`);
    } finally {
      setBusy(false);
    }
  };
  const save = (nextEnabled: boolean, nextPaths: string[]) =>
    run(async () => onConfig(await api.setGameMode(nextEnabled, nextPaths)));

  const choices = programs?.filter((program) => !paths.includes(program.path));

  return (
    <section className="panel game-mode">
      <label className="toggle">
        <input
          type="checkbox"
          checked={enabled}
          disabled={busy || !config}
          onChange={(e) => void save(e.target.checked, paths)}
        />
        <strong>{copy.gameTitle}</strong>
      </label>
      <p className="section-hint">{copy.gameHint}</p>
      {enabled && (
        <>
          <p className="section-hint">
            {!game
              ? copy.gameNone
              : game.returnTo
                ? `${copy.gameRunning}: ${game.name} · ${copy.gameReturn}: ${modeLabel[game.returnTo]}`
                : `${copy.gameRunning}: ${game.name} · ${copy.gameKept}`}
          </p>
          <div className="mode-pills">
            {paths.map((path) => (
              <button
                key={path}
                className="pill active"
                title={path}
                aria-label={`${copy.gameRemove}: ${fileName(path)}`}
                disabled={busy}
                onClick={() => void save(true, paths.filter((other) => other !== path))}
              >
                {fileName(path)} ✕
              </button>
            ))}
            <button
              className="pill"
              disabled={busy}
              onClick={() =>
                programs
                  ? setPrograms(null)
                  : void run(async () => setPrograms(await api.openPrograms()))
              }
            >
              {programs ? copy.gameClose : copy.gameAdd}
            </button>
          </div>
          {choices && (
            <>
              <p className="section-hint game-pick">
                {choices.length ? copy.gamePick : copy.gameNoPrograms}
              </p>
              <div className="mode-pills">
                {choices.map((program) => (
                  <button
                    key={program.path}
                    className="pill"
                    title={program.path}
                    disabled={busy}
                    onClick={() => {
                      setPrograms(null);
                      void save(true, [...paths, program.path]);
                    }}
                  >
                    {program.title.slice(0, 40)} ({program.name})
                  </button>
                ))}
              </div>
            </>
          )}
        </>
      )}
      {error && <p className="elevation-error">{error}</p>}
    </section>
  );
}
