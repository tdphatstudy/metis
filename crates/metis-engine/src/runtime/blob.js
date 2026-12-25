// In-memory Blob, File and FileReader. The bytes live in the document's JS heap;
// there is no file access or upload support.
((DOMException, events, text) => {
  'use strict';
  const {Event,EventTarget,dispatchTrusted,defineHandlers}=events,{encodeUtf8,decodeUtf8,string}=text;
  const contents=new WeakMap(),types=new WeakMap();
  const bytesOf=blob=>{
    const bytes=contents.get(blob);
    if(!bytes)throw new TypeError('Illegal invocation');
    return bytes;
  };
  const mime=value=>{value=string(value);return /^[\x20-\x7e]*$/.test(value)?value.toLowerCase():'';};
  function part(value){
    if(contents.has(value))return contents.get(value);
    if(value instanceof ArrayBuffer)return new Uint8Array(value);
    if(ArrayBuffer.isView(value))return new Uint8Array(value.buffer,value.byteOffset,value.byteLength);
    return encodeUtf8(string(value));
  }
  class Blob{
    constructor(parts,options={}){
      if(parts!==undefined && (parts===null || typeof parts!=='object' || typeof parts[Symbol.iterator]!=='function'))
        throw new TypeError('Blob parts must be a sequence');
      const chunks=Array.from(parts??[],part),bytes=new Uint8Array(chunks.reduce((size,chunk)=>size+chunk.length,0));
      let offset=0;
      for(const chunk of chunks){bytes.set(chunk,offset);offset+=chunk.length;}
      contents.set(this,bytes);types.set(this,mime(options?.type??''));
    }
    get size(){return bytesOf(this).length;}
    get type(){bytesOf(this);return types.get(this);}
    slice(start=0,end,type=''){
      const blob=new Blob([bytesOf(this).slice(start,end)]);
      types.set(blob,mime(type));
      return blob;
    }
    async arrayBuffer(){return bytesOf(this).slice().buffer;}
    async text(){return decodeUtf8(bytesOf(this).slice().buffer);}
  }
  class File extends Blob{
    #name;#modified;
    constructor(parts,name,options={}){
      if(arguments.length<2)throw new TypeError('File requires parts and a name');
      super(parts,options);
      this.#name=string(name);this.#modified=options?.lastModified===undefined?Date.now():Math.trunc(Number(options.lastModified)) || 0;
    }
    get name(){return this.#name;}
    get lastModified(){return this.#modified;}
    get webkitRelativePath(){return '';}
  }
  const ALPHABET='ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  function base64(bytes){
    let output='';
    for(let i=0;i<bytes.length;i+=3){
      const word=bytes[i]<<16 | (bytes[i+1]??0)<<8 | (bytes[i+2]??0);
      output+=ALPHABET[word>>18]+ALPHABET[word>>12 & 63]+(i+1<bytes.length?ALPHABET[word>>6 & 63]:'=')+(i+2<bytes.length?ALPHABET[word & 63]:'=');
    }
    return output;
  }
  class FileReader extends EventTarget{
    #state=0;#result=null;#error=null;#job=0;
    get readyState(){return this.#state;}
    get result(){return this.#result;}
    get error(){return this.#error;}
    #read(blob,convert){
      const bytes=bytesOf(blob);
      if(this.#state===1)throw new DOMException('A read is already in progress','InvalidStateError');
      this.#state=1;this.#result=null;this.#error=null;
      const job=++this.#job;
      Promise.resolve().then(()=>{
        if(job!==this.#job)return;
        dispatchTrusted(this,new Event('loadstart'));
        if(job!==this.#job)return;
        this.#result=convert(bytes);this.#state=2;
        dispatchTrusted(this,new Event('load'));
        if(this.#state!==1)dispatchTrusted(this,new Event('loadend'));
      });
    }
    readAsArrayBuffer(blob){this.#read(blob,bytes=>bytes.slice().buffer);}
    readAsText(blob){this.#read(blob,bytes=>decodeUtf8(bytes.slice().buffer));}
    readAsDataURL(blob){this.#read(blob,bytes=>`data:${blob.type || 'application/octet-stream'};base64,${base64(bytes)}`);}
    abort(){
      if(this.#state!==1)return;
      this.#job++;this.#state=2;this.#result=null;this.#error=new DOMException('The read was aborted','AbortError');
      dispatchTrusted(this,new Event('abort'));
      dispatchTrusted(this,new Event('loadend'));
    }
  }
  defineHandlers(FileReader.prototype,['loadstart','progress','load','abort','error','loadend']);
  for(const target of [FileReader,FileReader.prototype])for(const [name,value] of [['EMPTY',0],['LOADING',1],['DONE',2]])
    Object.defineProperty(target,name,{value,enumerable:true});
  for(const Type of [Blob,File,FileReader])Object.defineProperty(Type.prototype,Symbol.toStringTag,{value:Type.name,configurable:true});
  // Addresses of blobs work inside this page only: for fetch, not for navigation.
  const addresses=new Map(),identify=crypto.randomUUID.bind(crypto);
  function publish(blob,origin){
    bytesOf(blob);
    if(addresses.size>=256)throw new RangeError('Blob address limit');
    const url='blob:'+origin+'/'+identify();
    addresses.set(url,blob);
    return url;
  }
  return {classes:{Blob,File,FileReader},bytes:blob=>contents.get(blob),publish,
    revoke:url=>{addresses.delete(url.split('#')[0]);},at:url=>addresses.get(url.split('#')[0])??null};
})
