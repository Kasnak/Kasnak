// The Kasnak mark: a leaf in an embroidery hoop (apps/desktop/src-tauri/icons/kasnak-icon.svg).

export function Logo({ compact = false }: { compact?: boolean }) {
  return (
    <div className="k-logo" aria-label="Kasnak" role="img">
      <svg width="26" height="26" viewBox="0 0 64 64" aria-hidden="true">
        <circle cx="32" cy="32" r="26.5" fill="#FBF6EA" />
        <circle cx="32" cy="32" r="28.4" fill="none" stroke="#B07A45" strokeWidth="5.4" />
        <g transform="translate(-1.2 3.6) scale(1.9)">
          <path fill="#E9653F" d="M9.6 23.4C6 16.2 11.6 10.4 18 9.8C21 9.5 23.4 8.4 25.6 6.4C20.2 12.2 14.2 15.8 9.6 23.4Z" />
          <path fill="#9E3214" d="M9.6 23.4C14.2 15.8 20.2 12.2 25.6 6.4C23.6 9.4 23.3 11.8 22.4 14.8C20.6 21 16.2 24.6 9.6 23.4Z" />
        </g>
      </svg>
      {!compact && <span className="k-logo-text">Kasnak</span>}
    </div>
  );
}
