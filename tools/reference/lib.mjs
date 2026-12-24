// Pieces of the reference capture that test.mjs checks offline.
import { chromium } from 'playwright-core';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';

export const CSS_FILE_BYTES = 4_000_000, CSS_TOTAL_BYTES = 20_000_000;
const pageScript = fs.readFileSync(new URL('page.js', import.meta.url), 'utf8')
  .replace(/^\/\/.*\n/gm, '').trim();

export function launch() {
  const libs = path.join(os.homedir(), '.cache/metis-reference/lib');
  const env = { ...process.env };
  if (fs.existsSync(libs)) env.LD_LIBRARY_PATH = [libs, env.LD_LIBRARY_PATH].filter(Boolean).join(':');
  // Keep Chrome's sandbox: these are arbitrary public pages.
  return chromium.launch({ chromiumSandbox: true, env });
}

// The DOM, visible text, images and links of a loaded page; see page.js.
export function measure(page, sheets) {
  return page.evaluate(`(${pageScript})(${JSON.stringify({ sheets })})`);
}

export function isBlocked(status, address, data) {
  const opening = `${data.title}\n${data.segments.slice(0, 40).map((s) => s.text).join(' ')}`;
  return [401, 403, 429, 503].includes(status)
    || /just a moment|attention required|not a robot|are you a robot|prove your humanity|verify you are (a )?human|unusual traffic/i.test(opening)
    || /\/(sorry|verify)\/|captcha/i.test(new URL(address).pathname);
}

// A captured page must not reach this machine or its network.
export function publicRequest(address) {
  const url = new URL(address);
  if (url.protocol === 'data:' || url.protocol === 'blob:') return true;
  if (url.protocol !== 'https:' && url.protocol !== 'http:') return false;
  const host = url.hostname.replace(/^\[|\]$/g, '').replace(/\.$/, '');
  if (host === 'localhost' || /\.(localhost|local|internal)$/.test(host)) return false;
  if (net.isIPv4(host)) {
    const [a, b] = host.split('.').map(Number);
    return !(a === 0 || a === 10 || a === 127 || (a === 169 && b === 254) || (a === 192 && b === 168)
      || (a === 172 && b >= 16 && b < 32) || (a === 100 && b >= 64 && b < 128) || a >= 224);
  }
  if (net.isIPv6(host)) return !/^(::|f[cd]|fe[89ab])/i.test(host);
  return host.includes('.');
}

// Metis's replay reads imports only from the sheet itself, so fold them in.
export function inlineImports(css, base, sheets, depth) {
  if (depth > 4) return css;
  return css.replace(/@import\s+(?:url\(\s*)?["']?([^"')\s;]+)["']?\s*\)?([^;{}]*);/g,
    (whole, target, condition) => {
      let address;
      try { address = new URL(target, base).href; } catch { return whole; }
      const body = sheets[address];
      if (body === undefined) return whole;
      const inner = inlineImports(body, address, sheets, depth + 1);
      const media = condition.trim();
      return media && !/^(layer|supports)\b/.test(media) ? `@media ${media} {\n${inner}\n}` : inner;
    });
}

export function writeCache(folder, base, sheets, names) {
  fs.mkdirSync(folder, { recursive: true });
  let total = 0, index = 0;
  for (const address of names) {
    if (address.length > 8192 || /[\x00-\x1f\x7f]/.test(address)) continue;
    const body = Buffer.from(inlineImports(sheets[address], address, sheets, 0));
    // The replay tool reads at most 512 sheets.
    if (total + body.length > CSS_TOTAL_BYTES || index >= 500) break;
    total += body.length;
    const head = `METIS-RC1\n${base}\n${address}\ntext/css\n\n\n1828416301\n${body.length}\n`;
    fs.writeFileSync(path.join(folder, `${index++}.rc`), Buffer.concat([Buffer.from(head), body]));
  }
  return index;
}
