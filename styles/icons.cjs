// Writes src/web/icons.rs from Lucide. Add a name to the list, then run `npm run icons`.
const fs = require("fs");
const path = require("path");

const NAMES = `
  bell bell-ring book-open calendar-clock calendar-days chart-candlestick chart-line check code-xml coins eye eye-off
  gauge info key-round landmark languages layout-dashboard life-buoy list-plus loader-circle log-out maximize-2 menu
  minimize-2 move-vertical newspaper percent plus scale search sliders-horizontal star trash-2 x
`.trim().split(/\s+/);

const icons = path.join(__dirname, "node_modules/lucide-static/icons");
const body = (name) =>
  fs
    .readFileSync(path.join(icons, `${name}.svg`), "utf8")
    .replace(/<!--.*?-->/gs, "")
    .replace(/^[\s\S]*?<svg[^>]*>/, "")
    .replace("</svg>", "")
    .replace(/\s*\n\s*/g, "")
    .replace(/ \/>/g, "/>")
    .trim();

const arms = NAMES.map((name) => `        "${name}" => r#"${body(name)}"#,`).join("\n");
const source = `//! Icons from Lucide (ISC licence, \`assets/LICENSE-lucide.txt\`), written by \`styles/icons.cjs\`.

/// What goes inside each \`<svg>\`.
pub fn body(name: &str) -> &'static str {
    match name {
${arms}
        _ => "",
    }
}
`;
fs.writeFileSync(path.join(__dirname, "../src/web/icons.rs"), source);
