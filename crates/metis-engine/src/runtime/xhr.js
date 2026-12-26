((DOMException, events, adapters) => {
  'use strict';
  const {Event, EventTarget, dispatchTrusted} = events;
  const states = new WeakMap(), queue = [], active = new Map();
  const apply = Reflect.apply, define = Object.defineProperty;
  const weakGet = WeakMap.prototype.get, weakSet = WeakMap.prototype.set;
  const get = Map.prototype.get, set = Map.prototype.set, remove = Map.prototype.delete;
  const size = Object.getOwnPropertyDescriptor(Map.prototype,'size').get;
  const parse = JSON.parse, keys = Object.keys, create = Object.create;
  const replace = String.prototype.replace;
  const Bytes = Uint8Array;
  const bigint = BigInt, own = Object.hasOwn;
  const reserved = create(null);
  for (const name of ('accept-charset accept-encoding access-control-request-headers access-control-request-method access-control-request-private-network ' +
    'connection content-length cookie cookie2 date dnt expect host keep-alive origin referer set-cookie te trailer transfer-encoding upgrade user-agent via ' +
    'x-http-method x-http-method-override x-method-override').split(' ')) reserved[name] = true;
  const alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  const lengthOf=Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Bytes.prototype),'length').get;
  function encodeBytes(bytes) {
    const length=apply(lengthOf,bytes,[]);
    if(length>65536)fail('Request body limit','QuotaExceededError');
    let text='';
    for(let i=0;i<length;i+=3) {
      const word=(bytes[i]<<16)|((bytes[i+1]??0)<<8)|(bytes[i+2]??0);
      text+=alphabet[word>>>18]+alphabet[word>>>12 & 63]
           +(i+1<length?alphabet[word>>>6 & 63]:'=')+(i+2<length?alphabet[word & 63]:'=');
    }
    return text;
  }
  const string = adapters.string;
  const usv = value => apply(replace,string(value),[/[\uD800-\uDFFF]/gu,'\uFFFD']);
  let sequence = 0, interactive = false;
  function data(xhr) {
    const state = apply(weakGet,states,[xhr]);
    if (!state) throw new TypeError('Illegal XMLHttpRequest invocation');
    return state;
  }
  function fail(message,name) { throw new DOMException(message,name); }
  function fire(xhr,type,loaded=0) { dispatchTrusted(xhr,type==='readystatechange'?new Event(type):adapters.progress(type,loaded)); }
  // What went up is known once an answer came. Only a request with a body tells its `upload`.
  const uploads = new WeakMap();
  class XMLHttpRequestEventTarget extends EventTarget {
    constructor() {
      if (new.target === XMLHttpRequestEventTarget) throw new TypeError('Illegal constructor');
      super();
    }
  }
  define(XMLHttpRequestEventTarget.prototype,Symbol.toStringTag,{value:'XMLHttpRequestEventTarget',configurable:true});
  class XMLHttpRequestUpload extends XMLHttpRequestEventTarget {}
  events.defineHandlers(XMLHttpRequestEventTarget.prototype,['loadstart','progress','load','error','abort','timeout','loadend']);
  define(XMLHttpRequestUpload.prototype,Symbol.toStringTag,{value:'XMLHttpRequestUpload',configurable:true});
  function sent(state,types) {
    const upload = apply(weakGet,uploads,[state]);
    if (!upload || !state.sending) return;
    for (let i = 0; i < types.length; i++) dispatchTrusted(upload,adapters.progress(types[i],types[i] === 'loadstart' ? 0 : state.sending,state.sending));
  }
  const binary = type => type === 'arraybuffer' || type === 'blob';
  function invalidate(state) {
    if (state.id) apply(remove,active,[state.id]);
    state.id = 0;
  }
  function clear(state) {
    state.status = 0; state.statusText = ''; state.url = ''; state.redirected = false; state.cors = false;
    state.text = ''; state.response = null; state.decoded = null; state.xml = undefined; state.headers = create(null);
  }
  function openCaptured(xhr,method,address) {
    const state=data(xhr);
    invalidate(state);clear(state);
    const changed=state.ready!==1;
    state.ready=1;state.method=method;state.address=address;state.requestHeaders=create(null);
    if(changed)fire(xhr,'readystatechange');
  }
  class XMLHttpRequest extends XMLHttpRequestEventTarget {
    constructor() {
      super();
      const state = {ready:0,id:0,type:'',timeout:0,credentials:false,sending:0};
      clear(state);
      apply(weakSet,states,[this,state]);
    }
    get readyState() { return data(this).ready; }
    get status() { return data(this).status; }
    get upload() {
      const state = data(this);
      let upload = apply(weakGet,uploads,[state]);
      if (!upload) { upload = new XMLHttpRequestUpload();apply(weakSet,uploads,[state,upload]); }
      return upload;
    }
    get responseXML() {
      const state = data(this);
      if (state.type !== '') fail('Response is not a document','InvalidStateError');
      return state.ready === 4 && /^(?:text|application)\/(?:[\w.-]+\+)?xml\b/i.test(state.headers['content-type'] ?? '') ? state.xml ??= adapters.parseXML(state.text) : null;
    }
    overrideMimeType(type) {
      const state = data(this);
      if (!arguments.length) throw new TypeError('overrideMimeType requires a type');
      if (state.ready >= 3) fail('Response already loading','InvalidStateError');
      state.mime = string(type);
    }
    get statusText() { return data(this).statusText; }
    get responseURL() { return data(this).url; }
    get responseType() { return data(this).type; }
    set responseType(type) {
      const state = data(this);
      if (state.ready >= 3) fail('Response already loading','InvalidStateError');
      type = string(type);
      if (state.id && binary(type) !== binary(state.type))
        fail('Request already committed to a body format','InvalidStateError');
      if (type === '' || type === 'text' || type === 'json' || binary(type)) state.type = type;
      else fail('Unsupported response type','NotSupportedError');
    }
    get responseText() {
      const state = data(this);
      if (state.type !== '' && state.type !== 'text') fail('Response is not text','InvalidStateError');
      return state.text;
    }
    get response() {
      const state = data(this);
      return state.type === '' || state.type === 'text' ? state.text : state.response;
    }
    get timeout() { return data(this).timeout; }
    set timeout(value) { data(this).timeout = +value >>> 0; }
    get withCredentials() { return data(this).credentials; }
    set withCredentials(value) {
      const state = data(this);
      if (state.id || state.ready > 1) fail('Request already started','InvalidStateError');
      state.credentials = !!value;
    }
    open(method,url,async=true,user=null,password=null) {
      data(this);
      if (arguments.length < 2) throw new TypeError('open requires method and URL');
      method = string(method).toUpperCase(); url = usv(url);
      if (!/^[!#$%&'*+.^_`|~0-9A-Z-]+$/.test(method)) fail('Invalid HTTP method','SyntaxError');
      if (method === 'CONNECT' || method === 'TRACE' || method === 'TRACK')
        fail('Forbidden HTTP method','SecurityError');
      if (!async || user !== null || password !== null || !['GET','HEAD','POST','PUT','PATCH','DELETE'].includes(method))
        fail('Unsupported XMLHttpRequest configuration','NotSupportedError');
      let address;
      try { address=adapters.requestURL(url); }
      catch { fail('Invalid request URL','SyntaxError'); }
      if (address.url.length > (method === 'GET' && /^data:/i.test(address.url) ? 65536 : 8192)) fail('Request URL limit','QuotaExceededError');
      openCaptured(this,method,address);
    }
    setRequestHeader(name,value) {
      const state = data(this);
      if (arguments.length < 2) throw new TypeError('setRequestHeader requires a name and value');
      if (state.ready !== 1 || state.id) fail('Request is not open','InvalidStateError');
      name = string(name).toLowerCase(); value = string(value).trim();
      if (!/^[!#$%&'*+.^_`|~0-9a-z-]+$/.test(name) || /[^\x20-\x7e\t]/.test(value))
        fail('Invalid request header','SyntaxError');
      if (name === 'range') {
        const range = /^bytes=([0-9]{1,20})-([0-9]{0,20})$/.exec(value);
        const first=range ? bigint(range[1]) : 0n;
        const last=range?.[2] ? bigint(range[2]) : first;
        if (state.method !== 'GET' || !range || state.requestHeaders.range !== undefined ||
            last<first || last>18446744073709551615n)
          fail('Invalid or unsupported byte range','SyntaxError');
      }
      if(name==='content-encoding' && ((state.method==='GET'||state.method==='HEAD') || !/^gzip$/i.test(value) ||
          state.requestHeaders[name]!==undefined))fail('Unsupported request encoding','NotSupportedError');
      // Headers that belong to the browser are left out without a word, as the standard says.
      if (own(reserved,name) || name.startsWith('proxy-') || name.startsWith('sec-')) return;
      const combined = state.requestHeaders[name] === undefined ? value : state.requestHeaders[name] + ', ' + value;
      if (name.length > 64 || combined.length > 2048 || (state.requestHeaders[name] === undefined && keys(state.requestHeaders).length >= 16))
        fail('Request header limit','QuotaExceededError');
      state.requestHeaders[name] = combined;
    }
    getResponseHeader(name) {
      const state = data(this);
      if (!arguments.length) throw new TypeError('Header name is required');
      return state.headers[string(name).toLowerCase()] ?? null;
    }
    getAllResponseHeaders() {
      const state = data(this);
      let result = '';
      for (const key of keys(state.headers)) result += key + ': ' + state.headers[key] + '\r\n';
      return result;
    }
    send(body=null) {
      const state = data(this);
      if (state.ready !== 1 || state.id) fail('Request is not open','InvalidStateError');
      if(state.method==='GET'||state.method==='HEAD')body=null;
      const bytes=adapters.bodyBytes(body);
      if(state.requestHeaders['content-encoding']!==undefined && !bytes)
        fail('Request encoding needs a binary body','NotSupportedError');
      if(bytes!==null)body=encodeBytes(bytes);
      else if(body!==null) {
        const encoded=adapters.encodedBody(body);
        body=encoded ?? usv(body);
        if(body.length>32768)fail('Request body limit','QuotaExceededError');
        if(encoded!==null && state.requestHeaders['content-type']===undefined)
          apply(setHeader,this,['Content-Type','application/x-www-form-urlencoded;charset=UTF-8']);
      }
      // A browser queues what a page asks for at once; past this the page is turned away.
      if (apply(size,active,[]) >= 32 || queue.length >= 32 || sequence >= 64)
        fail('Document request limit','QuotaExceededError');
      const id = ++sequence;
      const {target,base,document_url}=state.address;
      state.id = id;
      apply(set,active,[id,this]);
      define(queue,queue.length,{value:{
        id,method:state.method,target,base,document_url,headers:state.requestHeaders,body,body_is_base64:bytes!==null,
        timeout_ms:state.timeout,interactive,binary:binary(state.type),
        allow_cors:!state.sameOrigin && !state.noCors,no_cors:!!state.noCors,redirect:state.redirect ?? 'follow',omit_credentials:state.omitCredentials===true,include_credentials:state.credentials
      },writable:true,configurable:true});
      state.sending = body === null ? 0 : bytes === null ? body.length : apply(lengthOf,bytes,[]);
      fire(this,'loadstart');
      if (state.id === id) sent(state,['loadstart']);
    }
    abort() {
      const state = data(this), sending = state.id !== 0;
      invalidate(state);clear(state);state.ready = sending ? 4 : 0;
      if (sending) {
        fire(this,'readystatechange');
        if (state.ready === 4) sent(state,['abort','loadend']);
        if (state.ready === 4) fire(this,'abort');
        if (state.ready === 4) fire(this,'loadend');
        if (state.ready === 4) state.ready = 0;
      }
    }
  }
  events.defineHandlers(XMLHttpRequest.prototype,['readystatechange']);
  const openRequest=XMLHttpRequest.prototype.open;
  const setHeader=XMLHttpRequest.prototype.setRequestHeader;
  const sendRequest=XMLHttpRequest.prototype.send;
  for (const [name,value] of [['UNSENT',0],['OPENED',1],['HEADERS_RECEIVED',2],['LOADING',3],['DONE',4]]) {
    define(XMLHttpRequest,name,{value,enumerable:true});define(XMLHttpRequest.prototype,name,{value,enumerable:true});
  }
  define(XMLHttpRequest.prototype,Symbol.toStringTag,{value:'XMLHttpRequest',configurable:true});
  function take() {
    while (queue.length) {
      const request = queue[0];
      for (let i = 1; i < queue.length; i++) queue[i-1] = queue[i];
      queue.length--;
      if (apply(get,active,[request.id])) return request;
    }
    return null;
  }
  function complete(result) {
    const xhr = apply(get,active,[result.id]);
    if (!xhr) return;
    const state = data(xhr);
    const answered = result.status || result.opaque, failure = result.timed_out ? 'timeout' : 'error';
    sent(state,answered ? ['progress','load','loadend'] : [failure,'loadend']);
    if (state.id !== result.id) return;
    const loaded = result.bytes ? result.bytes.byteLength : result.text.length;
    if (answered) {
      state.opaque = !!result.opaque;
      state.status = result.status; state.statusText = result.status_text; state.url = result.url; state.redirected = result.redirected;
      state.cors = result.cors;
      for (const key of keys(result.headers)) state.headers[key] = result.headers[key];
      state.ready = 2;fire(xhr,'readystatechange');
      if (state.ready !== 2 || state.id !== result.id) return;
      if (result.text !== '' || result.decoded) {
        state.text = result.text;state.ready = 3;fire(xhr,'readystatechange');
        if (state.ready !== 3 || state.id !== result.id) return;
      }
      if (state.type === 'json') {
        try { state.response = parse(state.text); } catch (_) { state.response = null; }
      } else if (binary(state.type) && result.bytes !== null) {
        state.response = state.type === 'blob' ? adapters.blob(result.bytes,state.mime ?? state.headers['content-type'] ?? '') : result.bytes;
        state.decoded = result.decoded;
      }
      if (loaded) fire(xhr,'progress',loaded);
      if (state.id !== result.id) return;
    }
    invalidate(state);state.ready = 4;fire(xhr,'readystatechange');
    if (state.ready !== 4 || state.id) return;
    fire(xhr,answered ? 'load' : failure,loaded);
    if (state.ready === 4 && !state.id) fire(xhr,'loadend',loaded);
  }
  return {
    XMLHttpRequest,XMLHttpRequestUpload,XMLHttpRequestEventTarget,openCaptured,wasRedirected:request=>data(request).redirected,isCors:request=>data(request).cors,
    // The body as text, decoded outside the page. Only for a caller that never shares the bytes.
    decodedText:request=>data(request).decoded,
    unread:(request,noCors,redirect)=>{const state=data(request);state.noCors=noCors;state.redirect=redirect;},
    isOpaque:request=>data(request).opaque===true,
    restrictOrigin:request=>{data(request).sameOrigin=true;},
    omitCredentials:request=>{data(request).omitCredentials=true;},
    beacon(target,body) {
      const request=new XMLHttpRequest();
      apply(openRequest,request,['POST',target]);
      data(request).sameOrigin=true;
      if(body!==null)apply(setHeader,request,['Content-Type','text/plain;charset=UTF-8']);
      apply(sendRequest,request,[body]);
    },
    reserveRequest:()=>sequence<64 ? ++sequence : null,
    available:()=>Math.max(0,8-apply(size,active,[])),
    take,complete,activate:()=>{interactive=true;},pending:()=>queue.length>0 || apply(size,active,[])>0
  };
})
