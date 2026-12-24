// The document's selection: at most one Range and the end it was extended to. A terminal
// draws no selection, so only scripts create and read it.
((DOMException, dom) => {
  'use strict';
  const {document, Range, create, inDocument, childCount, changed} = dom;
  const apply = Reflect.apply, define = Object.defineProperty, prototype = Range.prototype;
  const getter = name => { const get = Object.getOwnPropertyDescriptor(prototype, name).get; return range => apply(get, range, []); };
  const startNode = getter('startContainer'), startOffset = getter('startOffset');
  const endNode = getter('endContainer'), endOffset = getter('endOffset'), isCollapsed = getter('collapsed');
  const method = name => { const run = prototype[name]; return (range, ...args) => apply(run, range, args); };
  const setStart = method('setStart'), setEnd = method('setEnd'), comparePoint = method('comparePoint');
  const text = method('toString'), intersects = method('intersectsNode');
  const token = {}, fail = (name, message) => { throw new DOMException(message, name); };
  let range = null, backward = false, selection = null;
  function check(value) { if (value !== selection) throw new TypeError('Illegal Selection invocation'); }
  function need() { if (!range) fail('InvalidStateError', 'There is no selection'); return range; }
  function replace(next, reversed = false) {
    if (next === range && reversed === backward) return;
    range = next; backward = reversed; changed();
  }
  function between(anchor, anchorOffset, focus, focusOffset) {
    const next = create(document);
    // Setting a boundary also checks the node and its offset.
    setStart(next, focus, focusOffset);
    setStart(next, anchor, anchorOffset); setEnd(next, anchor, anchorOffset);
    if (!inDocument(anchor) || !inDocument(focus)) return;
    const reversed = comparePoint(next, focus, focusOffset) < 0;
    if (reversed) setStart(next, focus, focusOffset); else setEnd(next, focus, focusOffset);
    replace(next, reversed);
  }
  const anchor = () => backward ? [endNode(range), endOffset(range)] : [startNode(range), startOffset(range)];
  const focus = () => backward ? [startNode(range), startOffset(range)] : [endNode(range), endOffset(range)];
  class Selection {
    constructor(key) { if (key !== token) throw new TypeError('Illegal constructor'); }
    get anchorNode() { check(this); return range ? anchor()[0] : null; }
    get anchorOffset() { check(this); return range ? anchor()[1] : 0; }
    get focusNode() { check(this); return range ? focus()[0] : null; }
    get focusOffset() { check(this); return range ? focus()[1] : 0; }
    get isCollapsed() { check(this); return !range || isCollapsed(range); }
    get rangeCount() { check(this); return range ? 1 : 0; }
    get type() { check(this); return !range ? 'None' : isCollapsed(range) ? 'Caret' : 'Range'; }
    get direction() { check(this); return !range || isCollapsed(range) ? 'none' : backward ? 'backward' : 'forward'; }
    getRangeAt(index) {
      check(this);
      if (!range || Number(index) >>> 0) fail('IndexSizeError', 'No range has this index');
      return range;
    }
    addRange(next) { check(this); if (inDocument(startNode(next)) && !range) replace(next); }
    removeRange(other) { check(this); startNode(other); if (other !== range) fail('NotFoundError', 'The range is not selected'); replace(null); }
    removeAllRanges() { check(this); replace(null); }
    empty() { check(this); replace(null); }
    collapse(node, offset = 0) { check(this); if (node == null) replace(null); else between(node, offset, node, offset); }
    setPosition(node, offset = 0) { this.collapse(node, offset); }
    collapseToStart() { check(this); need(); between(startNode(range), startOffset(range), startNode(range), startOffset(range)); }
    collapseToEnd() { check(this); need(); between(endNode(range), endOffset(range), endNode(range), endOffset(range)); }
    extend(node, offset = 0) { check(this); need(); if (inDocument(node)) between(...anchor(), node, offset); }
    setBaseAndExtent(first, firstOffset, last, lastOffset) {
      check(this);
      if (arguments.length < 4) throw new TypeError('setBaseAndExtent requires two positions');
      between(first, firstOffset, last, lastOffset);
    }
    selectAllChildren(node) { check(this); between(node, 0, node, childCount(node)); }
    containsNode(node, partial = false) {
      check(this);
      if (!range || !inDocument(node)) return false;
      if (partial) return intersects(range, node);
      const parent = node.parentNode;
      if (!parent) return false;
      const at = Array.prototype.indexOf.call(parent.childNodes, node);
      return comparePoint(range, parent, at) === 0 && comparePoint(range, parent, at + 1) === 0;
    }
    toString() { check(this); return range ? text(range) : ''; }
  }
  define(Selection.prototype, Symbol.toStringTag, {value: 'Selection', configurable: true});
  selection = new Selection(token);
  return {Selection, getSelection: () => selection};
})
