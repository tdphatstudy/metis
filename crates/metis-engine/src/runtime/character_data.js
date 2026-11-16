((Node, DOMException, adapters) => {
  'use strict';
  const allocate = adapters.allocate, domString = adapters.domString, document = adapters.document;
  const apply = Reflect.apply, slice = String.prototype.slice;
  const indexOf = Array.prototype.indexOf, join = Array.prototype.join;
  const weakGet = WeakMap.prototype.get, weakSet = WeakMap.prototype.set;
  const defineProperty = Object.defineProperty;
  const ownerDocument = Object.getOwnPropertyDescriptor(Node.prototype, 'ownerDocument').get;
  const insertBefore = Node.prototype.insertBefore;
  const records = new WeakMap();
  const get = value => apply(weakGet, records, [value]);
  function record(value, kind) {
    const state = get(value);
    if (!state || kind !== undefined && state.kind !== kind) throw new TypeError('Illegal CharacterData invocation');
    return state;
  }
  const part = (value, start, end) => apply(slice, value, [start, end]);
  const unsignedLong = value => +value >>> 0;
  function requireArguments(length, required, method) {
    if (length < required) throw new TypeError(method + ' requires ' + required + ' arguments');
  }
  function range(node, offset) {
    if (offset > node.text.length) throw new DOMException('Character data offset exceeds length', 'IndexSizeError');
  }
  function replace(node, offset, count, value) {
    range(node, offset);
    const source = node.text;
    node.text = part(source, 0, offset) + value + part(source, offset + count);
  }
  function create(Type, data, owner) {
    const node = allocate(Type, data, owner);
    apply(weakSet, records, [node, {kind: data.tag, target: data.attrs?.target || ''}]);
    return node;
  }
  class CharacterData extends Node {
    constructor() { throw new TypeError('Illegal constructor'); }
    get data() { record(this); return this.text; }
    set data(value) { record(this); this.text = value === null ? '' : domString(value); }
    get length() { record(this); return this.text.length; }
    substringData(offset, count) {
      record(this); requireArguments(arguments.length, 2, 'substringData');
      offset = unsignedLong(offset); count = unsignedLong(count); range(this, offset);
      return part(this.text, offset, offset + count);
    }
    appendData(data) {
      record(this); requireArguments(arguments.length, 1, 'appendData');
      const value = domString(data);
      replace(this, this.text.length, 0, value);
    }
    insertData(offset, data) {
      record(this); requireArguments(arguments.length, 2, 'insertData');
      offset = unsignedLong(offset); const value = domString(data);
      replace(this, offset, 0, value);
    }
    deleteData(offset, count) {
      record(this); requireArguments(arguments.length, 2, 'deleteData');
      offset = unsignedLong(offset); count = unsignedLong(count);
      replace(this, offset, count, '');
    }
    replaceData(offset, count, data) {
      record(this); requireArguments(arguments.length, 3, 'replaceData');
      offset = unsignedLong(offset); count = unsignedLong(count); const value = domString(data);
      replace(this, offset, count, value);
    }
  }
  class Text extends CharacterData {
    constructor(data = '') {
      // Allocation never calls an exposed constructor/super chain. Page code
      // may replace that chain, so it must not receive private initialization
      // data or an internal construction capability.
      return create(new.target, {tag: '#text', text: domString(data)}, document());
    }
    splitText(offset) {
      record(this, '#text'); requireArguments(arguments.length, 1, 'splitText');
      offset = unsignedLong(offset); range(this, offset);
      const source = this.text;
      const result = create(Text, {tag: '#text', text: part(source, offset)}, apply(ownerDocument, this, []));
      // Insert before shortening so an insertion failure leaves the old data
      // intact. Detached nodes still return a detached sibling candidate.
      if (this.parentNode) apply(insertBefore, this.parentNode, [result, this.nextSibling]);
      replace(this, offset, source.length - offset, '');
      return result;
    }
    get wholeText() {
      record(this, '#text');
      if (!this.parentNode) return this.text;
      const siblings = this.parentNode.childNodes;
      let first = apply(indexOf, siblings, [this]);
      while (first > 0 && get(siblings[first - 1])?.kind === '#text') first--;
      const values = [];
      for (let index = first; index >= 0 && index < siblings.length && get(siblings[index])?.kind === '#text'; index++) values[values.length] = siblings[index].text;
      return apply(join, values, ['']);
    }
  }
  class Comment extends CharacterData {
    constructor(data = '') {
      return create(new.target, {tag: '#comment', text: domString(data)}, document());
    }
  }
  class ProcessingInstruction extends CharacterData {
    constructor() { throw new TypeError('Illegal constructor'); }
    get target() { return record(this, '#processing-instruction').target; }
  }
  for (const [type, name] of [[CharacterData, 'CharacterData'], [Text, 'Text'], [Comment, 'Comment'], [ProcessingInstruction, 'ProcessingInstruction']]) {
    defineProperty(type.prototype, Symbol.toStringTag, {value: name, configurable: true});
  }
  function make(data, owner) {
    if (data.tag === '#text') return create(Text, data, owner);
    if (data.tag === '#comment') return create(Comment, data, owner);
    if (data.tag === '#processing-instruction') return create(ProcessingInstruction, data, owner);
    throw new TypeError('Expected character data node');
  }
  return {CharacterData, Text, Comment, ProcessingInstruction, make};
})
