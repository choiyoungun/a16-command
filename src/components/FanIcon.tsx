interface FanIconProps {
  rpm: number | null;
  label: string;
}

export function FanIcon({ rpm, label }: FanIconProps) {
  const speed = rpm && rpm > 0 ? Math.max(0.18, 1.6 - rpm / 4200) : 0;
  return (
    <div className="fan-chip">
      <svg
        className={speed ? "fan-spin" : ""}
        style={speed ? { animationDuration: `${speed}s` } : undefined}
        viewBox="0 0 64 64"
        aria-hidden="true"
      >
        <circle cx="32" cy="32" r="6" fill="var(--accent)" />
        <path d="M32 8c8 8 8 16 0 22-8-6-8-14 0-22Z" fill="currentColor" opacity="0.9" />
        <path d="M56 32c-8 8-16 8-22 0 6-8 14-8 22 0Z" fill="currentColor" opacity="0.75" />
        <path d="M32 56c-8-8-8-16 0-22 8 6 8 14 0 22Z" fill="currentColor" opacity="0.9" />
        <path d="M8 32c8-8 16-8 22 0-6 8-14 8-22 0Z" fill="currentColor" opacity="0.75" />
      </svg>
      <div>
        <strong>{rpm == null ? "—" : rpm}</strong>
        <span>{label}</span>
      </div>
    </div>
  );
}
