((domString, decodeUtf8, collectFormEntries, events, DOMException) => {
  'use strict';
  const states = new WeakMap(), updates = new WeakMap();
  const MAX_PAIRS = 4096, MAX_INPUT = 262144;
  const encode = encodeURIComponent, Bytes = Uint8Array;
  function string(value) {
    const text = domString(value);
    if (text.length > MAX_INPUT) throw new RangeError('Query string limit exceeded');
    return text.replace(/[\uD800-\uDFFF]/gu,'\uFFFD');
  }
  function decode(value) {
    return value.replace(/\+/g,' ').replace(/(?:%[\da-f]{2})+/gi,encoded=>{
      const bytes = new Bytes(encoded.length/3);
      for(let index=0;index<bytes.length;index++)
        bytes[index]=Number('0x'+encoded.slice(index*3+1,index*3+3));
      return decodeUtf8(bytes.buffer,false);
    });
  }
  function formEncode(value) {
    return encode(value).replace(/%20|[!'()~]/g, part =>
      part==='%20' ? '+' : '%'+part.charCodeAt(0).toString(16).toUpperCase());
  }
  function state(receiver) {
    const pairs=states.get(receiver);
    if(!pairs)throw new TypeError('Illegal URLSearchParams invocation');
    return pairs;
  }
  function append(pairs,name,value) {
    if(pairs.length>=MAX_PAIRS)throw new RangeError('Query parameter count exceeded');
    pairs.push([name,value]);
  }
  function requireArgs(args,count) {
    if(args.length<count)throw new TypeError('Missing query parameter argument');
  }
  function serialize(pairs) {
    return pairs.map(pair=>formEncode(pair[0])+'='+formEncode(pair[1])).join('&');
  }
  function changed(receiver,pairs) {
    const update=updates.get(receiver);
    if(update)update(serialize(pairs));
  }
  class URLSearchParams {
    constructor(input='') {
      const pairs=[];
      if(input!=null && typeof input==='object' && typeof input[Symbol.iterator]==='function') {
        for(const item of input) {
          const parts=[];
          if(item===null || typeof item!=='object')throw new TypeError('Expected a query parameter pair');
          for(const value of item) {
            if(parts.length===2)throw new TypeError('Expected two query parameter fields');
            parts.push(string(value));
          }
          if(parts.length!==2)throw new TypeError('Expected two query parameter fields');
          append(pairs,parts[0],parts[1]);
        }
      } else if(input!=null && typeof input==='object') {
        for(const key of Object.keys(input))append(pairs,string(key),string(input[key]));
      } else {
        let text=string(input);
        if(text.startsWith('?'))text=text.slice(1);
        for(const part of text.split('&')) {
          if(!part)continue;
          const equal=part.indexOf('=');
          append(pairs,decode(equal<0 ? part : part.slice(0,equal)),equal<0 ? '' : decode(part.slice(equal+1)));
        }
      }
      states.set(this,pairs);
    }
    get size() { return state(this).length; }
    append(name,value) {
      const pairs=state(this);requireArgs(arguments,2);
      append(pairs,string(name),string(value));
      changed(this,pairs);
    }
    delete(name,value) {
      const pairs=state(this);requireArgs(arguments,1);
      name=string(name);value=value===undefined ? undefined : string(value);
      for(let index=pairs.length-1;index>=0;index--)
        if(pairs[index][0]===name && (value===undefined || pairs[index][1]===value))pairs.splice(index,1);
      changed(this,pairs);
    }
    get(name) {
      const pairs=state(this);requireArgs(arguments,1);name=string(name);
      return pairs.find(pair=>pair[0]===name)?.[1] ?? null;
    }
    getAll(name) {
      const pairs=state(this);requireArgs(arguments,1);name=string(name);
      return pairs.filter(pair=>pair[0]===name).map(pair=>pair[1]);
    }
    has(name,value) {
      const pairs=state(this);requireArgs(arguments,1);
      name=string(name);value=value===undefined ? undefined : string(value);
      return pairs.some(pair=>pair[0]===name && (value===undefined || pair[1]===value));
    }
    set(name,value) {
      const pairs=state(this);requireArgs(arguments,2);
      name=string(name);value=string(value);
      const first=pairs.findIndex(pair=>pair[0]===name);
      if(first<0)append(pairs,name,value);
      else {
        pairs[first][1]=value;
        for(let index=pairs.length-1;index>first;index--)
          if(pairs[index][0]===name)pairs.splice(index,1);
      }
      changed(this,pairs);
    }
    sort() {
      const pairs=state(this);
      pairs.sort((a,b)=>a[0]<b[0] ? -1 : a[0]>b[0] ? 1 : 0);
      changed(this,pairs);
    }
    forEach(callback,thisArg) {
      const pairs=state(this);
      if(typeof callback!=='function')throw new TypeError('Expected a callback');
      for(let index=0;index<pairs.length;index++)Reflect.apply(callback,thisArg,[pairs[index][1],pairs[index][0],this]);
    }
    entries() { return iterate(state(this),pair=>[pair[0],pair[1]]); }
    keys() { return iterate(state(this),pair=>pair[0]); }
    values() { return iterate(state(this),pair=>pair[1]); }
    toString() { return serialize(state(this)); }
  }
  function* iterate(pairs,project) {
    for(let index=0;index<pairs.length;index++)yield project(pairs[index]);
  }
  Object.defineProperties(URLSearchParams.prototype,{
    [Symbol.iterator]:{value:URLSearchParams.prototype.entries,writable:true,configurable:true},
    [Symbol.toStringTag]:{value:'URLSearchParams',configurable:true}
  });
  const forms=new WeakMap(), apply=Reflect.apply;
  const getForm=WeakMap.prototype.get, setForm=WeakMap.prototype.set;
  function formEntries(receiver) {
    const entries=apply(getForm,forms,[receiver]);
    if(!entries)throw new TypeError('Illegal FormData invocation');
    return entries;
  }
  const constructing=new WeakMap(), eventData=new WeakMap();
  class FormDataEvent extends events.Event {
    constructor(type,options) {
      const data=options?.formData;
      formEntries(data);
      super(type,options);
      apply(setForm,eventData,[this,data]);
    }
    get formData() {
      const data=apply(getForm,eventData,[this]);
      if(!data)throw new TypeError('Illegal FormDataEvent invocation');
      return data;
    }
  }
  class FormData {
    constructor(form,submitter) {
      const entries=new URLSearchParams();
      apply(setForm,forms,[this,entries]);
      if(form===undefined)return;
      if(!form || typeof form!=='object')throw new TypeError('Expected an HTML form');
      if(apply(getForm,constructing,[form]))throw new DOMException('Already constructing form data','InvalidStateError');
      apply(setForm,constructing,[form,true]);
      try {
        const data=new FormData(), pairs=state(formEntries(data));
        collectFormEntries(form,submitter,(name,value)=>append(pairs,string(name),string(value)));
        events.dispatchTrusted(form,new FormDataEvent('formdata',{bubbles:true,formData:data}));
        // A listener can edit the data during dispatch. Later edits to its
        // retained object must not affect the constructor's result.
        states.set(entries,pairs.map(pair=>pair.slice()));
      } finally {
        apply(setForm,constructing,[form,false]);
      }
    }
    forEach(callback,thisArg) {
      const entries=formEntries(this);
      if(typeof callback!=='function')throw new TypeError('Expected a callback');
      const pairs=state(entries);
      for(let index=0;index<pairs.length;index++) {
        apply(callback,thisArg,[pairs[index][1],pairs[index][0],this]);
      }
    }
  }
  for(const name of ['append','delete','get','getAll','has','set','entries','keys','values']) {
    const method=URLSearchParams.prototype[name];
    Object.defineProperty(FormData.prototype,name,{
      value:function(...args) {
        const entries=formEntries(this);
        if((name==='append' || name==='set') && args.length>2)
          throw new TypeError('FormData file values are unsupported');
        const limit=name==='append' || name==='set'?2:1;
        args.length=Math.min(args.length,limit);
        return apply(method,entries,args);
      },
      configurable:true,writable:true,enumerable:true
    });
  }
  Object.defineProperties(FormData.prototype,{
    [Symbol.iterator]:{value:FormData.prototype.entries,writable:true,configurable:true},
    [Symbol.toStringTag]:{value:'FormData',configurable:true}
  });
  return {
    URLSearchParams,
    encodedBody(value) {
      const pairs=states.get(value);
      return pairs ? serialize(pairs) : null;
    },
    FormData,
    FormDataEvent,
    link(query,update) {
      const params=new URLSearchParams('?'+(query ?? ''));
      updates.set(params,update);
      return params;
    },
    replace(params,query) {
      const fresh=state(new URLSearchParams('?'+(query ?? '')));
      const pairs=state(params);
      pairs.splice(0,pairs.length,...fresh);
    }
  };
})
