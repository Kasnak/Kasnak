// The Kasnak mark: an embroidery hoop with a satin stitch.

export function Logo({ compact = false }: { compact?: boolean }) {
  return (
    <div className="k-logo" aria-label="Kasnak" role="img">
      <svg width="26" height="26" viewBox="0 0 32 32" aria-hidden="true">
        <circle cx="16" cy="16" r="13" fill="none" stroke="var(--accent)" strokeWidth="3" />
        <circle cx="16" cy="16" r="9.5" fill="none" stroke="var(--accent)" strokeWidth="1.2" opacity="0.55" />
        <path d="M10 19 L13 12 L14.5 20 L17 12 L18.5 20 L21 13" fill="none" stroke="var(--text)" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
        <rect x="26.5" y="13" width="4" height="6" rx="1.2" fill="var(--accent)" />
      </svg>
      {!compact && <span className="k-logo-text">Kasnak</span>}
    </div>
  );
}
