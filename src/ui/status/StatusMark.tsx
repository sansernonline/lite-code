import { statusDisplay, type WorkStatus } from "../../core/status";

// Glyphs copied from the mockup STATES table, keyed by the catalogue `shape`.
const GLYPHS: Record<string, string> = {
  "circle-outline": '<circle cx="8" cy="8" r="6" stroke-dasharray="2.2 2.2"/>',
  clock: '<circle cx="8" cy="8" r="5.5"/><path d="M8 5v3l2 1.2"/>',
  brain: '<circle cx="8" cy="8" r="2" fill="currentColor"/><path d="M2 8c1-3 2-3 3 0s2 3 3 0 2-3 3 0 2 3 3 0"/>',
  spinner: '<circle cx="8" cy="8" r="3" fill="currentColor"/><circle cx="8" cy="8" r="6.3" opacity=".45"/>',
  question: '<circle cx="8" cy="8" r="2.4" fill="currentColor"/><circle cx="8" cy="8" r="6" stroke-width="2.6"/>',
  hand: '<path d="M8 1.8 13 3.6v4c0 3-2.1 5-5 6.2C5.1 12.6 3 10.6 3 7.6v-4z"/>',
  "link-broken": '<circle cx="8" cy="8" r="6"/><path d="M5 8h6"/>',
  "dot-solid": '<circle cx="8" cy="8" r="4.5" fill="currentColor"/>',
  "check-note": '<circle cx="8" cy="8" r="6"/><circle cx="8" cy="8" r="1.8" fill="currentColor"/>',
  "cross-octagon": '<path d="M4 4l8 8M12 4l-8 8"/>',
  "square-stop": '<rect x="3.5" y="3.5" width="9" height="9" rx="1.5"/>',
  "pause-bars": '<path d="M6 3.5v9M10 3.5v9"/>',
};

type Props = { status: WorkStatus; showLabel?: boolean };

export function StatusMark({ status, showLabel = true }: Props) {
  const def = statusDisplay(status, { reducedMotion: false });
  return (
    <span
      className={`st st-${status}${def.animated ? " anim" : ""}`}
      data-status={status}
      style={{ ["--st-c" as string]: `var(--${def.colorToken})` }}
      {...(showLabel ? {} : { "aria-hidden": true, title: def.label })}
    >
      <svg
        viewBox="0 0 16 16"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.6"
        strokeLinecap="round"
        strokeLinejoin="round"
        aria-hidden="true"
        dangerouslySetInnerHTML={{ __html: GLYPHS[def.shape] }}
      />
      {showLabel && <span>{def.label}</span>}
    </span>
  );
}
