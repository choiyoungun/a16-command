export interface Sample {
  cpu: number | null;
  gpu: number | null;
  power: number | null;
}

function pathFor(values: Array<number | null>, max: number, height: number, width: number): string {
  if (values.length === 0) return "";
  return values
    .map((value, index) => {
      const x = (index / Math.max(values.length - 1, 1)) * width;
      const y = height - ((value ?? 0) / max) * height;
      return `${index === 0 ? "M" : "L"}${x.toFixed(1)} ${y.toFixed(1)}`;
    })
    .join(" ");
}

function stats(values: Array<number | null>) {
  const nums = values.filter((v): v is number => v != null);
  if (!nums.length) return { min: "—", max: "—", current: "—" };
  return {
    min: Math.min(...nums).toFixed(0),
    max: Math.max(...nums).toFixed(0),
    current: nums[nums.length - 1].toFixed(0),
  };
}

export function Sparkline({ samples, labels }: { samples: Sample[]; labels: { cpu: string; gpu: string; power: string } }) {
  const width = 640;
  const height = 140;
  const cpu = samples.map((s) => s.cpu);
  const gpu = samples.map((s) => s.gpu);
  const power = samples.map((s) => s.power);
  const cpuPath = pathFor(cpu, 100, height, width);
  const gpuPath = pathFor(gpu, 100, height, width);
  const powerPath = pathFor(power, 120, height, width);
  const cpuStats = stats(cpu);
  const gpuStats = stats(gpu);
  const powerStats = stats(power);
  return (
    <section className="panel spark">
      <svg viewBox={`0 0 ${width} ${height}`} preserveAspectRatio="none">
        {[0.25, 0.5, 0.75].map((g) => (
          <line key={g} x1="0" x2={width} y1={height * g} y2={height * g} className="spark-grid" />
        ))}
        {cpuPath.startsWith("M") && (
          <path d={`${cpuPath} L${width} ${height} L0 ${height} Z`} className="spark-area cpu" />
        )}
        {cpuPath.startsWith("M") && <path d={cpuPath} className="spark-line cpu" />}
        {gpuPath.startsWith("M") && <path d={gpuPath} className="spark-line gpu" />}
        {powerPath.startsWith("M") && <path d={powerPath} className="spark-line power" />}
      </svg>
      <div className="spark-stats">
        <span>
          {labels.cpu}: {cpuStats.current} / {cpuStats.min}-{cpuStats.max}
        </span>
        <span>
          {labels.gpu}: {gpuStats.current} / {gpuStats.min}-{gpuStats.max}
        </span>
        <span>
          {labels.power}: {powerStats.current}W / {powerStats.min}-{powerStats.max}
        </span>
      </div>
    </section>
  );
}
