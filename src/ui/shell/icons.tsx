// Paths copied from the mockup round 23 icon set (const I, 24px grid, 17px default size).
const PATHS = {
  plus: '<path d="M12 5v14M5 12h14"/>',
  spark: '<path d="M12 4l1.6 4.4L18 10l-4.4 1.6L12 16l-1.6-4.4L6 10l4.4-1.6z"/>',
  srch: '<circle cx="11" cy="11" r="6.5"/><path d="M15.8 15.8 20.5 20.5"/>',
  safe: '<path d="M12 3.5 19.5 6v6c0 4.2-3 7.3-7.5 8.5C7.5 19.3 4.5 16.2 4.5 12V6z"/><path d="M9.2 12l2 2 3.6-3.8"/>',
  fold: '<path d="M3.5 7.5a2 2 0 0 1 2-2H10l2 2h6.5a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z"/>',
  pin: '<path d="M9 4.5h6l-1 5 3 3H7l3-3z"/><path d="M12 12.5V19"/>',
  dots: '<circle cx="5.5" cy="12" r="1.4"/><circle cx="12" cy="12" r="1.4"/><circle cx="18.5" cy="12" r="1.4"/>',
  panel: '<rect x="3.5" y="4.5" width="17" height="15" rx="2"/><path d="M14.5 4.5v15"/>',
  listp: '<rect x="3.5" y="4.5" width="17" height="15" rx="2"/><path d="M9.5 4.5v15"/>',
  ask: '<path d="M12 3.5 21 19H3z"/><path d="M12 9.5v4M12 16.2v.3"/>',
  stop: '<rect x="6.5" y="6.5" width="11" height="11" rx="2"/>',
  gear: '<path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/>',
  fast: '<path d="M13 3 5.5 13.5H11l-1 7.5L18.5 10H13z"/>',
  bal: '<path d="M12 4v16M5 8h14"/><path d="M5 8l-2 5a3 3 0 0 0 4 0zM19 8l2 5a3 3 0 0 1-4 0z"/>',
  local: '<rect x="3.5" y="5" width="17" height="11" rx="2"/><path d="M8 19.5h8"/>',
  lock: '<rect x="4" y="11" width="16" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/>',
} as const;

export type IconName = keyof typeof PATHS;

export const Icon = ({ name }: { name: IconName }) => (
  <svg
    width="17"
    height="17"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.7"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    dangerouslySetInnerHTML={{ __html: PATHS[name] }}
  />
);

// Mockup brand mark (L and slash on a dark tile); the colours come from the --logo-* tokens.
export const BrandMark = () => (
  <svg viewBox="0 0 512 512" width="28" height="28" aria-hidden="true">
    <defs>
      <linearGradient id="brand-tile" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" style={{ stopColor: "var(--logo-tile-1)" }} />
        <stop offset="1" style={{ stopColor: "var(--logo-tile-2)" }} />
      </linearGradient>
      <linearGradient id="brand-slash" x1="0" y1="0" x2="1" y2="1">
        <stop offset="0" style={{ stopColor: "var(--logo-1)" }} />
        <stop offset="1" style={{ stopColor: "var(--logo-3)" }} />
      </linearGradient>
    </defs>
    <rect width="512" height="512" rx="112" fill="url(#brand-tile)" />
    <path
      d="M106 120H154V328H252.6L238 376H106Z"
      fill="var(--logo-hi)"
      stroke="var(--logo-hi)"
      strokeWidth="22"
      strokeLinejoin="round"
    />
    <path
      d="M351.1 136H401.1L323.1 392H273.1Z"
      fill="url(#brand-slash)"
      stroke="url(#brand-slash)"
      strokeWidth="22"
      strokeLinejoin="round"
    />
  </svg>
);
