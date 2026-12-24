#!/usr/bin/env node
// Capture what Chrome shows for each site, as the layout reference for Metis.
// Anonymous, public pages only; page data stays in the local corpus folder.
import { chromium } from 'playwright-core';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {
  CSS_FILE_BYTES, CSS_TOTAL_BYTES, isBlocked, launch, measure, publicRequest, writeCache,
} from './lib.mjs';

const here = path.dirname(new URL(import.meta.url).pathname);
const corpus = process.env.METIS_RENDER_CORPUS || path.join(os.homedir(), '.cache/metis-render-corpus');
const VIEWPORT = { width: 1200, height: 800 };
const SITE_MS = 20000;

function knownSites() {
  const sites = {};
  for (const name of fs.existsSync(corpus) ? fs.readdirSync(corpus).sort() : []) {
    const address = path.join(corpus, name, 'url.txt');
    if (fs.existsSync(address)) sites[name] = fs.readFileSync(address, 'utf8').trim();
  }
  return { ...sites, ...JSON.parse(fs.readFileSync(path.join(here, 'sites.json'), 'utf8')) };
}

async function capture(browser, name, address) {
  const started = Date.now();
  const left = () => Math.max(1000, SITE_MS - (Date.now() - started));
  const context = await browser.newContext({
    viewport: VIEWPORT, locale: 'en-US', serviceWorkers: 'block', acceptDownloads: false,
  });
  try {
    await context.route('**/*', (route) => (publicRequest(route.request().url())
      ? route.continue() : route.abort('blockedbyclient')));
    const page = await context.newPage();
    page.on('dialog', (dialog) => dialog.dismiss().catch(() => {}));
    const sheets = {}, pending = [];
    let cssBytes = 0;
    page.on('response', (response) => {
      if (response.request().resourceType() !== 'stylesheet' || !response.ok()) return;
      pending.push(response.text().then((body) => {
        if (body.length > CSS_FILE_BYTES || cssBytes + body.length > CSS_TOTAL_BYTES) return;
        cssBytes += body.length;
        // Links name the first address of a redirected sheet.
        for (let request = response.request(); request; request = request.redirectedFrom()) {
          sheets[request.url()] = body;
        }
      }).catch(() => {}));
    });
    let status = 0, partial = false;
    try {
      const response = await page.goto(address, { waitUntil: 'load', timeout: 14000 });
      status = response?.status() ?? 0;
    } catch (error) {
      // A slow page that already has a body is still worth capturing.
      if (!(await page.evaluate(() => document.body?.innerText.length > 200).catch(() => false))) {
        throw new Error(error.message.split('\n')[0]);
      }
      partial = true;
    }
    await page.waitForLoadState('networkidle', { timeout: Math.min(3000, left()) }).catch(() => {});
    // Let lazy content load, then measure from the top.
    await page.evaluate(async () => {
      const pause = () => new Promise((done) => setTimeout(done, 80));
      for (let y = 0; y < Math.min(document.documentElement.scrollHeight, 8000); y += 700) {
        scrollTo(0, y);
        await pause();
      }
      scrollTo(0, 0);
    }).catch(() => {});
    // Apps often draw well after the network goes quiet: wait until the text on
    // screen stops changing, and give a page that shows nothing yet more time.
    for (let last = -1, same = 0; Date.now() - started < SITE_MS; ) {
      await page.waitForTimeout(500);
      const size = await page.evaluate(() => document.body?.innerText.length ?? 0).catch(() => 0);
      same = size === last ? same + 1 : 0;
      last = size;
      if (same >= 2 && (size > 40 || status >= 400)) break;
    }
    await Promise.all(pending);
    const result = await Promise.race([
      measure(page, sheets),
      new Promise((_, fail) => setTimeout(() => fail(new Error('measuring timed out')), 30000)),
    ]);

    const site = path.join(corpus, name);
    const staging = path.join(site, `chrome.tmp-${process.pid}`);
    fs.rmSync(staging, { recursive: true, force: true });
    fs.mkdirSync(staging, { recursive: true });
    const cached = writeCache(path.join(staging, 'chrome_cache'), page.url(), sheets, result.stylesheets);
    fs.writeFileSync(path.join(staging, 'chrome.dom.html'), result.html);
    const words = result.data.segments.reduce((n, s) => n + s.text.split(' ').length, 0);
    const blocked = isBlocked(status, page.url(), result.data);
    fs.writeFileSync(path.join(staging, 'chrome.json'), JSON.stringify({
      url: address, finalUrl: page.url(), status, blocked, partial, missingSheets: result.missingSheets,
      truncated: result.truncated,
      capturedAt: new Date().toISOString(), browser: browser.version(), viewport: VIEWPORT,
      words, ...result.data,
    }));
    await page.screenshot({
      path: path.join(staging, 'chrome.png'), fullPage: true, timeout: 8000,
      clip: { x: 0, y: 0, width: VIEWPORT.width, height: Math.min(4000, Math.max(800, result.data.height)) },
    }).catch(() => {});
    for (const item of ['chrome_cache', 'chrome.dom.html', 'chrome.png', 'chrome.json']) {
      fs.rmSync(path.join(site, item), { recursive: true, force: true });
      if (fs.existsSync(path.join(staging, item))) {
        fs.renameSync(path.join(staging, item), path.join(site, item));
      }
    }
    fs.rmSync(staging, { recursive: true, force: true });
    return { name, status, blocked, partial, missing: result.missingSheets, words, links: result.data.links.length, sheets: cached,
      kb: Math.round(result.html.length / 1024), truncated: result.truncated,
      seconds: (Date.now() - started) / 1000 };
  } finally {
    await context.close().catch(() => {});
  }
}

const args = process.argv.slice(2);
const force = args.includes('--force');
const jobs = Number(args.find((a) => a.startsWith('--jobs='))?.slice(7)) || 2;
const wanted = args.filter((a) => !a.startsWith('--'));
const sites = knownSites();
for (const name of wanted) {
  if (!sites[name]) throw new Error(`Unknown site ${name}. Known: ${Object.keys(sites).join(', ')}`);
}
const queue = (wanted.length ? wanted : Object.keys(sites))
  .filter((name) => force || wanted.length || !fs.existsSync(path.join(corpus, name, 'chrome.json')));

const browser = await launch();
let failures = 0;
try {
  await Promise.all(Array.from({ length: Math.min(jobs, queue.length) }, async () => {
    for (let name; (name = queue.shift());) {
      try {
        const r = await capture(browser, name, sites[name]);
        console.log(`${r.blocked ? 'BLOCKED' : 'ok     '} ${name.padEnd(16)} ${r.status}  words=${r.words}`
          + ` links=${r.links} css=${r.sheets} dom=${r.kb}KB ${r.seconds.toFixed(1)}s`
          + (r.partial ? ' PARTIAL' : '') + (r.missing ? ` MISSING-CSS=${r.missing}` : '') + (r.truncated ? ' TRUNCATED' : ''));
      } catch (error) {
        failures++;
        console.log(`FAILED  ${name.padEnd(16)} ${error.message.split('\n')[0]}`);
      }
    }
  }));
} finally {
  await browser.close();
}
process.exitCode = failures ? 1 : 0;
