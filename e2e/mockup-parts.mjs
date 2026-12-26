// Matching parts of the mockup (round 23) and the app. Used by scripts/mockup-styles.mjs and the look spec.
const BOX = ["borderTopLeftRadius", "borderBottomRightRadius", "backgroundColor"];
const EDGE = ["borderTopWidth", "borderTopColor"];
const PAD = ["paddingTop", "paddingRight", "paddingBottom", "paddingLeft"];
const FONT = ["fontSize", "fontWeight"];
const CARD = [...BOX, ...EDGE, "boxShadow"];
const BUTTON = [...CARD, ...PAD, ...FONT, "color"];
const PRIMARY = ["borderTopLeftRadius", "backgroundImage", "boxShadow", ...PAD, ...FONT, "color"];

/**
 * `[name, view, mockup selector, app selector (null: the same), properties]`
 * @type {[string, string, string, string | null, string[]][]}
 */
export const PARTS = [
  ["rail", "home", ".rail", null, ["backgroundColor", ...PAD]],
  ["new-chat", "home", ".rail .ag-new", null, BUTTON],
  ["rail-inbox", "home", ".rail .ag-inbox", null, ["borderTopLeftRadius", ...PAD, ...FONT, "color"]],
  ["rail-badge", "home", ".rail .ag-inbox .n", null, ["borderTopLeftRadius", "backgroundColor", "color", ...FONT]],
  ["rail-count", "home", ".rail .ag-cnt", null, ["borderTopLeftRadius", "backgroundColor", "color", ...FONT]],
  ["rail-row", "home", '.rail .ag-row[aria-current="false"]', null, ["borderTopLeftRadius", ...PAD, ...FONT, "color"]],
  ["starter", "home", ".hstart button", null, [...CARD, ...PAD, ...FONT, "color"]],
  ["hero-accent", "home", ".hempty .wow-g", null, ["backgroundImage"]],
  ["composer", "home", ".cbox", null, [...BOX, ...EDGE, "boxShadow", ...PAD]],
  ["mode-pill", "home", ".crow .ag-pill", null, ["borderTopLeftRadius", ...PAD, ...FONT, "color"]],
  ["send", "home", ".crow .btn.pri", null, ["borderTopLeftRadius", "backgroundImage", "boxShadow", "width", "height"]],
  ["rail-current", "thread", '.rail .ag-row[aria-current="true"]', null, [...CARD, ...FONT]],
  ["workspace-chip", "thread", ".r12-ws", null, [...BOX, ...PAD, ...FONT, "color"]],
  ["bubble-me", "thread", ".msg.me .bub", null, [...BOX, ...EDGE, ...PAD, ...FONT, "color"]],
  ["bubble-ai", "thread", ".msg:not(.me) .bub", null, [...BOX, ...EDGE, ...PAD, ...FONT, "color"]],
  ["message-gap", "thread", ".msg:not(.me) .meta", null, ["fontFamily", "gapBelowMessage"]],
  ["switch-mark", "thread", ".sw-mark", null, [...BOX, ...PAD, ...FONT, "color"]],
  ["approval-card", "thread", ".zen-apv", null, [...CARD, ...PAD]],
  ["approval-button", "thread", ".zen-apv .btn:not(.pri)", null, BUTTON],
  ["approval-primary", "thread", ".zen-apv .btn.pri", null, PRIMARY],
  ["page-title", "ask", ".pghead h1", ".pghead h2", [...FONT, "color"]],
  ["page-subtitle", "ask", ".pghead .crumb", null, [...FONT, "color"]],
  ["primary", "ask", ".pghead .btn.pri", null, PRIMARY],
  ["tabs", "ask", ".pghead .tabs", null, ["borderTopLeftRadius", "backgroundColor", ...PAD]],
  ["tab", "ask", '.tabs button:not([aria-selected="true"])', null, ["borderTopLeftRadius", ...PAD, ...FONT, "color"]],
  ["tab-selected", "ask", '.tabs button[aria-selected="true"]', null, [...BOX, "boxShadow", ...PAD, ...FONT, "color"]],
  ["note-warm", "ask", ".body .note.warm", null, [...CARD, ...PAD, ...FONT, "color"]],
  ["queue-card", "ask", ".r5-wq", null, [...CARD, ...PAD]],
  ["button", "ask", ".r5-wq .btn:not(.danger)", null, BUTTON],
  ["danger", "ask", ".r5-wq .btn.danger", null, BUTTON],
  ["queue-buttons", "ask", ".r5-wq .btn", null, ["gapFromText"]],
  ["request-card", "ask", ".apv:not(.r5-hard)", null, CARD],
  ["request-head", "ask", ".apv:not(.r5-hard) .ah", null, ["backgroundColor", ...PAD]],
  ["request-head-hard", "ask", ".apv.r5-hard .ah", null, ["backgroundColor"]],
  ["risk-chip", "ask", ".apv:not(.r5-hard) .ah .chip", null, [...BOX, ...PAD, ...FONT, "color"]],
  ["diff", "ask", ".r5-diff", null, [...BOX, ...EDGE]],
  ["section-title", "settings", ".col .sect", null, [...FONT, "color"]],
  ["card", "settings", ".col .card", null, [...CARD, ...PAD]],
  ["field-label", "settings", ".fld > label", null, [...FONT, "color"]],
  ["segment", "settings", ".seg", null, [...BOX, ...EDGE, ...PAD]],
  ["segment-on", "settings", '.seg button[aria-pressed="true"]', null, BUTTON],
  ["advanced", "settings", ".col details", null, CARD],
  ["info-note", "legend", ".col .note", null, [...CARD, ...PAD, ...FONT, "color"]],
  ["table", "legend", ".tbl-scroll", null, CARD],
  [
    "table-head",
    "legend",
    ".tbl-scroll th:first-child",
    null,
    ["backgroundColor", "boxShadow", ...PAD, ...FONT, "color"],
  ],
  ["table-cell", "legend", ".tbl-scroll td:first-child", null, ["boxShadow", ...PAD, ...FONT]],
  ["ghost-button", "conn", ".pghead .btn.ghost", null, BUTTON],
  ["status-chip", "conn", ".tbl-scroll .chip", null, ["borderTopLeftRadius", "backgroundColor", ...PAD, ...FONT]],
  ["row-button", "conn", ".tbl-scroll .btn", null, BUTTON],
  ["dialog", "dialog", ".dlg", '[role="dialog"]', ["borderTopLeftRadius", "backgroundColor", "boxShadow", ...PAD]],
  ["dialog-title", "dialog", ".dlg h3", '[role="dialog"] h3', [...FONT, "color"]],
  ["select", "dialog", ".dlg select.inp", '[role="dialog"] select.inp', [...BOX, ...EDGE, ...PAD, ...FONT]],
  ["history-time", "hist", ".tbl-scroll td .mono", ".tbl-scroll td.mono", ["fontFamily", ...FONT, "color"]],
  ["stat-card", "hist", ".col .grid .card", null, [...CARD, ...PAD]],
  ["stat", "hist", ".col .grid .stat", null, [...FONT, "color"]],
  ["tools-fold", "tools", "#r6f-tl summary", ".hins .fold summary", [...FONT, "color"]],
  ["tool-name", "tools", "#r6f-tl .tog b", ".hins .tog b", [...FONT, "color"]],
  ["tool-note", "tools", "#r6f-tl .tog small", ".hins .tog small", [...FONT, "color"]],
  ["switch", "tools", "#r6f-tl .sw", ".hins .sw", ["width", "height", "backgroundImage", "borderTopLeftRadius"]],
  [
    "grant-head",
    "files",
    ".r5s-grants th:first-child",
    ".r14-grants th:first-child",
    ["backgroundColor", ...PAD, ...FONT, "color"],
  ],
  ["grant-revoke", "files", ".r5s-grants .btn.danger", ".r14-grants .btn.danger", BUTTON],
  ["grant-select", "files", ".r5s-grants select.inp", ".r14-grants select.inp", [...BOX, ...EDGE, ...FONT]],
  ["grant-stat-card", "files", ".col .grid .card", ".r14-stats .card", [...CARD, ...PAD]],
  ["grant-stat", "files", ".col .grid .stat", ".r14-stats .stat", [...FONT, "color"]],
  ["secret-name", "files", ".r5s-locklist .li b", ".r14-lst.locked b", ["fontSize", "fontWeight"]],
  ["drawer-head", "noask", ".drawer .dh", ".r14-drawer .dh", PAD],
  ["drawer-note", "noask", ".drawer .note.warm", ".r14-drawer .db > .note.warm", [...CARD, ...PAD, ...FONT, "color"]],
  ["grant-dialog-title", "grant", ".dlg h3", '[role="dialog"] h3', [...FONT, "color"]],
  ["grant-level", "grant", ".dlg select.inp", '[role="dialog"] select.inp', [...BOX, ...EDGE, ...PAD, ...FONT]],
  ["local-only", "grant", ".r5s-chk input", ".r14-chk input", ["width", "height"]],
];

/** Runs in the page: the computed values, and two distances in px, of the first element that matches. */
export const measure = (parts) => {
  document.activeElement?.blur?.();
  const distance = {
    gapFromText: (e) =>
      e.getBoundingClientRect().left - e.parentElement.firstElementChild.getBoundingClientRect().right,
    gapBelowMessage: (e) =>
      e.closest(".msg").nextElementSibling.getBoundingClientRect().top - e.getBoundingClientRect().bottom,
  };
  return Object.fromEntries(
    parts.map(([name, selector, props]) => {
      const element = document.querySelector(selector);
      if (!element) return [name, null];
      const style = getComputedStyle(element);
      return [
        name,
        Object.fromEntries(props.map((p) => [p, distance[p] ? Math.round(distance[p](element)) : style[p]])),
      ];
    }),
  );
};
