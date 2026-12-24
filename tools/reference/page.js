// Runs inside the captured page. Walks the composed tree (shadow roots and
// slots included) once, producing the DOM Metis can read and what is visible.
({ sheets }) => {
  const WIDTH = window.innerWidth;
  const MAX_SEGMENTS = 20000, MAX_DOM = 3800000;
  const SKIP = new Set(['SCRIPT', 'NOSCRIPT', 'TEMPLATE', 'BASE']);
  const VOID = new Set(['area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta',
    'source', 'track', 'wbr']);
  const escapeText = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  const escapeAttr = (s) => s.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;');
  const styleText = (s) => s.replace(/</g, '\\3c ');
  const links = [], images = [], segments = [], used = new Map();
  let html = '', size = 0, scopes = 0, clipped = false, missing = 0, blocks = 0;
  const push = (s) => {
    size += s.length;
    if (size <= MAX_DOM) html += s; else clipped = true;
  };

  const rules = (sheet) => {
    try { return Array.from(sheet.cssRules, (r) => r.cssText); } catch { return null; }
  };
  // Script-built sheets keep their rules only in the CSSOM.
  const styleSource = (el) => {
    const written = el.textContent || '';
    const live = el.sheet && rules(el.sheet);
    if (!live) return written;
    if (!written.trim()) return live.join('\n');
    try {
      const parsed = new CSSStyleSheet();
      parsed.replaceSync(written);
      if (live.length > parsed.cssRules.length) return live.join('\n');
    } catch {}
    return written;
  };

  const infinite = { l: -1e9, t: -1e9, r: 1e9, b: 1e9 };
  const meet = (a, b) => ({ l: Math.max(a.l, b.l), t: Math.max(a.t, b.t),
    r: Math.min(a.r, b.r), b: Math.min(a.b, b.b) });
  const boxOf = (rect) => ({ l: rect.left + scrollX, t: rect.top + scrollY,
    r: rect.right + scrollX, b: rect.bottom + scrollY });
  // What survives of a box after clipping, or null if a reader cannot see it.
  const visiblePart = (rect, clip) => {
    const part = meet(boxOf(rect), clip);
    if (part.r - part.l < 2 || part.b - part.t < 2) return null;
    if (part.r <= 0 || part.l >= WIDTH || part.b <= 0) return null;
    return { x: Math.round(part.l), y: Math.round(part.t),
      w: Math.round(part.r - part.l), h: Math.round(part.b - part.t) };
  };

  // State flows down the composed tree: hidden, the clip of normal-flow
  // children, and the clip an absolutely positioned descendant sees.
  const enter = (el, state) => {
    const css = getComputedStyle(el);
    if (css.display === 'none') return { ...state, hidden: true, css };
    const hidden = state.hidden || Number(css.opacity) === 0 || css.contentVisibility === 'hidden'
      || (css.display !== 'contents' && !el.checkVisibility())
      || /^inset\((50|100)%/.test(css.clipPath)
      || /^rect\((0px|1px),? (0px|1px),? (0px|1px),? (0px|1px)\)$/.test(css.clip);
    let clip = css.position === 'fixed' ? infinite
      : css.position === 'absolute' ? state.positioned : state.clip;
    let positioned = state.positioned;
    if (css.position !== 'static') positioned = clip;
    const root = el === document.documentElement || el === document.body;
    const x = css.overflowX === 'hidden' || css.overflowX === 'clip';
    const y = css.overflowY === 'hidden' || css.overflowY === 'clip';
    if (!root && css.display !== 'contents' && css.display !== 'inline' && (x || y)) {
      const box = boxOf(el.getBoundingClientRect());
      clip = meet(clip, { l: x ? box.l : -1e9, r: x ? box.r : 1e9,
        t: y ? box.t : -1e9, b: y ? box.b : 1e9 });
      if (css.position !== 'static') positioned = clip;
    }
    // Text of one box (paragraph, cell, button, flex item) shares a number.
    const block = css.display === 'inline' || css.display === 'contents' ? state.block : ++blocks;
    return { hidden, clip, positioned, css, block };
  };

  const transform = (word, css) => css.textTransform === 'uppercase' ? word.toUpperCase()
    : css.textTransform === 'lowercase' ? word.toLowerCase()
      : css.textTransform === 'capitalize' ? word.replace(/^./u, (c) => c.toUpperCase()) : word;

  // One segment per line of each text node.
  const words = (node, state) => {
    if (state.hidden || state.css.visibility !== 'visible' || segments.length >= MAX_SEGMENTS) return;
    const range = document.createRange();
    let line = null;
    for (const match of node.data.matchAll(/\S+/gu)) {
      range.setStart(node, match.index);
      range.setEnd(node, match.index + match[0].length);
      const rect = range.getClientRects()[0];
      const seen = rect && visiblePart(rect, state.clip);
      if (!seen) continue;
      const word = transform(match[0], state.css);
      if (line && Math.abs(seen.y - line.y) < Math.max(4, line.h / 2) && seen.x >= line.x) {
        line.text += ' ' + word;
        line.w = Math.max(line.w, seen.x + seen.w - line.x);
        line.h = Math.max(line.h, seen.h);
      } else {
        if (line) segments.push(line);
        line = { text: word, block: state.block, ...seen };
      }
    }
    if (line) segments.push(line);
  };

  const attributes = (el, tag) => {
    let out = '';
    for (const { name, value } of el.attributes) {
      if (!/^[A-Za-z0-9_:-]+$/.test(name) || name.startsWith('data-metis-') || name.startsWith('on')
        || name === 'nonce' || name === 'integrity') continue;
      // Long inline data and vector paths cost budget and carry no layout.
      let v = value;
      if (v.length > 2000 && /^data:/i.test(v)) v = 'data:,';
      if (name === 'd' && v.length > 200) v = '';
      if (tag === 'link' && name === 'href') v = el.href;
      if ((name === 'checked' && tag === 'input') || (name === 'selected' && tag === 'option')
        || (name === 'value' && tag === 'input')) continue;
      out += ` ${name}="${escapeAttr(v)}"`;
    }
    // Scripts change form state without touching attributes.
    if (tag === 'input') {
      if (el.checked) out += ' checked=""';
      // An unset checkbox or radio reports "on", which the page never wrote.
      const implied = (el.type === 'checkbox' || el.type === 'radio') && !el.hasAttribute('value');
      if (el.type !== 'password' && el.type !== 'file' && el.value && !implied) {
        out += ` value="${escapeAttr(el.value.slice(0, 2000))}"`;
      }
    }
    if (tag === 'option' && el.selected) out += ' selected=""';
    return out;
  };

  const children = (el) => {
    if (el.shadowRoot) return { nodes: el.shadowRoot.childNodes, root: el.shadowRoot };
    if (el.localName === 'slot') {
      const assigned = el.assignedNodes();
      if (assigned.length) return { nodes: assigned, assigned: true };
    }
    return { nodes: el.childNodes };
  };

  // `scope` is the shadow tree a node belongs to; slotted nodes keep their own.
  const scopeOf = new WeakMap();
  const walk = (node, state, depth) => {
    if (depth > 250) return;
    if (node.nodeType === Node.TEXT_NODE) {
      push(escapeText(node.data));
      words(node, state);
      return;
    }
    if (node.nodeType !== Node.ELEMENT_NODE || SKIP.has(node.tagName)) return;
    const el = node, tag = el.localName;
    if (!/^[A-Za-z0-9:-]+$/.test(el.tagName)) return;
    if (tag === 'meta' && el.httpEquiv && /^(refresh|content-security-policy)$/i.test(el.httpEquiv)) return;
    const scope = scopeOf.get(el.getRootNode()) || 0;
    const mark = scope ? ` data-metis-scope="${scope}"` : '';
    const sheetLink = tag === 'link' && /(^|\s)stylesheet(\s|$)/i.test(el.rel);
    if (sheetLink) {
      if (el.disabled) return;
      const body = sheets[el.href];
      // A sheet inside a shadow tree must stay scoped, so it goes inline.
      if (scope || el.href.startsWith('data:')) {
        if (body !== undefined) push(`<style${mark}>${styleText(body)}</style>`);
        return;
      }
      // Themes not in use keep their address elsewhere and have no `href`.
      if (body === undefined) missing += el.getAttribute('href') ? 1 : 0;
      else used.set(el.href, body);
    }
    if (tag === 'style') {
      const media = el.media ? ` media="${escapeAttr(el.media)}"` : '';
      if (!el.sheet?.disabled) push(`<style${mark}${media}>${styleText(styleSource(el))}</style>`);
      return;
    }
    const next = enter(el, state);
    push(`<${el.tagName === el.tagName.toUpperCase() ? tag : el.tagName}${mark}${attributes(el, tag)}>`);
    if (!next.hidden && next.css.visibility === 'visible') {
      const media = tag === 'img' || tag === 'video' || tag === 'canvas' || tag === 'svg'
        || (tag === 'input' && el.type === 'image');
      if (media) {
        const seen = visiblePart(el.getBoundingClientRect(), next.clip);
        if (seen) images.push({ ...seen, tag, alt: (el.getAttribute('alt') || '').slice(0, 200) });
      }
      if (tag === 'a' && el.href) {
        for (const rect of el.getClientRects()) {
          const seen = visiblePart(rect, next.clip);
          if (!seen) continue;
          const text = (el.innerText || el.getAttribute('aria-label') || '').trim().replace(/\s+/g, ' ');
          links.push({ text: text.slice(0, 200), href: el.href.slice(0, 2000), x: seen.x, y: seen.y });
          break;
        }
      }
    }
    if (VOID.has(tag)) return;
    if (tag === 'textarea') push(escapeText(el.value));
    else {
      const inner = children(el);
      if (inner.root) {
        const id = ++scopes;
        scopeOf.set(inner.root, id);
        const owned = [...inner.root.adoptedStyleSheets].flatMap((s) => rules(s) || []);
        if (owned.length) push(`<style data-metis-scope="${id}">${styleText(owned.join('\n'))}</style>`);
      }
      // A frame's own document stays out: Metis offers it as a separate page.
      // A closed disclosure still reports boxes for its hidden content.
      const closed = tag === 'details' && !el.open;
      const summary = closed && el.querySelector(':scope > summary');
      if (tag !== 'iframe') {
        for (const child of inner.nodes) {
          walk(child, closed && child !== summary ? { ...next, hidden: true } : next, depth + 1);
        }
      }
    }
    if (tag === 'head') {
      const owned = [...document.adoptedStyleSheets].flatMap((s) => rules(s) || []);
      if (owned.length) push(`<style>${styleText(owned.join('\n'))}</style>`);
    }
    push(`</${el.tagName === el.tagName.toUpperCase() ? tag : el.tagName}>`);
  };

  // Measure every inner scroller from its top, so its items keep their order.
  const rewind = (root) => {
    for (const el of root.querySelectorAll('*')) {
      if (el.scrollTop || el.scrollLeft) el.scrollTo({ top: 0, left: 0, behavior: 'instant' });
      if (el.shadowRoot) rewind(el.shadowRoot);
    }
  };
  rewind(document);
  scrollTo({ top: 0, left: 0, behavior: 'instant' });

  walk(document.documentElement, { hidden: false, clip: infinite, positioned: infinite, block: 0 }, 0);
  const root = document.scrollingElement || document.documentElement;
  return {
    html: '<!DOCTYPE html>' + html,
    truncated: clipped || segments.length >= MAX_SEGMENTS,
    stylesheets: [...used.keys()],
    missingSheets: missing,
    data: {
      title: document.title.slice(0, 300),
      width: root.scrollWidth, height: root.scrollHeight,
      segments, images, links,
    },
  };
}
