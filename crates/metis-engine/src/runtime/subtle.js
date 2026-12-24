// crypto.subtle for symmetric work, written in JavaScript like the rest of the page's
// APIs: the worker has no native bindings. Long inputs yield between slices so that one
// call never spends a whole script deadline. Tables make this unsuited to hiding keys from
// other code on the same machine, which the page's own scripts could read anyway.
// Public-key algorithms are refused with NotSupportedError, not imitated.
(fill=>{
  'use strict';
  const LIMIT=1048576,ITERATIONS=100000,SLICE=16,TURN=20;
  const Bytes=Uint8Array,Words=Uint32Array,BufferType=ArrayBuffer,PromiseType=Promise,TypeErr=TypeError;
  const {apply}=Reflect,isView=BufferType.isView,stringify=JSON.stringify,parseJson=JSON.parse,freeze=Object.freeze;
  const viewPrototype=Object.getPrototypeOf(Bytes.prototype),getter=(object,name)=>Object.getOwnPropertyDescriptor(object,name).get;
  const viewBuffer=getter(viewPrototype,'buffer'),viewOffset=getter(viewPrototype,'byteOffset'),viewLength=getter(viewPrototype,'byteLength');
  const dataBuffer=getter(DataView.prototype,'buffer'),dataOffset=getter(DataView.prototype,'byteOffset'),dataLength=getter(DataView.prototype,'byteLength');
  const bufferLength=getter(BufferType.prototype,'byteLength'),tag=getter(viewPrototype,Symbol.toStringTag);
  const fail=(name,message)=>{throw new DOMException(message,name);};
  const keys=new WeakMap(),keyGet=WeakMap.prototype.get,keySet=WeakMap.prototype.set;

  function bytes(data,what='data'){
    let buffer=data,offset=0,length;
    if(isView(data)){
      const typed=apply(tag,data,[])!==undefined;
      buffer=apply(typed?viewBuffer:dataBuffer,data,[]);offset=apply(typed?viewOffset:dataOffset,data,[]);length=apply(typed?viewLength:dataLength,data,[]);
    }else{
      try{length=apply(bufferLength,data,[]);}catch{throw new TypeErr(`The ${what} is not a buffer`);}
    }
    begin();
    if(length>LIMIT)fail('OperationError',`The ${what} exceeds 1 MiB`);
    return new Bytes(new Bytes(buffer,offset,length));
  }
  // Work for a few milliseconds, then let the document's timers continue it in a later task.
  const now=Date.now;
  let later=resolve=>resolve(),since=0;
  const begin=()=>{const time=now();if(time-since>100)since=time;};
  const pause=()=>now()-since<TURN?null:new PromiseType(resolve=>later(()=>{since=now();resolve();}));

  // ---- Hashes. Constants are the fractional parts of prime roots, so they are computed.
  let constants=null;
  function prepare(){
    if(constants)return constants;
    const primes=[];
    for(let n=2;primes.length<80;n++){let prime=true;for(const p of primes){if(p*p>n)break;if(n%p===0){prime=false;break;}}if(prime)primes.push(n);}
    const root=(value,power)=>{
      let low=0n,high=1n<<(power===2n?70n:68n);
      while(low<high){const middle=low+high+1n>>1n;if(middle**power<=value)low=middle;else high=middle-1n;}
      return low&0xffffffffffffffffn;
    };
    const split=values=>{const words=new Int32Array(values.length*2);values.forEach((value,i)=>{words[2*i]=Number(value>>32n)|0;words[2*i+1]=Number(value&0xffffffffn)|0;});return words;};
    const cubes=split(primes.map(p=>root(BigInt(p)<<192n,3n))),squares=split(primes.slice(0,16).map(p=>root(BigInt(p)<<128n,2n)));
    const small=new Int32Array(64),start=new Int32Array(8);
    for(let i=0;i<64;i++)small[i]=cubes[2*i];
    for(let i=0;i<8;i++)start[i]=squares[2*i];
    constants={k512:cubes,k256:small,i256:start,i512:squares.slice(0,16),i384:squares.slice(16,32)};
    return constants;
  }
  const word=(data,at)=>data[at]<<24|data[at+1]<<16|data[at+2]<<8|data[at+3];
  const w32=new Int32Array(80),w64=new Int32Array(160);
  function sha1(h,data,at){
    const w=w32;
    for(let i=0;i<16;i++,at+=4)w[i]=word(data,at);
    for(let i=16;i<80;i++){const x=w[i-3]^w[i-8]^w[i-14]^w[i-16];w[i]=x<<1|x>>>31;}
    let a=h[0],b=h[1],c=h[2],d=h[3],e=h[4];
    for(let i=0;i<80;i++){
      const f=i<20?(b&c|~b&d)+0x5a827999:i<40?(b^c^d)+0x6ed9eba1:i<60?(b&c|b&d|c&d)+0x8f1bbcdc:(b^c^d)+0xca62c1d6;
      const t=(a<<5|a>>>27)+f+e+w[i]|0;e=d;d=c;c=b<<30|b>>>2;b=a;a=t;
    }
    h[0]+=a;h[1]+=b;h[2]+=c;h[3]+=d;h[4]+=e;
  }
  function sha256(h,data,at){
    const w=w32,k=constants.k256;
    for(let i=0;i<16;i++,at+=4)w[i]=word(data,at);
    for(let i=16;i<64;i++){
      const x=w[i-15],y=w[i-2];
      w[i]=w[i-16]+w[i-7]+((x>>>7|x<<25)^(x>>>18|x<<14)^x>>>3)+((y>>>17|y<<15)^(y>>>19|y<<13)^y>>>10);
    }
    let a=h[0],b=h[1],c=h[2],d=h[3],e=h[4],f=h[5],g=h[6],z=h[7];
    for(let i=0;i<64;i++){
      const t=z+((e>>>6|e<<26)^(e>>>11|e<<21)^(e>>>25|e<<7))+(e&f^~e&g)+k[i]+w[i]|0;
      const u=((a>>>2|a<<30)^(a>>>13|a<<19)^(a>>>22|a<<10))+(a&b^a&c^b&c)|0;
      z=g;g=f;f=e;e=d+t|0;d=c;c=b;b=a;a=t+u|0;
    }
    h[0]+=a;h[1]+=b;h[2]+=c;h[3]+=d;h[4]+=e;h[5]+=f;h[6]+=g;h[7]+=z;
  }
  function sha512(h,data,at){
    const w=w64,k=constants.k512;
    for(let i=0;i<32;i++,at+=4)w[i]=word(data,at);
    // Four 16-bit limbs keep every sum exact without BigInt.
    const add=(out,o,list)=>{
      let a=0,b=0,c=0,d=0;
      for(let i=0;i<list.length;i+=2){const hi=list[i],lo=list[i+1];a+=lo&65535;b+=lo>>>16;c+=hi&65535;d+=hi>>>16;}
      b+=a>>>16;c+=b>>>16;d+=c>>>16;
      out[o]=d<<16|c&65535;out[o+1]=b<<16|a&65535;
    };
    for(let i=32;i<160;i+=2){
      const xh=w[i-30],xl=w[i-29],yh=w[i-4],yl=w[i-3];
      add(w,i,[w[i-32],w[i-31],w[i-14],w[i-13],
        (xh>>>1|xl<<31)^(xh>>>8|xl<<24)^xh>>>7,(xl>>>1|xh<<31)^(xl>>>8|xh<<24)^(xl>>>7|xh<<25),
        (yh>>>19|yl<<13)^(yl>>>29|yh<<3)^yh>>>6,(yl>>>19|yh<<13)^(yh>>>29|yl<<3)^(yl>>>6|yh<<26)]);
    }
    const s=new Int32Array(h),t=new Int32Array(2),u=new Int32Array(2);
    for(let i=0;i<160;i+=2){
      const ah=s[0],al=s[1],eh=s[8],el=s[9];
      add(t,0,[s[14],s[15],(eh>>>14|el<<18)^(eh>>>18|el<<14)^(el>>>9|eh<<23),(el>>>14|eh<<18)^(el>>>18|eh<<14)^(eh>>>9|el<<23),
        eh&s[10]^~eh&s[12],el&s[11]^~el&s[13],k[i],k[i+1],w[i],w[i+1]]);
      add(u,0,[(ah>>>28|al<<4)^(al>>>2|ah<<30)^(al>>>7|ah<<25),(al>>>28|ah<<4)^(ah>>>2|al<<30)^(ah>>>7|al<<25),
        ah&s[2]^ah&s[4]^s[2]&s[4],al&s[3]^al&s[5]^s[3]&s[5]]);
      for(let j=15;j>1;j--)s[j]=s[j-2];
      add(s,8,[s[8],s[9],t[0],t[1]]);add(s,0,[t[0],t[1],u[0],u[1]]);
    }
    for(let i=0;i<16;i+=2)add(h,i,[h[i],h[i+1],s[i],s[i+1]]);
  }
  const hashes={
    'SHA-1':{block:64,size:20,run:sha1,start:()=>Int32Array.of(0x67452301,0xefcdab89,0x98badcfe,0x10325476,0xc3d2e1f0)},
    'SHA-256':{block:64,size:32,run:sha256,start:()=>new Int32Array(prepare().i256)},
    'SHA-384':{block:128,size:48,run:sha512,start:()=>new Int32Array(prepare().i384)},
    'SHA-512':{block:128,size:64,run:sha512,start:()=>new Int32Array(prepare().i512)},
  };
  // Finish a message whose first `before` bytes are already in `state`.
  function finish(hash,state,tail,before){
    const {block}=hash,padded=new Bytes(Math.ceil((tail.length+1+block/8)/block)*block);
    padded.set(tail);padded[tail.length]=128;
    const bits=(before+tail.length)*8;
    for(let i=0,value=bits;i<6;i++,value=Math.floor(value/256))padded[padded.length-1-i]=value%256;
    for(let at=0;at<padded.length;at+=block)hash.run(state,padded,at);
    const out=new Bytes(hash.size);
    for(let i=0;i<out.length;i++)out[i]=state[i>>2]>>>24-8*(i&3);
    return out;
  }
  async function digest(hash,data,state=hash.start(),before=0){
    let at=0;
    for(let count=1;at+hash.block<=data.length;at+=hash.block,count++){
      hash.run(state,data,at);
      if(count%SLICE===0){const wait=pause();if(wait)await wait;}
    }
    return finish(hash,state,data.subarray(at),before+at);
  }
  function hmacPads(hash,key){
    if(key.length>hash.block){
      const state=hash.start();let at=0;
      for(;at+hash.block<=key.length;at+=hash.block)hash.run(state,key,at);
      key=finish(hash,state,key.subarray(at),at);
    }
    const inner=new Bytes(hash.block).fill(0x36),outer=new Bytes(hash.block).fill(0x5c);
    for(let i=0;i<key.length;i++){inner[i]^=key[i];outer[i]^=key[i];}
    const a=hash.start(),b=hash.start();hash.run(a,inner,0);hash.run(b,outer,0);
    return {inner:a,outer:b};
  }
  async function hmac(hash,key,data){
    const pads=hmacPads(hash,key);
    return finish(hash,pads.outer,await digest(hash,data,pads.inner,hash.block),hash.block);
  }

  // ---- AES
  let tables=null;
  function aesTables(){
    if(tables)return tables;
    const box=new Bytes(256),inverse=new Bytes(256),forward=new Words(256),backward=new Words(256);
    const twice=x=>x<<1^(x&128?0x11b:0);
    let p=1,q=1;
    do{
      p=p^twice(p)&255;q^=q<<1;q^=q<<2;q^=q<<4;q&=255;if(q&128)q^=9;
      box[p]=(q^(q<<1|q>>7)^(q<<2|q>>6)^(q<<3|q>>5)^(q<<4|q>>4))&255^0x63;
    }while(p!==1);
    box[0]=0x63;
    for(let i=0;i<256;i++)inverse[box[i]]=i;
    for(let i=0;i<256;i++){
      const s=box[i],s2=twice(s);forward[i]=(s2<<24|s<<16|s<<8|s2^s)>>>0;
      const v=inverse[i],v2=twice(v),v4=twice(v2),v8=twice(v4);
      backward[i]=((v8^v4^v2)<<24|(v8^v)<<16|(v8^v4^v)<<8|v8^v2^v)>>>0;
    }
    return tables={box,inverse,forward,backward};
  }
  const turn=(x,n)=>x>>>n|x<<32-n;
  function expand(key){
    const {box}=aesTables(),n=key.length/4,rounds=n+6,schedule=new Words(4*(rounds+1));
    const sub=x=>box[x>>>24]<<24|box[x>>>16&255]<<16|box[x>>>8&255]<<8|box[x&255];
    for(let i=0;i<n;i++)schedule[i]=word(key,4*i);
    for(let i=n,rcon=1;i<schedule.length;i++){
      let t=schedule[i-1];
      if(i%n===0){t=sub(turn(t,24))^rcon<<24;rcon=rcon<<1^(rcon&128?0x11b:0);}
      else if(n>6 && i%n===4)t=sub(t);
      schedule[i]=schedule[i-n]^t;
    }
    return schedule;
  }
  function cipher(schedule,input,at,out,to){
    const {box,forward:T}=tables,last=schedule.length-4;
    let a=word(input,at)^schedule[0],b=word(input,at+4)^schedule[1],c=word(input,at+8)^schedule[2],d=word(input,at+12)^schedule[3];
    for(let k=4;k<last;k+=4){
      const e=T[a>>>24]^turn(T[b>>>16&255],8)^turn(T[c>>>8&255],16)^turn(T[d&255],24)^schedule[k];
      const f=T[b>>>24]^turn(T[c>>>16&255],8)^turn(T[d>>>8&255],16)^turn(T[a&255],24)^schedule[k+1];
      const g=T[c>>>24]^turn(T[d>>>16&255],8)^turn(T[a>>>8&255],16)^turn(T[b&255],24)^schedule[k+2];
      d=T[d>>>24]^turn(T[a>>>16&255],8)^turn(T[b>>>8&255],16)^turn(T[c&255],24)^schedule[k+3];a=e;b=f;c=g;
    }
    const s=[a,b,c,d];
    for(let i=0;i<4;i++){
      const x=(box[s[i]>>>24]<<24|box[s[i+1&3]>>>16&255]<<16|box[s[i+2&3]>>>8&255]<<8|box[s[i+3&3]&255])^schedule[last+i];
      out[to+4*i]=x>>>24;out[to+4*i+1]=x>>>16;out[to+4*i+2]=x>>>8;out[to+4*i+3]=x;
    }
  }
  function invert(schedule){
    // The equivalent inverse cipher: same shape as encryption with mixed round keys.
    const {box,backward:T}=tables,out=new Words(schedule.length),rounds=schedule.length/4-1;
    for(let r=0;r<=rounds;r++)for(let i=0;i<4;i++){
      const x=schedule[4*(rounds-r)+i];
      out[4*r+i]=r===0 || r===rounds?x:T[box[x>>>24]]^turn(T[box[x>>>16&255]],8)^turn(T[box[x>>>8&255]],16)^turn(T[box[x&255]],24);
    }
    return out;
  }
  function decipher(schedule,input,at,out,to){
    const {inverse,backward:T}=tables,last=schedule.length-4;
    let s=[0,1,2,3].map(i=>word(input,at+4*i)^schedule[i]);
    for(let k=4;k<last;k+=4)s=[0,1,2,3].map(i=>T[s[i]>>>24]^turn(T[s[i+3&3]>>>16&255],8)^turn(T[s[i+2&3]>>>8&255],16)^turn(T[s[i+1&3]&255],24)^schedule[k+i]);
    for(let i=0;i<4;i++){
      const x=(inverse[s[i]>>>24]<<24|inverse[s[i+3&3]>>>16&255]<<16|inverse[s[i+2&3]>>>8&255]<<8|inverse[s[i+1&3]&255])^schedule[last+i];
      out[to+4*i]=x>>>24;out[to+4*i+1]=x>>>16;out[to+4*i+2]=x>>>8;out[to+4*i+3]=x;
    }
  }
  async function counterMode(schedule,start,bits,data){
    const counter=new Bytes(start),stream=new Bytes(16),out=new Bytes(data.length);
    if(bits<53 && Math.ceil(data.length/16)>2**bits)fail('OperationError','The counter would repeat');
    for(let at=0,count=1;at<data.length;at+=16,count++){
      cipher(schedule,counter,0,stream,0);
      for(let i=0;i<16 && at+i<data.length;i++)out[at+i]=data[at+i]^stream[i];
      for(let i=15,left=bits;left>0;i--,left-=8){
        const mask=left>=8?255:(1<<left)-1,next=counter[i]+1&mask;
        counter[i]=counter[i]&~mask|next;if(next)break;
      }
      if(count%SLICE===0){const wait=pause();if(wait)await wait;}
    }
    return out;
  }
  async function ghash(schedule,extra,data){
    const h=new Bytes(16);cipher(schedule,h,0,h,0);
    // Products of H with every 4-bit value, then one nibble at a time.
    const table=[];
    for(let i=0;i<16;i++)table.push(new Words(4));
    let v=[word(h,0)>>>0,word(h,4)>>>0,word(h,8)>>>0,word(h,12)>>>0];
    for(let bit=8;bit;bit>>=1){table[bit].set(v);const odd=v[3]&1;v=[v[0]>>>1^(odd?0xe1000000:0),v[1]>>>1|v[0]<<31,v[2]>>>1|v[1]<<31,v[3]>>>1|v[2]<<31];}
    for(let i=1;i<16;i++)if(i&i-1)for(let j=0;j<4;j++)table[i][j]=table[i&i-1][j]^table[i&-i][j];
    const reduce=new Words(16);
    for(let i=0;i<16;i++){let r=0;for(let bit=0;bit<4;bit++)if(i>>bit&1)r^=0xe1000000>>>3-bit;reduce[i]=r;}
    const y=new Bytes(16);
    const absorb=()=>{
      let a=0,b=0,c=0,d=0;
      for(let i=31;i>=0;i--){
        if(i<31){const low=d&15;d=d>>>4|c<<28;c=c>>>4|b<<28;b=b>>>4|a<<28;a=a>>>4^reduce[low];}
        const t=table[i&1?y[i>>1]&15:y[i>>1]>>4];a^=t[0];b^=t[1];c^=t[2];d^=t[3];
      }
      for(let i=0;i<4;i++){y[i]=a>>>24-8*i;y[4+i]=b>>>24-8*i;y[8+i]=c>>>24-8*i;y[12+i]=d>>>24-8*i;}
    };
    let count=0;
    for(const part of [extra,data])for(let at=0;at<part.length;at+=16){
      for(let i=0;i<16 && at+i<part.length;i++)y[i]^=part[at+i];
      absorb();if(++count%SLICE===0){const wait=pause();if(wait)await wait;}
    }
    for(const [part,at] of [[extra,4],[data,12]])for(let i=0,bits=part.length*8;i<4;i++)y[at+i]^=bits>>>24-8*i;
    absorb();return y;
  }
  async function gcm(raw,parameters,data,encrypting){
    const iv=bytes(parameters.iv,'iv'),extra=parameters.additionalData===undefined?new Bytes(0):bytes(parameters.additionalData,'additional data');
    const tagBits=parameters.tagLength===undefined?128:Number(parameters.tagLength);
    if(![32,64,96,104,112,120,128].includes(tagBits))fail('OperationError','Invalid tag length');
    if(!iv.length)fail('OperationError','The iv is empty');
    const schedule=expand(raw),size=tagBits/8;let start=new Bytes(16);
    if(iv.length===12){start.set(iv);start[15]=1;}else start=await ghash(schedule,new Bytes(0),iv);
    const first=new Bytes(start);
    for(let i=15;i>11;i--){first[i]=first[i]+1&255;if(first[i])break;}
    if(!encrypting && data.length<size)fail('OperationError','The data is shorter than its tag');
    const body=encrypting?data:data.subarray(0,data.length-size);
    const text=encrypting?await counterMode(schedule,first,32,body):body;
    const check=await ghash(schedule,extra,text),mask=new Bytes(16);cipher(schedule,start,0,mask,0);
    for(let i=0;i<16;i++)check[i]^=mask[i];
    if(encrypting){const out=new Bytes(text.length+size);out.set(text);out.set(check.subarray(0,size),text.length);return out;}
    let difference=0;for(let i=0;i<size;i++)difference|=check[i]^data[body.length+i];
    if(difference)fail('OperationError','The data could not be authenticated');
    return counterMode(schedule,first,32,body);
  }
  async function cbc(raw,parameters,data,encrypting){
    const iv=bytes(parameters.iv,'iv');
    if(iv.length!==16)fail('OperationError','The iv must be 16 bytes');
    let schedule=expand(raw),previous=iv;
    if(encrypting){
      const padding=16-data.length%16,out=new Bytes(data.length+padding).fill(padding);out.set(data);
      for(let at=0,count=1;at<out.length;at+=16,count++){
        for(let i=0;i<16;i++)out[at+i]^=previous[i];
        cipher(schedule,out,at,out,at);previous=out.subarray(at,at+16);
        if(count%SLICE===0){const wait=pause();if(wait)await wait;}
      }
      return out;
    }
    if(!data.length || data.length%16)fail('OperationError','The data is not whole blocks');
    schedule=invert(schedule);const out=new Bytes(data.length);
    for(let at=0,count=1;at<data.length;at+=16,count++){
      decipher(schedule,data,at,out,at);
      for(let i=0;i<16;i++)out[at+i]^=previous[i];
      previous=data.subarray(at,at+16);
      if(count%SLICE===0){const wait=pause();if(wait)await wait;}
    }
    const padding=out[out.length-1];
    if(!padding || padding>16)fail('OperationError','Invalid padding');
    for(let i=out.length-padding;i<out.length;i++)if(out[i]!==padding)fail('OperationError','Invalid padding');
    return out.slice(0,out.length-padding);
  }

  // ---- Keys and the public interface
  const names={};
  for(const name of [...Object.keys(hashes),'HMAC','AES-GCM','AES-CBC','AES-CTR','PBKDF2','HKDF'])names[name.toUpperCase()]=name;
  function normal(algorithm){
    const given=typeof algorithm==='string'?{name:algorithm}:algorithm;
    if(given===null || typeof given!=='object' && typeof given!=='function' || given.name===undefined)throw new TypeErr('An algorithm needs a name');
    const name=names[String(given.name).toUpperCase()];
    if(!name)fail('NotSupportedError','Unsupported algorithm: '+String(given.name).slice(0,64));
    return {name,given};
  }
  function hashOf(value){
    if(value===undefined)throw new TypeErr('A hash is required');
    const {name}=normal(value);
    if(!hashes[name])fail('NotSupportedError','Not a hash: '+name);
    return name;
  }
  const allowed={HMAC:['sign','verify'],PBKDF2:['deriveKey','deriveBits'],HKDF:['deriveKey','deriveBits']};
  const cipherUses=['encrypt','decrypt','wrapKey','unwrapKey'];
  class CryptoKey{
    constructor(){throw new TypeErr('Illegal constructor');}
    get type(){return record(this).type;}
    get extractable(){return record(this).extractable;}
    get algorithm(){return record(this).algorithm;}
    get usages(){return record(this).usages;}
  }
  function record(key){
    const found=apply(keyGet,keys,[key]);
    if(!found)throw new TypeErr('Not a CryptoKey');
    return found;
  }
  function makeKey(algorithm,raw,extractable,usages){
    const known=allowed[algorithm.name]??cipherUses,wanted=[...new Set(usages)];
    if(wanted.some(use=>!known.includes(use)))fail('SyntaxError','Unsupported key usage');
    if(!wanted.length)fail('SyntaxError','A secret key needs a usage');
    const key=Object.create(CryptoKey.prototype);
    apply(keySet,keys,[key,{type:'secret',extractable:!!extractable,algorithm:freeze(algorithm),usages:freeze(wanted),raw}]);
    return key;
  }
  function use(key,name,usage){
    const found=record(key);
    if(found.algorithm.name!==name)fail('InvalidAccessError','The key belongs to another algorithm');
    if(!found.usages.includes(usage))fail('InvalidAccessError','The key does not allow '+usage);
    return found;
  }
  function describe(name,given,length){
    if(name==='HMAC')return {name,hash:freeze({name:hashOf(given.hash)}),length};
    if(name.startsWith('AES')){
      if(![128,192,256].includes(length))fail('DataError','An AES key has 128, 192 or 256 bits');
      return {name,length};
    }
    return {name};
  }
  const alphabet='ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_';
  function toText(raw){
    let text='';
    for(let i=0;i<raw.length;i+=3){
      const value=raw[i]<<16|(raw[i+1]??0)<<8|(raw[i+2]??0);
      text+=alphabet[value>>>18]+alphabet[value>>>12&63]+(i+1<raw.length?alphabet[value>>>6&63]:'')+(i+2<raw.length?alphabet[value&63]:'');
    }
    return text;
  }
  function fromText(text){
    if(typeof text!=='string' || text.length>8192 || text.length%4===1)fail('DataError','Invalid key text');
    const out=new Bytes(Math.floor(text.length*3/4));let value=0,bits=0,at=0;
    for(const letter of text){
      const digit=alphabet.indexOf(letter);if(digit<0)fail('DataError','Invalid key text');
      value=(value<<6|digit)&0xffff;bits+=6;if(bits>=8){bits-=8;out[at++]=value>>>bits;}
    }
    return out;
  }
  const jwkName=algorithm=>algorithm.name==='HMAC'?'HS'+(algorithm.hash.name==='SHA-1'?'1':algorithm.hash.name.slice(4)):'A'+algorithm.length+algorithm.name.slice(4);
  function importRaw(format,data,name,given,extractable,usages){
    let raw;
    if(format==='raw')raw=bytes(data,'key');
    else if(format==='jwk'){
      if(data===null || typeof data!=='object' || isView(data))throw new TypeErr('The key is not a JSON Web Key');
      if(data.kty!=='oct')fail(data.kty===undefined?'DataError':'NotSupportedError','Only symmetric keys are supported');
      if(extractable && data.ext===false)fail('DataError','The key may not be extracted');
      raw=fromText(data.k);
    }else fail('NotSupportedError','Only raw and jwk keys are supported');
    if(name==='HMAC' && !raw.length)fail('DataError','The key is empty');
    if((name==='PBKDF2' || name==='HKDF') && (extractable || format!=='raw'))fail('SyntaxError','This key cannot be extracted');
    const algorithm=describe(name,given,raw.length*8);
    if(format==='jwk' && data.alg!==undefined && data.alg!==jwkName(algorithm))fail('DataError','The key is for another algorithm');
    return makeKey(algorithm,raw,extractable,usages);
  }
  const keyBits=(name,given)=>name==='HMAC'?(given.length===undefined?hashes[hashOf(given.hash)].block*8:Number(given.length)):Number(given.length);
  async function derive(name,given,key,length,usage){
    const {raw}=use(key,name,usage),hash=hashes[hashOf(given.hash)],salt=bytes(given.salt,'salt');
    if(length===null || !(length>=0) || length%8 || length>65536)fail('OperationError','Invalid length');
    const out=new Bytes(length/8);
    if(name==='HKDF'){
      if(out.length>255*hash.size)fail('OperationError','Too many bits');
      const info=bytes(given.info,'info'),pseudo=await hmac(hash,salt,raw);let last=new Bytes(0);
      for(let at=0,i=1;at<out.length;at+=hash.size,i++){
        const input=new Bytes(last.length+info.length+1);input.set(last);input.set(info,last.length);input[input.length-1]=i;
        last=await hmac(hash,pseudo,input);out.set(last.subarray(0,out.length-at),at);
      }
      return out;
    }
    const iterations=Number(given.iterations);
    if(!(iterations>=1))fail('OperationError','Invalid iteration count');
    // SHA-384 and SHA-512 cost about four times as much here.
    if(iterations*Math.ceil(out.length/hash.size)*(hash.block===128?4:1)>ITERATIONS)fail('OperationError',`Metis derives keys with at most ${ITERATIONS} SHA-256 iterations`);
    const pads=hmacPads(hash,raw),mac=data=>finish(hash,new Int32Array(pads.outer),finish(hash,new Int32Array(pads.inner),data,hash.block),hash.block);
    for(let at=0,i=1;at<out.length;at+=hash.size,i++){
      const input=new Bytes(salt.length+4);input.set(salt);for(let j=0;j<4;j++)input[salt.length+j]=i>>>24-8*j;
      let last=finish(hash,new Int32Array(pads.outer),await digest(hash,input,new Int32Array(pads.inner),hash.block),hash.block);
      const total=new Bytes(last);
      for(let n=1;n<iterations;n++){
        last=mac(last);for(let j=0;j<total.length;j++)total[j]^=last[j];
        if(n%(SLICE/2)===0){const wait=pause();if(wait)await wait;}
      }
      out.set(total.subarray(0,out.length-at),at);
    }
    return out;
  }
  async function crypt(name,given,raw,data,encrypting){
    if(name==='AES-GCM')return gcm(raw,given,data,encrypting);
    if(name==='AES-CBC')return cbc(raw,given,data,encrypting);
    if(name!=='AES-CTR')fail('NotSupportedError','Not a cipher: '+name);
    const counter=bytes(given.counter,'counter'),bits=Number(given.length);
    if(counter.length!==16 || !(bits>=1 && bits<=128))fail('OperationError','Invalid counter');
    return counterMode(expand(raw),counter,Math.floor(bits),data);
  }
  function exported(format,key){
    const found=record(key);
    if(!found.extractable)fail('InvalidAccessError','The key is not extractable');
    if(format==='raw')return new Bytes(found.raw).buffer;
    if(format!=='jwk')fail('NotSupportedError','Only raw and jwk keys are supported');
    return {kty:'oct',k:toText(found.raw),alg:jwkName(found.algorithm),key_ops:[...found.usages],ext:true};
  }
  const token={};
  class SubtleCrypto{
    constructor(given){if(given!==token)throw new TypeErr('Illegal constructor');}
    async digest(algorithm,data){return (await digest(hashes[hashOf(algorithm)],bytes(data))).buffer;}
    async importKey(format,data,algorithm,extractable,usages){const {name,given}=normal(algorithm);return importRaw(String(format),data,name,given,extractable,usages);}
    async exportKey(format,key){return exported(String(format),key);}
    async generateKey(algorithm,extractable,usages){
      const {name,given}=normal(algorithm);
      if(name!=='HMAC' && !name.startsWith('AES'))fail('NotSupportedError','Keys of this kind cannot be generated');
      const length=keyBits(name,given);
      if(!(length>=8 && length<=8192) || length%8)fail('OperationError','Invalid key length');
      const raw=new Bytes(length/8);fill(raw);
      return makeKey(describe(name,given,length),raw,extractable,usages);
    }
    async sign(algorithm,key,data){
      const {name}=normal(algorithm),found=use(key,name,'sign');
      return (await hmac(hashes[found.algorithm.hash.name],found.raw,bytes(data))).buffer;
    }
    async verify(algorithm,key,signature,data){
      const {name}=normal(algorithm),found=use(key,name,'verify'),given=bytes(signature,'signature');
      const expected=await hmac(hashes[found.algorithm.hash.name],found.raw,bytes(data));
      let difference=given.length^expected.length;
      for(let i=0;i<expected.length;i++)difference|=expected[i]^given[i];
      return difference===0;
    }
    async encrypt(algorithm,key,data){const {name,given}=normal(algorithm);return (await crypt(name,given,use(key,name,'encrypt').raw,bytes(data),true)).buffer;}
    async decrypt(algorithm,key,data){const {name,given}=normal(algorithm);return (await crypt(name,given,use(key,name,'decrypt').raw,bytes(data),false)).buffer;}
    async deriveBits(algorithm,key,length=null){const {name,given}=normal(algorithm);return (await derive(name,given,key,length,'deriveBits')).buffer;}
    async deriveKey(algorithm,key,derived,extractable,usages){
      const {name,given}=normal(algorithm),wanted=normal(derived);
      const raw=await derive(name,given,key,keyBits(wanted.name,wanted.given),'deriveKey');
      return importRaw('raw',raw,wanted.name,wanted.given,extractable,usages);
    }
    async wrapKey(format,key,wrapping,algorithm){
      const {name,given}=normal(algorithm),found=use(wrapping,name,'wrapKey'),value=exported(String(format),key);
      let raw=value;
      if(format==='jwk'){const text=stringify(value);raw=new Bytes(text.length);for(let i=0;i<text.length;i++)raw[i]=text.charCodeAt(i);}
      return (await crypt(name,given,found.raw,bytes(raw),true)).buffer;
    }
    async unwrapKey(format,wrapped,unwrapping,algorithm,keyAlgorithm,extractable,usages){
      const {name,given}=normal(algorithm),found=use(unwrapping,name,'unwrapKey'),wanted=normal(keyAlgorithm);
      let data=await crypt(name,given,found.raw,bytes(wrapped),false);
      if(format==='jwk'){let text='';for(const byte of data)text+=String.fromCharCode(byte);try{data=parseJson(text);}catch{fail('DataError','Invalid wrapped key');}}
      return importRaw(String(format),data,wanted.name,wanted.given,extractable,usages);
    }
  }
  for(const type of [CryptoKey,SubtleCrypto])Object.defineProperty(type.prototype,Symbol.toStringTag,{value:type.name,configurable:true});
  return {CryptoKey,SubtleCrypto,subtle:new SubtleCrypto(token),setLater(value){later=value;}};
})
