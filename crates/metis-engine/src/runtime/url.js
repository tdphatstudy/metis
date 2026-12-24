((core, params, domString) => {
  'use strict';
  const records=new WeakMap(), wellFormed=String.prototype.toWellFormed, apply=Reflect.apply;
  const MAX_URL=32768;
  function input(value) {
    const text=domString(value);
    if(text.length>MAX_URL)throw new RangeError('URL input limit exceeded');
    return apply(wellFormed,text,[]);
  }
  function parse(value,base) {
    value=input(value);
    if(base!==undefined)base=input(base);
    const known=core.resolve(value,base);
    if(known===null)return null;
    // The record behind a URL object changes with its setters; the remembered one must not.
    const {url}=known;
    return {...url,path:typeof url.path==='string' ? url.path : [...url.path]};
  }
  function record(receiver) {
    const result=records.get(receiver);
    if(!result)throw new TypeError('Illegal URL invocation');
    return result;
  }
  function replace(state,url) {
    params.replace(state.params,url.query);
    state.url=url;
  }
  function override(url,value,stateOverride) {
    core.basicURLParse(value,{url,stateOverride});
  }
  const create=Object.create;
  function initialize(receiver,url) {
    const state={url,params:params.link(url.query,query=>{state.url.query=query || null;})};
    records.set(receiver,state);
    return receiver;
  }
  class URL {
    constructor(value,base) {
      if(!arguments.length)throw new TypeError('URL requires an input');
      const url=parse(value,base);
      if(url===null)throw new TypeError('Invalid URL');
      initialize(this,url);
    }
    static parse(value,base) {
      if(!arguments.length)throw new TypeError('URL.parse requires an input');
      const url=parse(value,base);
      return url===null ? null : initialize(create(URL.prototype),url);
    }
    static canParse(value,base) {
      if(!arguments.length)throw new TypeError('URL.canParse requires an input');
      return parse(value,base)!==null;
    }
    get href() { return core.serializeURL(record(this).url); }
    set href(value) {
      const state=record(this), url=parse(value);
      if(url===null)throw new TypeError('Invalid URL');
      replace(state,url);
    }
    get origin() { return core.serializeURLOrigin(record(this).url); }
    get protocol() { return record(this).url.scheme+':'; }
    set protocol(value) { override(record(this).url,input(value)+':','scheme start'); }
    get username() { return record(this).url.username; }
    set username(value) {
      const url=record(this).url;
      value=input(value);
      if(!core.cannotHaveAUsernamePasswordPort(url))core.setTheUsername(url,value);
    }
    get password() { return record(this).url.password; }
    set password(value) {
      const url=record(this).url;
      value=input(value);
      if(!core.cannotHaveAUsernamePasswordPort(url))core.setThePassword(url,value);
    }
    get host() {
      const url=record(this).url;
      if(url.host===null)return '';
      return core.serializeHost(url.host)+(url.port===null ? '' : ':'+url.port);
    }
    set host(value) {
      const url=record(this).url;
      value=input(value);
      if(!core.hasAnOpaquePath(url))override(url,value,'host');
    }
    get hostname() {
      const {host}=record(this).url;
      return host===null ? '' : core.serializeHost(host);
    }
    set hostname(value) {
      const url=record(this).url;
      value=input(value);
      if(!core.hasAnOpaquePath(url))override(url,value,'hostname');
    }
    get port() {
      const {port}=record(this).url;
      return port===null ? '' : String(port);
    }
    set port(value) {
      const url=record(this).url;
      value=input(value);
      if(core.cannotHaveAUsernamePasswordPort(url))return;
      if(value==='')url.port=null;
      else override(url,value,'port');
    }
    get pathname() { return core.serializePath(record(this).url); }
    set pathname(value) {
      const url=record(this).url;
      value=input(value);
      if(core.hasAnOpaquePath(url))return;
      url.path=[];
      override(url,value,'path start');
    }
    get search() {
      const {query}=record(this).url;
      return query ? '?'+query : '';
    }
    set search(value) {
      const state=record(this), url={...state.url};
      value=input(value);
      url.query=value==='' ? null : '';
      if(value)override(url,value.startsWith('?') ? value.slice(1) : value,'query');
      replace(state,url);
    }
    get searchParams() { return record(this).params; }
    get hash() {
      const {fragment}=record(this).url;
      return fragment ? '#'+fragment : '';
    }
    set hash(value) {
      const url=record(this).url;
      value=input(value);
      url.fragment=value==='' ? null : '';
      if(value)override(url,value.startsWith('#') ? value.slice(1) : value,'fragment');
    }
    toString() { return core.serializeURL(record(this).url); }
    toJSON() { return core.serializeURL(record(this).url); }
  }
  Object.defineProperty(URL.prototype,Symbol.toStringTag,{value:'URL',configurable:true});
  return URL;
})
