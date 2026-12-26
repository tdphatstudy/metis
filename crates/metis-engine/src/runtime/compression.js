// CompressionStream and DecompressionStream: gzip (RFC 1952), zlib (RFC 1950) and raw deflate
// (RFC 1951). Written in the page's own language, so that packed data from a page is only ever
// read inside its virtual machine.
((string, TransformStream) => {
  'use strict';
  const LIMIT = 32 * 1024 * 1024, WINDOW = 32768, CHUNK = 65536;
  const FORMATS = ['gzip', 'deflate', 'deflate-raw'];
  const more = {}, bad = () => new TypeError('The compressed data was not valid');
  const LENGTHS = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
  const LENGTH_BITS = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
  const DISTANCES = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
  const DISTANCE_BITS = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
  const ORDER = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

  function format(value) {
    value = string(value);
    if (!FORMATS.includes(value)) throw new TypeError('Unsupported compression format');
    return value;
  }
  function octets(chunk) {
    if (ArrayBuffer.isView(chunk)) return new Uint8Array(chunk.buffer, chunk.byteOffset, chunk.byteLength);
    if (chunk instanceof ArrayBuffer) return new Uint8Array(chunk);
    throw new TypeError('Expected a buffer source');
  }
  let crcTable;
  function crc(sum, bytes) {
    if (!crcTable) {
      crcTable = new Int32Array(256);
      for (let i = 0; i < 256; i++) {
        let value = i;
        for (let bit = 0; bit < 8; bit++) value = value & 1 ? value >>> 1 ^ 0xedb88320 : value >>> 1;
        crcTable[i] = value;
      }
    }
    sum = ~sum;
    for (let i = 0; i < bytes.length; i++) sum = sum >>> 8 ^ crcTable[(sum ^ bytes[i]) & 255];
    return ~sum;
  }
  function adler(sum, bytes) {
    let low = sum & 65535, high = sum >>> 16;
    for (let i = 0; i < bytes.length;) {
      const end = Math.min(i + 3800, bytes.length);
      for (; i < end; i++) { low += bytes[i]; high += low; }
      low %= 65521; high %= 65521;
    }
    return (high << 16 | low) >>> 0;
  }
  const checksum = kind => kind === 'gzip' ? crc : kind === 'deflate' ? adler : sum => sum;

  // Every way the next bits can continue, by the bits themselves: the symbol and its length.
  function table(lengths) {
    const count = new Int32Array(16);
    for (const length of lengths) count[length]++;
    count[0] = 0;
    let bits = 15;
    while (bits > 1 && !count[bits]) bits--;
    const next = new Int32Array(17);
    for (let length = 1, code = 0; length <= 15; length++) {
      next[length] = code;
      code += count[length];
      if (code > 1 << length) throw bad();
      code <<= 1;
    }
    const entries = new Int32Array(1 << bits);
    for (let symbol = 0; symbol < lengths.length; symbol++) {
      const length = lengths[symbol];
      if (!length) continue;
      let code = next[length]++, turned = 0;
      for (let i = 0; i < length; i++) { turned = turned << 1 | code & 1; code >>= 1; }
      for (let at = turned; at < entries.length; at += 1 << length) entries[at] = symbol << 4 | length;
    }
    return {bits, entries};
  }
  let fixed;
  const fixedLengths = () => {
    const lengths = new Uint8Array(288);
    lengths.fill(8, 0, 144); lengths.fill(9, 144, 256); lengths.fill(7, 256, 280); lengths.fill(8, 280);
    return lengths;
  };

  // Reads what has arrived and waits for more at a `yield`, which hands in the next bytes.
  function* inflate(kind, emit) {
    let input = new Uint8Array(0), at = 0, hold = 0, held = 0;
    let out = new Uint8Array(CHUNK + WINDOW), size = 0, sent = 0, total = 0, sum = kind === 'deflate' ? 1 : 0;
    const check = checksum(kind);
    // Never more than 24 bits at a time.
    function peek(count) {
      while (held < count) {
        if (at >= input.length) return false;
        hold |= input[at++] << held; held += 8;
      }
      return true;
    }
    function take(count) {
      if (!peek(count)) throw more;
      const value = hold & (1 << count) - 1;
      hold >>>= count; held -= count;
      return value;
    }
    function symbol(code) {
      // The last symbol may be shorter than the longest one, with nothing after it.
      peek(code.bits);
      const entry = code.entries[hold & (1 << code.bits) - 1], length = entry & 15;
      if (length > held) throw more;
      if (!length) throw held < code.bits ? more : bad();
      hold >>>= length; held -= length;
      return entry >> 4;
    }
    // Do `step` whole or, when the input ends inside it, not at all.
    function* whole(step) {
      for (;;) {
        const before = [at, hold, held];
        try { return step(); } catch (error) { if (error !== more) throw error; }
        [at, hold, held] = before;
        const next = yield;
        const rest = input.subarray(at);
        const joined = new Uint8Array(rest.length + next.length);
        joined.set(rest); joined.set(next, rest.length);
        input = joined; at = 0;
      }
    }
    function flush() {
      if (size === sent) return;
      const part = out.slice(sent, size);
      total += part.length;
      if (total > LIMIT) throw new TypeError('The decompressed data is too large');
      sum = check(sum, part); sent = size;
      emit(part);
      if (size > WINDOW) { out.copyWithin(0, size - WINDOW, size); size = sent = WINDOW; }
    }
    const word = () => take(16) | take(16) << 16;
    const skipText = () => { while (take(8)); };

    if (kind === 'gzip') {
      const flags = yield* whole(() => {
        if (take(8) !== 0x1f || take(8) !== 0x8b || take(8) !== 8) throw bad();
        const flags = take(8);
        if (flags & 0xe0) throw bad();
        word(); take(16);
        return flags;
      });
      if (flags & 4) yield* whole(() => { for (let left = take(16); left > 0; left--) take(8); });
      if (flags & 8) yield* whole(skipText);
      if (flags & 16) yield* whole(skipText);
      if (flags & 2) yield* whole(() => take(16));
    } else if (kind === 'deflate') yield* whole(() => {
      const method = take(8), flags = take(8);
      if ((method & 15) !== 8 || method >> 4 > 7 || (method << 8 | flags) % 31 || flags & 32) throw bad();
    });

    for (let last = 0; !last;) {
      let codes;
      const block = yield* whole(() => {
        const final = take(1), type = take(2);
        if (type === 3) throw bad();
        if (type === 0) {
          take(held & 7);
          const length = take(16);
          if ((take(16) ^ length) !== 65535) throw bad();
          return {final, stored: length};
        }
        if (type === 1) {
          fixed ??= [table(fixedLengths()), table(new Uint8Array(30).fill(5))];
          codes = fixed;
          return {final};
        }
        const literals = take(5) + 257, distances = take(5) + 1, count = take(4) + 4;
        if (literals > 286 || distances > 30) throw bad();
        const order = new Uint8Array(19);
        for (let i = 0; i < count; i++) order[ORDER[i]] = take(3);
        const code = table(order), lengths = new Uint8Array(literals + distances);
        for (let i = 0; i < lengths.length;) {
          const value = symbol(code);
          if (value < 16) { lengths[i++] = value; continue; }
          if (value === 16 && !i) throw bad();
          const repeated = value === 16 ? lengths[i - 1] : 0;
          const times = value === 16 ? take(2) + 3 : value === 17 ? take(3) + 3 : take(7) + 11;
          if (i + times > lengths.length) throw bad();
          lengths.fill(repeated, i, i += times);
        }
        if (!lengths[256]) throw bad();
        codes = [table(lengths.subarray(0, literals)), table(lengths.subarray(literals))];
        return {final};
      });
      last = block.final;
      if (block.stored !== undefined) {
        for (let left = block.stored; left > 0;) {
          // Whole bytes may still be held from the header.
          if (held) { out[size++] = yield* whole(() => take(8)); left--; }
          else {
            if (at >= input.length) yield* whole(() => { if (!peek(8)) throw more; });
            else {
              const part = input.subarray(at, at + Math.min(left, CHUNK));
              out.set(part, size); size += part.length; at += part.length; left -= part.length;
            }
          }
          if (size >= CHUNK - 1 || size + Math.min(left, CHUNK) > out.length) flush();
        }
        continue;
      }
      const [literals, distances] = codes;
      let length = 0, distance = 0;
      const step = () => {
        length = symbol(literals);
        if (length < 257) return;
        length -= 257;
        if (length > 28) throw bad();
        length = 257 + LENGTHS[length] + take(LENGTH_BITS[length]);
        distance = symbol(distances);
        if (distance > 29) throw bad();
        distance = DISTANCES[distance] + take(DISTANCE_BITS[distance]);
      };
      for (;;) {
        // A step takes 48 bits at most.
        if (input.length - at >= 8) step(); else yield* whole(step);
        if (length < 256) out[size++] = length;
        else if (length === 256) break;
        else {
          length -= 257;
          if (distance > size) throw bad();
          for (let from = size - distance; length > 0; length--) out[size++] = out[from++];
        }
        if (size > CHUNK + WINDOW - 300) flush();
      }
    }
    flush();
    yield* whole(() => {
      take(held & 7);
      if (kind === 'gzip') {
        if (word() !== (sum | 0) || word() !== (total | 0)) throw bad();
      } else if (kind === 'deflate') {
        const wanted = take(8) << 24 | take(8) << 16 | take(8) << 8 | take(8);
        if (wanted !== (sum | 0)) throw bad();
      }
    });
    if (held || at < input.length) throw bad();
  }

  // One block of fixed codes for each chunk, with repeats found inside the chunk.
  function deflater(kind) {
    let bytes = [], hold = 0, held = 0, total = 0, sum = kind === 'deflate' ? 1 : 0;
    const check = checksum(kind);
    function put(value, count) {
      hold |= value << held; held += count;
      while (held >= 8) { bytes.push(hold & 255); hold >>>= 8; held -= 8; }
    }
    function code(value, count) {
      let turned = 0;
      for (let i = 0; i < count; i++) { turned = turned << 1 | value & 1; value >>= 1; }
      put(turned, count);
    }
    function literal(value) {
      if (value < 144) code(48 + value, 8);
      else if (value < 256) code(256 + value, 9);
      else if (value < 280) code(value - 256, 7);
      else code(value - 88, 8);
    }
    function pair(length, distance) {
      let i = LENGTHS.length - 1;
      while (LENGTHS[i] > length) i--;
      literal(257 + i); put(length - LENGTHS[i], LENGTH_BITS[i]);
      i = DISTANCES.length - 1;
      while (DISTANCES[i] > distance) i--;
      code(i, 5); put(distance - DISTANCES[i], DISTANCE_BITS[i]);
    }
    const sent = () => { const part = new Uint8Array(bytes); bytes = []; return part; };
    if (kind === 'gzip') bytes.push(0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255);
    else if (kind === 'deflate') bytes.push(0x78, 0x9c);
    return {
      add(data) {
        total += data.length; sum = check(sum, data);
        put(0, 1); put(1, 2);
        const seen = new Int32Array(8192).fill(-1), end = data.length;
        for (let at = 0; at < end;) {
          let length = 0, before = -1;
          if (at + 3 < end) {
            const key = Math.imul(data[at] | data[at + 1] << 8 | data[at + 2] << 16, 0x9e3779b1) >>> 19;
            before = seen[key]; seen[key] = at;
            if (before >= 0 && at - before <= WINDOW)
              while (length < 258 && at + length < end && data[before + length] === data[at + length]) length++;
          }
          if (length > 3) { pair(length, at - before); at += length; }
          else literal(data[at++]);
        }
        literal(256);
        return sent();
      },
      end() {
        put(1, 1); put(1, 2); literal(256);
        if (held) put(0, 8 - held);
        if (kind === 'gzip') for (const value of [sum, total])
          for (let shift = 0; shift < 32; shift += 8) bytes.push(value >>> shift & 255);
        else if (kind === 'deflate') for (let shift = 24; shift >= 0; shift -= 8) bytes.push(sum >>> shift & 255);
        return sent();
      },
    };
  }

  const pairs = new WeakMap();
  function side(object, name) {
    const pair = pairs.get(object);
    if (!pair) throw new TypeError('Illegal invocation');
    return pair[name];
  }
  class CompressionStream {
    constructor(kind) {
      const packer = deflater(format(kind));
      pairs.set(this, new TransformStream({
        transform(chunk, controller) { chunk = octets(chunk); if (chunk.length) controller.enqueue(packer.add(chunk)); },
        flush(controller) { controller.enqueue(packer.end()); },
      }));
    }
    get readable() { return side(this, 'readable'); }
    get writable() { return side(this, 'writable'); }
  }
  class DecompressionStream {
    constructor(kind) {
      let target, done = false;
      const reader = inflate(format(kind), part => target.enqueue(part));
      const read = (chunk, controller) => {
        target = controller;
        if (done) { if (chunk.length) throw bad(); return; }
        done = reader.next(chunk).done;
      };
      let begun = false;
      pairs.set(this, new TransformStream({
        transform(chunk, controller) {
          chunk = octets(chunk);
          if (!begun) { begun = true; read(undefined, controller); }
          if (chunk.length) read(chunk, controller);
        },
        flush() { if (!done) throw bad(); },
      }));
    }
    get readable() { return side(this, 'readable'); }
    get writable() { return side(this, 'writable'); }
  }
  for (const Type of [CompressionStream, DecompressionStream])
    Object.defineProperty(Type.prototype, Symbol.toStringTag, {value: Type.name, configurable: true});
  return {CompressionStream, DecompressionStream};
})
