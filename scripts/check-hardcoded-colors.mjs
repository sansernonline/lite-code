import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { extname, join, relative, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const EXTENSIONS = new Set([".css", ".scss", ".ts", ".tsx", ".html"]);
const STYLE_FILES = new Set([".css", ".scss", ".html"]);
const TOKENS_FILE = "src/styles/tokens.css";

const NAMES =
  "aliceblue antiquewhite aqua aquamarine azure beige bisque black blanchedalmond blue blueviolet brown burlywood cadetblue chartreuse chocolate coral cornflowerblue cornsilk crimson cyan darkblue darkcyan darkgoldenrod darkgray darkgreen darkgrey darkkhaki darkmagenta darkolivegreen darkorange darkorchid darkred darksalmon darkseagreen darkslateblue darkslategray darkslategrey darkturquoise darkviolet deeppink deepskyblue dimgray dimgrey dodgerblue firebrick floralwhite forestgreen fuchsia gainsboro ghostwhite gold goldenrod gray green greenyellow grey honeydew hotpink indianred indigo ivory khaki lavender lavenderblush lawngreen lemonchiffon lightblue lightcoral lightcyan lightgoldenrodyellow lightgray lightgreen lightgrey lightpink lightsalmon lightseagreen lightskyblue lightslategray lightslategrey lightsteelblue lightyellow lime limegreen linen magenta maroon mediumaquamarine mediumblue mediumorchid mediumpurple mediumseagreen mediumslateblue mediumspringgreen mediumturquoise mediumvioletred midnightblue mintcream mistyrose moccasin navajowhite navy oldlace olive olivedrab orange orangered orchid palegoldenrod palegreen paleturquoise palevioletred papayawhip peachpuff peru pink plum powderblue purple rebeccapurple red rosybrown royalblue saddlebrown salmon sandybrown seagreen seashell sienna silver skyblue slateblue slategray slategrey snow springgreen steelblue tan teal thistle tomato turquoise violet wheat white whitesmoke yellow yellowgreen".replaceAll(
    " ",
    "|",
  );
const NAME = `(?<![\\w-])(?:${NAMES})(?![\\w-])`;

const HEX = /#(?:[0-9a-f]{8}|[0-9a-f]{6}|[0-9a-f]{3,4})\b/gi;
const FUNCTION = /\b(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch|color-mix|color)\((?:[^()]|\([^()]*\))*\)/gi;
const QUOTE = /["'`]/.source;
const QUOTED_NAME = new RegExp(`${QUOTE}(?:${NAMES})${QUOTE}`, "gi");
const ARBITRARY_NAME = new RegExp(`-[[](?:${NAMES})]`, "gi");
const DECLARATION = new RegExp(`:[^;{}]*?(${NAME})`, "gi");

const isVarOnly = (match) => /\(\s*var\(/i.test(match);

function matchesIn(text, isStyleFile) {
  const found = [
    ...text.matchAll(HEX),
    ...text.matchAll(FUNCTION),
    ...text.matchAll(QUOTED_NAME),
    ...text.matchAll(ARBITRARY_NAME),
  ]
    .map((m) => m[0])
    .filter((m) => !isVarOnly(m));
  if (isStyleFile) found.push(...[...text.matchAll(DECLARATION)].map((m) => m[1]));
  return found;
}

function* walk(path) {
  if (!statSync(path).isDirectory()) return yield path;
  for (const entry of readdirSync(path, { withFileTypes: true })) yield* walk(join(path, entry.name));
}

/** @returns {{ file: string, line: number, match: string }[]} */
export function findHardcodedColors(paths, root = ".") {
  const files = paths
    .map((p) => join(root, p))
    .filter(existsSync)
    .flatMap((p) => [...walk(p)]);
  return files
    .filter((file) => EXTENSIONS.has(extname(file)))
    .filter((file) => relative(root, file).replaceAll("\\", "/") !== TOKENS_FILE)
    .flatMap((file) => {
      const isStyleFile = STYLE_FILES.has(extname(file));
      return readFileSync(file, "utf8")
        .split("\n")
        .flatMap((text, i) => matchesIn(text, isStyleFile).map((match) => ({ file, line: i + 1, match })));
    });
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const hits = findHardcodedColors(["src", "index.html"]);
  for (const h of hits) console.error(`${h.file}:${h.line} hardcoded colour ${h.match} (use a token)`);
  process.exit(hits.length ? 1 : 0);
}
