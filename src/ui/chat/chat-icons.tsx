// Paths copied from the mockup round 23 icon set (const I, 24px grid).
const PATHS = {
  spark: '<path d="M12 4l1.6 4.4L18 10l-4.4 1.6L12 16l-1.6-4.4L6 10l4.4-1.6z"/>',
  send: '<path d="M4 12 20 4l-5 16-3.5-6.5z"/>',
  chat: '<path d="M4 5.5h16v10H9l-5 4z"/>',
  doc: '<path d="M7 3.5h7l4 4v13H7z"/><path d="M14 3.5v4h4M10 12h5M10 15.5h5"/>',
  loop: '<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5V12l3 2"/>',
  eye: '<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z"/><circle cx="12" cy="12" r="2.8"/>',
  out: '<path d="M5 4.5h9l5 5v10H5z"/><path d="M14 4.5v5h5"/><path d="M8.5 14h7M8.5 17h4"/>',
  queue: '<path d="M4 6h12M4 11h12M4 16h7"/><path d="M15 15l3 3 3-3M18 11v7"/>',
  work: '<rect x="3.5" y="7" width="17" height="12" rx="2"/><path d="M9 7V5h6v2"/>',
  clip: '<path d="M19 11.5 12 18.5a4.2 4.2 0 0 1-6-6l7.5-7.5a3 3 0 0 1 4.2 4.2L10 16.6a1.8 1.8 0 0 1-2.5-2.5l6.5-6.5"/>',
  safe: '<path d="M12 3.5 19.5 6v6c0 4.2-3 7.3-7.5 8.5C7.5 19.3 4.5 16.2 4.5 12V6z"/><path d="M9.2 12l2 2 3.6-3.8"/>',
} as const;

export type ChatIconName = keyof typeof PATHS;

export const ChatIcon = ({ name }: { name: ChatIconName }) => (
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
