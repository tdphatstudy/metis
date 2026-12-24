// crypto.getRandomValues and crypto.randomUUID without a native binding: the
// sandbox passes 32 bytes of operating-system entropy once, and ChaCha20 expands
// them here. The key stays in this closure. `subtle.js` supplies crypto.subtle.
((seed, subtleFactory) => {
  'use strict';
  const key=Uint32Array.from(seed.match(/.{8}/g),word=>parseInt(word,16));
  if(key.length!==8)throw new Error('Invalid random seed');
  const {apply}=Reflect,tag=Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Uint8Array.prototype),Symbol.toStringTag).get;
  const rotate=(value,bits)=>value<<bits | value>>>32-bits;
  let counter=0,block=new Uint8Array(0),used=0;
  function refill(){
    // A nonce is not needed: every document gets its own key.
    const start=[0x61707865,0x3320646e,0x79622d32,0x6b206574,key[0],key[1],key[2],key[3],key[4],key[5],key[6],key[7],counter>>>0,Math.floor(counter/4294967296),0,0];
    const x=start.slice();
    const quarter=(a,b,c,d)=>{
      x[a]=x[a]+x[b]|0;x[d]=rotate(x[d]^x[a],16);x[c]=x[c]+x[d]|0;x[b]=rotate(x[b]^x[c],12);
      x[a]=x[a]+x[b]|0;x[d]=rotate(x[d]^x[a],8);x[c]=x[c]+x[d]|0;x[b]=rotate(x[b]^x[c],7);
    };
    for(let round=0;round<10;round++){
      quarter(0,4,8,12);quarter(1,5,9,13);quarter(2,6,10,14);quarter(3,7,11,15);
      quarter(0,5,10,15);quarter(1,6,11,12);quarter(2,7,8,13);quarter(3,4,9,14);
    }
    block=new Uint8Array(64);used=0;counter++;
    for(let i=0;i<16;i++){const word=x[i]+start[i]>>>0;for(let j=0;j<4;j++)block[i*4+j]=word>>>8*j;}
  }
  function fill(bytes){
    for(let i=0;i<bytes.length;i++){
      if(used===block.length)refill();
      bytes[i]=block[used];block[used++]=0;
    }
  }
  const INTEGER=new Set(['Int8Array','Uint8Array','Uint8ClampedArray','Int16Array','Uint16Array','Int32Array','Uint32Array','BigInt64Array','BigUint64Array']);
  class Crypto{
    constructor(token){if(token!==key)throw new TypeError('Illegal constructor');}
    getRandomValues(array){
      const name=ArrayBuffer.isView(array)?apply(tag,array,[]):undefined;
      if(!INTEGER.has(name))throw new DOMException('The data is not an integer typed array','TypeMismatchError');
      if(array.byteLength>65536)throw new DOMException('At most 65536 random bytes can be requested','QuotaExceededError');
      fill(new Uint8Array(array.buffer,array.byteOffset,array.byteLength));
      return array;
    }
    randomUUID(){
      const bytes=new Uint8Array(16);fill(bytes);
      bytes[6]=bytes[6]&15|64;bytes[8]=bytes[8]&63|128;
      const hex=Array.from(bytes,byte=>byte.toString(16).padStart(2,'0')).join('');
      return `${hex.slice(0,8)}-${hex.slice(8,12)}-${hex.slice(12,16)}-${hex.slice(16,20)}-${hex.slice(20)}`;
    }
  }
  Object.defineProperty(Crypto.prototype,Symbol.toStringTag,{value:'Crypto',configurable:true});
  Object.defineProperty(globalThis,'Crypto',{value:Crypto,writable:true,configurable:true});
  const crypto=new Crypto(key);
  if(subtleFactory){
    const {CryptoKey,SubtleCrypto,subtle,setLater}=subtleFactory(fill);
    globalThis.__metisCryptoLater=setLater;
    Object.defineProperty(Crypto.prototype,'subtle',{get(){if(this!==crypto)throw new TypeError('Illegal invocation');return subtle;},configurable:true,enumerable:true});
    for(const [name,value] of [['CryptoKey',CryptoKey],['SubtleCrypto',SubtleCrypto]])Object.defineProperty(globalThis,name,{value,writable:true,configurable:true});
  }
  Object.defineProperty(globalThis,'crypto',{get:()=>crypto,configurable:true,enumerable:true});
})
