const LINES = [60, 85, 70, 90, 55];

// Shown while the app is not ready; bars use the mockup .skel shimmer.
export function Skeleton() {
  return (
    <div className="app skeleton" role="status" aria-busy="true" aria-label="กำลังเตรียมแอป">
      <div className="rail">
        {LINES.map((w, i) => (
          <div key={i} className="skel" style={{ width: `${w}%` }} />
        ))}
      </div>
      <div className="main">
        <div className="hhead">
          <div className="skel" style={{ width: 160 }} />
        </div>
        <div className="body skelbody">
          {LINES.map((w, i) => (
            <div key={i} className="skel" style={{ width: `${w}%` }} />
          ))}
        </div>
      </div>
    </div>
  );
}
