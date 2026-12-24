// Offline checks of the reference capture: `npm test` in this folder.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { inlineImports, isBlocked, launch, measure, publicRequest, writeCache } from './lib.mjs';

for (const address of ['http://localhost/', 'https://127.0.0.1/', 'https://[::1]/', 'https://10.1.2.3/',
  'https://192.168.0.1/', 'https://169.254.1.1/', 'https://[fe80::1]/', 'https://router/',
  'https://printer.local/', 'file:///etc/passwd']) {
  assert.equal(publicRequest(address), false, address);
}
for (const address of ['https://example.com/a', 'http://93.184.216.34/', 'data:text/css,', 'blob:x']) {
  assert.equal(publicRequest(address), true, address);
}

const sheets = {
  'https://s.test/a.css': '@import "b.css"; @import url(c.css) screen; @import "gone.css"; p{color:red}',
  'https://s.test/b.css': 'b{top:0}',
  'https://s.test/c.css': '@import "a.css"; i{left:0}',
};
const merged = inlineImports(sheets['https://s.test/a.css'], 'https://s.test/a.css', sheets, 0);
assert.match(merged, /b\{top:0\}/);
assert.match(merged, /@media screen \{\n[\s\S]*i\{left:0\}/);
assert.match(merged, /@import "gone\.css"/);
assert.ok(merged.length < 2000, 'an import cycle stays bounded');

const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'metis-reference-'));
try {
  assert.equal(writeCache(folder, 'https://s.test/', sheets, ['https://s.test/b.css', 'bad\nkey']), 1);
  assert.equal(fs.readFileSync(path.join(folder, '0.rc'), 'utf8'),
    'METIS-RC1\nhttps://s.test/\nhttps://s.test/b.css\ntext/css\n\n\n1828416301\n8\nb{top:0}');
} finally {
  fs.rmSync(folder, { recursive: true, force: true });
}

assert.equal(isBlocked(200, 'https://a.test/', { title: 'News', segments: [] }), false);
assert.equal(isBlocked(403, 'https://a.test/', { title: 'News', segments: [] }), true);
assert.equal(isBlocked(200, 'https://a.test/verify/traffic', { title: '', segments: [] }), true);
assert.equal(isBlocked(200, 'https://a.test/', { title: '', segments: [{ text: 'Prove your humanity' }] }), true);

const fixture = `<!DOCTYPE html><title>Fixture</title><style>
  body{margin:0;font:16px/20px monospace} .gone{display:none} .unseen{visibility:hidden}
  .faded{opacity:0} .cut{height:20px;overflow:hidden} .sr{position:absolute;width:1px;height:1px;overflow:hidden}
  .up{text-transform:uppercase} .scroller{height:40px;overflow:auto}
</style><link rel="stylesheet" href="https://s.test/missing.css">
<p>Shown words</p><p class=gone>Absent</p><p class=unseen>Invisible</p><div class=faded>Faded</div>
<div class=cut><div>First row</div><div>Clipped row</div></div><span class=sr>Reader only</span>
<p class=up>loud</p><details><summary>Summary line</summary><p>Folded away</p></details>
<div class=scroller><div>Top item</div><div style="height:200px"></div></div>
<p>Plain <b>bold</b> tail</p><div id=host><span>Slotted text</span><span slot=none>Never slotted</span></div>
<a href="https://s.test/next"><img alt="logo" width=20 height=20>Next page</a>
<input type=checkbox id=box><input type=password value="secret"><input id=name>
<iframe srcdoc="Framed words"></iframe><noscript>No script</noscript>
<script>
  document.querySelector('#host').attachShadow({mode:'open'}).innerHTML =
    '<style>b{font-style:italic}</style><b>Shadow text</b><slot></slot>';
  document.querySelector('.scroller').scrollTop = 100;
  box.checked = true; document.querySelector('#name').value = 'typed';
</script>`;

const browser = await launch();
try {
  const page = await browser.newPage({ viewport: { width: 1200, height: 800 } });
  await page.route('**/*', (route) => route.abort());
  await page.setContent(fixture);
  const result = await measure(page, {});
  const text = result.data.segments.map((s) => s.text).join('|');
  for (const word of ['Shown words', 'First row', 'LOUD', 'Summary line', 'Top item', 'Shadow text',
    'Slotted text', 'Next page']) {
    assert.ok(text.includes(word), `${word} is visible: ${text}`);
  }
  for (const word of ['Absent', 'Invisible', 'Faded', 'Clipped row', 'Reader only', 'Folded away',
    'Never slotted', 'Framed', 'No script']) {
    assert.ok(!text.includes(word), `${word} is hidden: ${text}`);
  }
  const block = (word) => result.data.segments.find((s) => s.text === word).block;
  assert.equal(block('Plain'), block('bold'), 'inline text stays in its paragraph');
  assert.equal(block('Plain'), block('tail'));
  assert.notEqual(block('Plain'), block('Shown words'));
  const at = (word) => result.data.segments.find((s) => s.text === word).y;
  assert.ok(at('Top item') > at('Summary line'), 'a scrolled box is measured from its top');
  assert.deepEqual(result.data.links.map((l) => [l.text, l.href]), [['Next page', 'https://s.test/next']]);
  assert.equal(result.data.images.length, 1);
  assert.equal(result.missingSheets, 1);
  assert.match(result.html, /<style data-metis-scope="1">b \{|<style data-metis-scope="1">b\{/);
  assert.match(result.html, /<b data-metis-scope="1">Shadow text<\/b>/);
  assert.match(result.html, /<input type="checkbox" id="box" checked="">/);
  assert.match(result.html, /id="name" value="typed"/);
  for (const gone of ['<script', 'secret', 'Never slotted', 'Framed words</', 'No script']) {
    assert.ok(!result.html.replace(/srcdoc="[^"]*"/, '').includes(gone), `${gone} stays out of the DOM`);
  }
} finally {
  await browser.close();
}
console.log('PASS: reference capture');
