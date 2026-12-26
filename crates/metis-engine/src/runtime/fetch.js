((XHR, wasRedirected, isCors, decodedText, restrictOrigin, omitCredentials, string, DOMException, events, adapters) => {
  'use strict';
  const requests = new WeakMap(), responses = new WeakMap(), headers = new WeakMap();
  const PromiseType = Promise, parse = JSON.parse, stringify = JSON.stringify;
  const Bytes = Uint8Array;
  const typedArray = Object.getPrototypeOf(Bytes.prototype);
  const byteBuffer = Object.getOwnPropertyDescriptor(typedArray,'buffer').get;
  const byteLength = Object.getOwnPropertyDescriptor(typedArray,'length').get;
  const typedByteOffset = Object.getOwnPropertyDescriptor(typedArray,'byteOffset').get;
  const typedByteLength = Object.getOwnPropertyDescriptor(typedArray,'byteLength').get;
  const typedArrayName = Object.getOwnPropertyDescriptor(typedArray,Symbol.toStringTag).get;
  const viewBuffer = Object.getOwnPropertyDescriptor(DataView.prototype,'buffer').get;
  const viewOffset = Object.getOwnPropertyDescriptor(DataView.prototype,'byteOffset').get;
  const viewLength = Object.getOwnPropertyDescriptor(DataView.prototype,'byteLength').get;
  const bufferLength = Object.getOwnPropertyDescriptor(ArrayBuffer.prototype,'byteLength').get;
  const isView = ArrayBuffer.isView;
  const setBytes = typedArray.set;
  const fromCodePoint = String.fromCodePoint, fromCharCode = String.fromCharCode, sliceBytes = typedArray.subarray, min = Math.min;
  const codePointAt = String.prototype.codePointAt;
  const replace = String.prototype.replace;
  const apply = Reflect.apply;
  const {Event, EventTarget, dispatchTrusted} = events;
  const SetType=Set, addStep=Set.prototype.add, removeStep=Set.prototype.delete;
  const eachStep=Set.prototype.forEach, clearSteps=Set.prototype.clear;
  const setSize=Object.getOwnPropertyDescriptor(Set.prototype,'size').get;
  const signalStates = new WeakMap(), controllers = new WeakMap();
  const signalToken = Object.freeze({});
  // The page may replace what XMLHttpRequest offers it. A browser's fetch does not go
  // through that, so the originals are taken before any script of the page runs.
  const member = name => {
    for (let proto = XHR.prototype; proto; proto = Object.getPrototypeOf(proto)) {
      const found = Object.getOwnPropertyDescriptor(proto, name);
      if (found) return found;
    }
  };
  const abortRequest = member('abort').value, sendRequest = member('send').value;
  const addHeader = member('setRequestHeader').value, allHeaders = member('getAllResponseHeaders').value;
  const setters = {}, getters = {};
  for (const name of ['withCredentials', 'responseType', 'onload', 'onerror', 'ontimeout', 'onabort']) setters[name] = member(name).set;
  for (const name of ['status', 'statusText', 'response', 'responseURL']) getters[name] = member(name).get;
  class AbortSignal extends EventTarget {
    constructor(token) {
      super();
      if (token!==signalToken) throw new TypeError('Illegal constructor');
      signalStates.set(this,{aborted:false,reason:undefined,steps:new SetType()});
    }
    get aborted() { return checked(signalStates,this).aborted; }
    get reason() { return checked(signalStates,this).reason; }
    throwIfAborted() {
      const state=checked(signalStates,this);
      if(state.aborted)throw state.reason;
    }
    static abort(reason) {
      const signal=new AbortSignal(signalToken);
      abortSignal(signal,reason);
      return signal;
    }
    static timeout(milliseconds) {
      const delay=Math.trunc(+milliseconds);
      if(!Number.isFinite(delay) || delay<0 || delay>0xffffffff)
        throw new TypeError('Unsupported timeout');
      const signal=new AbortSignal(signalToken);
      adapters.timeout(()=>abortSignal(signal,new DOMException('The operation timed out','TimeoutError')),delay);
      return signal;
    }
    static any(signals) {
      // Validate the complete sequence before installing any abort steps.
      const sources=new SetType();
      let count=0;
      for(const input of signals) {
        if(++count>128)throw new RangeError('Signal count limit');
        apply(addStep,sources,[checked(signalStates,input)]);
      }
      const result=new AbortSignal(signalToken);
      let first;
      apply(eachStep,sources,[state=>{
        if(state.aborted && !first)first=state;
        if(apply(setSize,state.steps,[])>=256)throw new RangeError('Signal dependency limit');
      }]);
      if(first) {
        abortSignal(result,first.reason);
        return result;
      }
      // Internal abort steps ignore synthetic abort events. Unlink losing
      // sources immediately, including when inputs contain duplicates.
      const links=new SetType();
      apply(eachStep,sources,[state=>{
        const forward=()=>{
          apply(eachStep,links,[unlink=>unlink()]);
          apply(clearSteps,links,[]);
          abortSignal(result,state.reason);
        };
        apply(addStep,state.steps,[forward]);
        apply(addStep,links,[()=>apply(removeStep,state.steps,[forward])]);
      }]);
      return result;
    }
  }
  function abortSignal(signal,reason) {
    const state=checked(signalStates,signal);
    if(state.aborted)return;
    state.aborted=true;
    state.reason=reason===undefined ? new DOMException('The operation was aborted','AbortError') : reason;
    apply(eachStep,state.steps,[step=>step()]);
    apply(clearSteps,state.steps,[]);
    dispatchTrusted(signal,new Event('abort'));
  }
  class AbortController {
    constructor() { controllers.set(this,new AbortSignal(signalToken)); }
    get signal() { return checked(controllers,this); }
    abort(reason) { abortSignal(checked(controllers,this),reason); }
  }
  events.defineHandlers(AbortSignal.prototype,['abort']);
  function decodeUtf8Chunk(bytes, stripBOM, fatal, streaming) {
    let text = '', index = 0;
    if (stripBOM && bytes[0]===0xef && bytes[1]===0xbb && bytes[2]===0xbf) index=3;
    const size = apply(byteLength,bytes,[]);
    sequence: while (index<size) {
      const start=index;
      const first=bytes[index++];
      if (first<0x80) {
        // Whole runs of plain text at once, not one call per character.
        const limit=min(size,start+4096);
        while(index<limit && bytes[index]<0x80)index++;
        text+=index===start+1 ? fromCodePoint(first) : apply(fromCharCode,null,apply(sliceBytes,bytes,[start,index]));
        continue;
      }
      let count=0, code=0, low=0x80, high=0xbf;
      if (first>=0xc2 && first<=0xdf) { count=1; code=first&31; }
      else if (first>=0xe0 && first<=0xef) {
        count=2; code=first&15;
        if (first===0xe0) low=0xa0;
        if (first===0xed) high=0x9f;
      } else if (first>=0xf0 && first<=0xf4) {
        count=3; code=first&7;
        if (first===0xf0) low=0x90;
        if (first===0xf4) high=0x8f;
      }
      if (!count) {
        if(fatal)throw new TypeError('Invalid UTF-8');
        text+='\uFFFD';continue;
      }
      while (count) {
        const next=bytes[index];
        if(next===undefined && streaming){index=start;break sequence;}
        if (next===undefined || next<low || next>high) break;
        code=(code<<6)|(next&63);
        index++; count--; low=0x80; high=0xbf;
      }
      if(count && fatal)throw new TypeError('Invalid UTF-8');
      text+=count?'\uFFFD':fromCodePoint(code);
    }
    return {text,consumed:index};
  }
  function decodeUtf8(buffer, stripBOM=true) {
    return decodeUtf8Chunk(new Bytes(buffer),stripBOM,false,false).text;
  }
  const decodedTexts=new WeakMap();
  function textBody(value) {
    return typeof value==='string' ? value : (value && decodedTexts.get(value)) ?? decodeUtf8(value);
  }
  function utf8Width(code) {
    return code<=0x7f ? 1 : code<=0x7ff ? 2 : code<=0xffff ? 3 : 4;
  }
  function writeUtf8(value,destination) {
    const capacity=apply(byteLength,destination,[]);
    let read=0,written=0;
    while(read<value.length) {
      const code=apply(codePointAt,value,[read]), width=utf8Width(code);
      if(written+width>capacity)break;
      if(width===1)destination[written++]=code;
      else {
        const prefix=width===2 ? 0xc0 : width===3 ? 0xe0 : 0xf0;
        destination[written++]=prefix|(code>>((width-1)*6));
        for(let shift=(width-2)*6;shift>=0;shift-=6)destination[written++]=0x80|((code>>shift)&0x3f);
      }
      read+=code>0xffff ? 2 : 1;
    }
    return {read,written};
  }
  function arrayBody(value) {
    if (typeof value!=='string') {
      const source=new Bytes(value), copy=new Bytes(apply(byteLength,source,[]));
      apply(setBytes,copy,[source]);
      return apply(byteBuffer,copy,[]);
    }
    let size=0;
    for(let index=0;index<value.length;) {
      const code=apply(codePointAt,value,[index]);
      size+=utf8Width(code);
      index+=code>0xffff ? 2 : 1;
    }
    const bytes=new Bytes(size);
    writeUtf8(value,bytes);
    return apply(byteBuffer,bytes,[]);
  }
  const encoders=new WeakMap(), decoders=new WeakMap();
  const emptyBytes=new Bytes();
  function encoderInput(value) {
    return apply(replace,string(value),[/[\uD800-\uDFFF]/gu,'\uFFFD']);
  }
  class TextEncoder {
    constructor(){encoders.set(this,true);}
    get encoding(){checked(encoders,this);return 'utf-8';}
    encode(value=''){checked(encoders,this);return new Bytes(arrayBody(encoderInput(value)));}
    encodeInto(value,destination){
      checked(encoders,this);
      if(arguments.length<2)throw new TypeError('encodeInto requires source and destination');
      const source=encoderInput(value);
      if(apply(typedArrayName,destination,[])!=='Uint8Array')
        throw new TypeError('encodeInto requires a Uint8Array destination');
      return writeUtf8(source,destination);
    }
  }
  function viewBytes(input) {
    if(input===undefined)return emptyBytes;
    if(isView(input)){
      let buffer;
      try { buffer=apply(byteBuffer,input,[]); }
      catch (_) { return new Bytes(apply(viewBuffer,input,[]),apply(viewOffset,input,[]),apply(viewLength,input,[])); }
      return new Bytes(buffer,apply(typedByteOffset,input,[]),apply(typedByteLength,input,[]));
    }
    apply(bufferLength,input,[]);
    return new Bytes(input);
  }
  function bodyBytes(value) {
    if(value===null || typeof value!=='object')return null;
    if(!isView(value)) {
      try { apply(bufferLength,value,[]); } catch { return null; }
    }
    return viewBytes(value);
  }
  class TextDecoder {
    constructor(label='utf-8',options={}){
      label=string(label).replace(/^[\t\n\f\r ]+|[\t\n\f\r ]+$/g,'').toLowerCase();
      if(!['utf-8','utf8','unicode-1-1-utf-8','unicode11utf8','unicode20utf8','x-unicode20utf8'].includes(label))
        throw new RangeError('Unsupported text encoding');
      decoders.set(this,{fatal:!!options?.fatal,ignoreBOM:!!options?.ignoreBOM,atStart:true,tail:emptyBytes});
    }
    get encoding(){checked(decoders,this);return 'utf-8';}
    get fatal(){return checked(decoders,this).fatal;}
    get ignoreBOM(){return checked(decoders,this).ignoreBOM;}
    decode(input,options={}){
      const state=checked(decoders,this), stream=!!options?.stream;
      let bytes=viewBytes(input);
      const tailSize=apply(byteLength,state.tail,[]);
      if(tailSize){
        const joined=new Bytes(tailSize+apply(byteLength,bytes,[]));
        apply(setBytes,joined,[state.tail]);apply(setBytes,joined,[bytes,tailSize]);bytes=joined;
      }
      let decoded;
      try {
        decoded=decodeUtf8Chunk(bytes,state.atStart && !state.ignoreBOM,state.fatal,stream);
      } catch(error) {
        state.atStart=true;state.tail=emptyBytes;
        throw error;
      }
      const {text,consumed}=decoded;
      const remaining=stream ? apply(byteLength,bytes,[])-consumed : 0;
      state.tail=remaining ? new Bytes(remaining) : emptyBytes;
      for(let index=0;index<remaining;index++)state.tail[index]=bytes[consumed+index];
      state.atStart=!stream || (state.atStart && consumed===0);
      return text;
    }
  }
  function checked(map, receiver) {
    const value = map.get(receiver);
    if (!value) throw new TypeError('Illegal invocation');
    return value;
  }
  function headerName(value) {
    const name = string(value).toLowerCase();
    if (!/^[!#$%&'*+.^_`|~0-9a-z-]+$/.test(name) || name.length > 64)
      throw new TypeError('Invalid header name');
    return name;
  }
  function headerValue(value) {
    const text = string(value).replace(/^[\t ]+|[\t ]+$/g,'');
    if (/[^\t\x20-\x7e]/.test(text) || text.length > 2048)
      throw new TypeError('Invalid header value');
    return text;
  }
  function writeHeader(receiver,key,value,append) {
    const state = checked(headers,receiver);
    if (state.immutable) throw new TypeError('Response headers are immutable');
    const name = headerName(key), text = headerValue(value), previous = state.values.get(name);
    if (previous === undefined && state.values.size >= 32) throw new RangeError('Header count limit');
    const combined = append && previous !== undefined ? previous + ', ' + text : text;
    if (combined.length > 2048) throw new RangeError('Header value limit');
    state.values.set(name,combined);
  }
  class Headers {
    constructor(init) {
      headers.set(this,{values:new Map(),immutable:false});
      if (init === undefined) return;
      if (init === null || typeof init !== 'object') throw new TypeError('Invalid headers');
      if (headers.has(init)) {
        for (const [name,value] of headers.get(init).values) writeHeader(this,name,value,true);
      } else if (typeof init[Symbol.iterator] === 'function') {
        for (const pair of init) {
          if (!Array.isArray(pair) || pair.length !== 2) throw new TypeError('Invalid header pair');
          writeHeader(this,pair[0],pair[1],true);
        }
      } else {
        for (const name of Object.keys(init)) writeHeader(this,name,init[name],true);
      }
    }
    append(name,value) { writeHeader(this,name,value,true); }
    set(name,value) { writeHeader(this,name,value,false); }
    get(name) { return checked(headers,this).values.get(headerName(name)) ?? null; }
    has(name) { return checked(headers,this).values.has(headerName(name)); }
    delete(name) {
      const state=checked(headers,this);
      if (state.immutable) throw new TypeError('Response headers are immutable');
      state.values.delete(headerName(name));
    }
    entries() { return [...checked(headers,this).values].sort(([a],[b])=>a<b?-1:a===b?0:1).values(); }
    *keys() { for (const [name] of this.entries()) yield name; }
    *values() { for (const [,value] of this.entries()) yield value; }
    [Symbol.iterator]() { return this.entries(); }
    forEach(callback,thisArg) {
      if (typeof callback !== 'function') throw new TypeError('Expected a callback');
      for (const [name,value] of this.entries()) Reflect.apply(callback,thisArg,[value,name,this]);
    }
  }
  function bodyText(value) {
    if (value === undefined || value === null) return null;
    if (typeof value !== 'string') {
      const bytes=bodyBytes(value);
      if(!bytes)throw new TypeError('Unsupported body');
      if(apply(byteLength,bytes,[])>65536)throw new RangeError('Body limit');
      return arrayBody(bytes);
    }
    return apply(replace,value,[/[\uD800-\uDFFF]/gu,'\uFFFD']);
  }
  // The broker delivers a complete, bounded body, which a stream hands out as one chunk. A
  // body given as a stream is read to its end when asked for as a whole.
  const streams=adapters.streams({TextEncoder,TextDecoder}),{ReadableStream}=streams.classes;
  const STREAM_LIMIT=8388608;
  function used(state) { return state.used || !!state.external && streams.disturbed(state.stream); }
  function unavailable(state) { return used(state) || !!state.stream && streams.locked(state.stream); }
  function bodyStream(state) {
    if(state.body===null)return null;
    state.stream??=new ReadableStream({
      pull(controller) {
        if(!state.used) {
          state.used=true;
          const value=new Bytes(arrayBody(state.body));
          if(apply(byteLength,value,[]))controller.enqueue(value);
        }
        controller.close();
      },
      cancel() { state.used=true; },
    },{highWaterMark:0});
    return state.stream;
  }
  async function drain(stream) {
    const reader=stream.getReader(),chunks=[];
    let size=0;
    for(;;) {
      const {value,done}=await reader.read();
      if(done)break;
      if(typeof value==='string' || !bodyBytes(value))throw new TypeError('Body chunks must be bytes');
      const bytes=viewBytes(value);size+=apply(byteLength,bytes,[]);
      if(size>STREAM_LIMIT || chunks.length>=65536)throw new RangeError('Body limit');
      chunks.push(bytes);
    }
    const whole=new Bytes(size);let offset=0;
    for(const chunk of chunks){apply(setBytes,whole,[chunk,offset]);offset+=apply(byteLength,chunk,[]);}
    return apply(byteBuffer,whole,[]);
  }
  // A second reader of the same body: a copy of the record, or the other half of its stream.
  function copied(state) {
    if(!state.external)return {...state,stream:undefined};
    const [mine,theirs]=state.stream.tee();
    state.stream=mine;
    return {...state,stream:theirs};
  }
  function consume(state, convert) {
    if (unavailable(state)) return PromiseType.reject(new TypeError('Body locked or consumed'));
    if (state.external) return drain(state.stream).then(convert);
    if (state.body !== null) state.used = true;
    return PromiseType.resolve(state.body ?? '').then(convert);
  }
  function consumeBlob(state) {
    const type=checked(headers,state.headers).values.get('content-type') ?? '';
    return consume(state,value=>adapters.blob(arrayBody(value),type));
  }
  async function formData(state) {
    const type=checked(headers,state.headers).values.get('content-type') ?? '';
    const text=await consume(state,textBody);
    if(!/^application\/x-www-form-urlencoded/i.test(type))throw new TypeError('Unsupported form encoding');
    return adapters.formData(text);
  }
  const formType='application/x-www-form-urlencoded;charset=UTF-8';
  // What `no-cors` may say about itself: no more than a form could.
  const plain = (name,value) => value.length<=128 && (name==='accept' || name==='accept-language' || name==='content-language' ||
    name==='content-type' && /^(?:application\/x-www-form-urlencoded|multipart\/form-data|text\/plain)\s*(?:;|$)/i.test(value));
  class Request {
    constructor(input, init = {}) {
      if (!arguments.length) throw new TypeError('Request requires an input');
      init = init ?? {};
      const source = requests.get(input);
      const address = source ? source.address : adapters.requestURL(string(input));
      const url = address.url;
      const method = string(init.method ?? source?.method ?? 'GET').toUpperCase();
      if (!['GET','HEAD','POST','PUT','PATCH','DELETE'].includes(method) || url.length > (method === 'GET' && /^data:/i.test(url) ? 65536 : 8192)) throw new TypeError('Unsupported request');
      const mode = init.mode ?? source?.mode ?? 'cors';
      const credentials = init.credentials ?? source?.credentials ?? 'same-origin';
      const redirect = init.redirect ?? source?.redirect ?? 'follow';
      if (!['cors','same-origin','no-cors'].includes(mode) || !['same-origin','omit','include'].includes(credentials) ||
          !['follow','error','manual'].includes(redirect) || mode==='no-cors' && !['GET','HEAD','POST'].includes(method))
        throw new TypeError('Unsupported request options');
      const cache = init.cache ?? source?.cache ?? 'default';
      if (!['default','no-store','reload','no-cache','force-cache','only-if-cached'].includes(cache) || cache==='only-if-cached' && mode!=='same-origin')
        throw new TypeError('Invalid cache mode');
      const signal=init.signal===null ? new AbortSignal(signalToken)
        : init.signal ?? source?.signal ?? new AbortSignal(signalToken);
      checked(signalStates,signal);
      const supplied = init.body;
      const encoded = adapters.encodedBody(supplied);
      const body = encoded ?? bodyText(supplied ?? source?.body);
      if (body !== null && (method === 'GET' || method === 'HEAD' || (source && supplied == null && unavailable(source))))
        throw new TypeError('Invalid request body');
      const list = new Headers(init.headers ?? source?.headers);
      if (typeof body==='string' && !list.has('content-type')) list.set('content-type',encoded===null?'text/plain;charset=UTF-8':formType);
      if (source?.body !== null && source && supplied == null) source.used = true;
      if (mode === 'no-cors') for (const [name,value] of [...checked(headers,list).values]) if (!plain(name,value)) list.delete(name);
      const details = {cache,integrity:string(init.integrity ?? source?.integrity ?? ''),keepalive:!!(init.keepalive ?? source?.keepalive),
        referrerPolicy:string(init.referrerPolicy ?? source?.referrerPolicy ?? '')};
      requests.set(this,{address,url,method,body,headers:list,mode,credentials,redirect,signal,...details,used:false});
    }
    get url() { return checked(requests,this).url; }
    get method() { return checked(requests,this).method; }
    get headers() { return checked(requests,this).headers; }
    get mode() { return checked(requests,this).mode; }
    get credentials() { return checked(requests,this).credentials; }
    get redirect() { return checked(requests,this).redirect; }
    get signal() { return checked(requests,this).signal; }
    get cache() { return checked(requests,this).cache; }
    get integrity() { return checked(requests,this).integrity; }
    get keepalive() { return checked(requests,this).keepalive; }
    get referrer() { checked(requests,this); return 'about:client'; }
    get referrerPolicy() { return checked(requests,this).referrerPolicy; }
    get destination() { checked(requests,this); return ''; }
    get duplex() { checked(requests,this); return 'half'; }
    get body() { return bodyStream(checked(requests,this)); }
    get bodyUsed() { return used(checked(requests,this)); }
    text() { return consume(checked(requests,this),textBody); }
    arrayBuffer() { return consume(checked(requests,this),arrayBody); }
    bytes() { return consume(checked(requests,this),value=>new Bytes(arrayBody(value))); }
    blob() { return consumeBlob(checked(requests,this)); }
    formData() { return formData(checked(requests,this)); }
    json() { return consume(checked(requests,this),value=>parse(textBody(value))); }
    clone() {
      const state=checked(requests,this);
      if (unavailable(state)) throw new TypeError('Body locked or consumed');
      const result=Object.create(Request.prototype);
      requests.set(result,{...copied(state),headers:new Headers(state.headers)});
      return result;
    }
  }
  class Response {
    constructor(body = null, init = {}) {
      const status=+(init.status ?? 200), statusText=string(init.statusText ?? '');
      const external=streams.is(body)?body:undefined;
      if(external && (streams.locked(external) || streams.disturbed(external)))throw new TypeError('Body locked or consumed');
      const blob=external?null:adapters.blobBody(body);
      const encoded=external || blob?null:adapters.encodedBody(body);
      body=external?emptyBytes:blob?blob.bytes:encoded ?? bodyText(body);
      if (!Number.isInteger(status) || status<200 || status>599 || /[\r\n]/.test(statusText)
        || (body !== null && [204,205,304].includes(status))) throw new TypeError('Invalid response');
      const list=new Headers(init.headers);
      if (typeof body==='string' && !list.has('content-type')) list.set('content-type',encoded===null?'text/plain;charset=UTF-8':formType);
      if (blob?.type && !list.has('content-type')) list.set('content-type',blob.type);
      responses.set(this,{status,statusText,body,headers:list,url:'',type:'default',redirected:false,used:false,external:!!external,stream:external});
    }
    static error() {
      const result=Object.create(Response.prototype),list=new Headers();
      headers.get(list).immutable=true;
      responses.set(result,{status:0,statusText:'',body:null,headers:list,url:'',type:'error',redirected:false,used:false});
      return result;
    }
    static redirect(url,status=302) {
      status=+status;
      if(![301,302,303,307,308].includes(status))throw new RangeError('Invalid redirect status');
      return new Response(null,{status,headers:{location:adapters.requestURL(string(url)).url}});
    }
    static json(data,init={}) {
      const body=stringify(data);
      if(body===undefined)throw new TypeError('Value cannot be serialized as JSON');
      const list=new Headers(init?.headers);
      if(!list.has('content-type'))list.set('content-type','application/json');
      return new Response(body,{headers:list,status:init?.status,statusText:init?.statusText});
    }
    get status() { return checked(responses,this).status; }
    get statusText() { return checked(responses,this).statusText; }
    get ok() { const {status}=checked(responses,this); return status>=200 && status<=299; }
    get headers() { return checked(responses,this).headers; }
    get url() { return checked(responses,this).url; }
    get type() { return checked(responses,this).type; }
    get redirected() { return checked(responses,this).redirected; }
    get body() { return bodyStream(checked(responses,this)); }
    get bodyUsed() { return used(checked(responses,this)); }
    text() { return consume(checked(responses,this),textBody); }
    json() { return consume(checked(responses,this),value=>parse(textBody(value))); }
    arrayBuffer() { return consume(checked(responses,this),arrayBody); }
    bytes() { return consume(checked(responses,this),value=>new Bytes(arrayBody(value))); }
    blob() { return consumeBlob(checked(responses,this)); }
    formData() { return formData(checked(responses,this)); }
    clone() {
      const state=checked(responses,this);
      if (unavailable(state)) throw new TypeError('Body locked or consumed');
      const result=Object.create(Response.prototype), list=new Headers(state.headers);
      headers.get(list).immutable=headers.get(state.headers).immutable;
      responses.set(result,{...copied(state),headers:list});
      return result;
    }
  }
  const appendHeader = Headers.prototype.append;
  function fetch(input,init) {
    return new PromiseType((resolve,reject)=>{
      if (!arguments.length) throw new TypeError('fetch requires an input');
      const request=new Request(input,init), state=checked(requests,request), xhr=new XHR();
      const signal=checked(signalStates,state.signal);
      if(signal.aborted){reject(signal.reason);return;}
      if(/^blob:/i.test(state.url)){
        const blob=state.method==='GET'?adapters.blobAt(state.url):null;
        if(blob)resolve(new Response(blob));else reject(new TypeError('Network request failed'));
        return;
      }
      adapters.open(xhr,state.method,state.address);
      if(state.mode==='same-origin')restrictOrigin(xhr);
      if(state.mode==='no-cors' || state.redirect!=='follow')adapters.unread(xhr,state.mode==='no-cors',state.redirect);
      if(state.credentials==='omit')omitCredentials(xhr);
      const set=(name,value)=>apply(setters[name],xhr,[value]), read=name=>apply(getters[name],xhr,[]);
      if(state.credentials==='include')set('withCredentials',true);
      set('responseType','arraybuffer');
      for (const [name,value] of headers.get(state.headers).values) apply(addHeader,xhr,[name,value]);
      set('onload',()=>{
        cleanup();
        try {
          const list=new Headers();
          for (const line of apply(allHeaders,xhr,[]).split('\r\n')) {
            const index=line.indexOf(':');
            if (index>0) apply(appendHeader,list,[line.slice(0,index),line.slice(index+1)]);
          }
          headers.get(list).immutable=true;
          const result=Object.create(Response.prototype);
          if (adapters.isOpaque(xhr)) {
            responses.set(result,{status:0,statusText:'',body:null,headers:list,url:'',type:state.redirect==='manual' ? 'opaqueredirect' : 'opaque',redirected:false,used:false});
            resolve(result);
            return;
          }
          const status=read('status');
          const body=state.method==='HEAD'||[204,205,304].includes(status) ? null : read('response');
          const decoded=body===null ? null : decodedText(xhr);
          if(decoded!==null)decodedTexts.set(body,decoded);
          responses.set(result,{status,statusText:read('statusText'),body,headers:list,url:read('responseURL'),type:isCors(xhr)?'cors':'basic',redirected:wasRedirected(xhr),used:false});
          resolve(result);
        } catch(error) { reject(error); }
      });
      const cancel=()=>{cleanup();reject(signal.reason);apply(abortRequest,xhr,[]);};
      const cleanup=()=>apply(removeStep,signal.steps,[cancel]);
      const failed=()=>{cleanup();reject(new TypeError('Network request failed'));};
      set('onerror',failed);set('ontimeout',failed);set('onabort',failed);
      if(signal.aborted){reject(signal.reason);return;}
      apply(addStep,signal.steps,[cancel]);
      // Whatever keeps a request from being made is a TypeError to the one who asked.
      try { apply(sendRequest,xhr,[state.body]); }
      catch(error) { cleanup(); reject(error instanceof DOMException ? new TypeError(error.message) : error); }
    });
  }
  for (const Type of [Headers,Request,Response,AbortSignal,AbortController,TextEncoder,TextDecoder])
    Object.defineProperty(Type.prototype,Symbol.toStringTag,{value:Type.name,configurable:true});
  return {globals:{fetch,Headers,Request,Response,AbortSignal,AbortController,TextEncoder,TextDecoder,...streams.classes},
    bodyBytes,decodeUtf8,encodeUtf8:value=>new Bytes(arrayBody(encoderInput(value)))};
})
