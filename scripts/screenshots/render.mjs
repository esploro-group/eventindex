// Render captured terminal transcripts (plain text) to PNG via Playwright.
//
//   node scripts/screenshots/render.mjs <transcript.txt> <out.png> "<window title>"
//
// The transcript is real command output captured by capture.sh; this script
// only styles it. Lines starting with "$ " are rendered as prompts.
// Set PLAYWRIGHT_MODULE to the path of a playwright install if it is not
// resolvable from the repo.

import { readFileSync } from "node:fs";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const { chromium } = require(process.env.PLAYWRIGHT_MODULE || "playwright");

const [, , input, output, title = "eventindex"] = process.argv;
if (!input || !output) {
  console.error("usage: render.mjs <transcript.txt> <out.png> [title]");
  process.exit(2);
}

const esc = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

function colourLine(line) {
  if (line.startsWith("$ ")) {
    return `<span class="p">$</span> <span class="cmd">${esc(line.slice(2))}</span>`;
  }
  if (line.startsWith("# ")) return `<span class="c">${esc(line)}</span>`;
  let html = esc(line);
  // JSON keys, strings, numbers, literals
  html = html.replace(/(&quot;|")([^"]+)\1(?=\s*:)/g, '<span class="k">"$2"</span>');
  // Colouring only: whitespace is preserved exactly as captured.
  html = html.replace(/(:\s*)"([^"]*)"/g, '$1<span class="s">"$2"</span>');
  html = html.replace(/(:\s*)(-?\d+(?:\.\d+)?(?:e[+-]?\d+)?)(?=\s*[,\]}]|$)/gi, '$1<span class="n">$2</span>');
  html = html.replace(/\b(true|false|null)\b/g, '<span class="l">$1</span>');
  html = html.replace(/\b(OK|PASS|Approved)\b/g, '<span class="ok">$1</span>');
  html = html.replace(/\b(FAILED|Rejected|RequiresAttestation)\b/g, '<span class="bad">$1</span>');
  return html;
}

const body = readFileSync(input, "utf8").replace(/\s+$/, "").split("\n").map(colourLine).join("\n");

const page_html = `<!doctype html><html><head><meta charset="utf-8"><style>
  :root { --ink:#14324f; --gold:#b79b52; --paper:#fbfaf7; }
  html,body { margin:0; background:var(--paper); }
  body { padding:28px; display:inline-block; }
  .win { background:#0f2236; border-radius:10px; box-shadow:0 12px 32px rgba(20,50,79,.28);
         border:1px solid #23415f; overflow:hidden; min-width:880px; max-width:1180px; }
  .bar { background:var(--ink); color:#d9e2ec; font:600 13px/1 -apple-system,Segoe UI,Helvetica,Arial,sans-serif;
         padding:11px 14px; display:flex; align-items:center; gap:8px; }
  .dot { width:11px; height:11px; border-radius:50%; background:#2c4c6d; }
  .dot.g { background:var(--gold); }
  .t { margin-left:10px; letter-spacing:.2px; }
  pre { margin:0; padding:18px 20px 20px; color:#dfe7ef; white-space:pre-wrap; word-break:break-word;
        font:13.5px/1.5 "JetBrains Mono","DejaVu Sans Mono",Menlo,Consolas,monospace; }
  .p { color:var(--gold); font-weight:700; } .cmd { color:#ffffff; font-weight:600; }
  .c { color:#8aa1b8; font-style:italic; }
  .k { color:#9cc9f5; } .s { color:#e8d9a8; } .n { color:#b7e3b0; } .l { color:#f0b88a; }
  .ok { color:#8fd694; font-weight:700; } .bad { color:#f28b82; font-weight:700; }
</style></head><body><div class="win"><div class="bar"><span class="dot g"></span><span class="dot"></span><span class="dot"></span><span class="t">${esc(title)}</span></div><pre>${body}</pre></div></body></html>`;

const browser = await chromium.launch();
const page = await browser.newPage({ deviceScaleFactor: 2, viewport: { width: 1280, height: 800 } });
await page.setContent(page_html);
const win = await page.$("body");
await win.screenshot({ path: output, omitBackground: false });
await browser.close();
console.log(`wrote ${output}`);
