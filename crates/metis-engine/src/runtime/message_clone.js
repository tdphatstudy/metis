((DOMException, adapters) => {
  'use strict';
  const apply=Reflect.apply, define=Object.defineProperty, create=Object.create, keys=Object.keys, proto=Object.getPrototypeOf;
  const NativeArray=Array, isArray=Array.isArray, NativeMap=Map, NativeSet=Set, NativeWeakMap=WeakMap;
  const objectPrototype=Object.prototype;
  const mapPrototype=Map.prototype, setPrototype=Set.prototype, datePrototype=Date.prototype, regexpPrototype=RegExp.prototype;
  const NativeDate=Date, NativeRegExp=RegExp, NativeBuffer=ArrayBuffer, NativeBytes=Uint8Array, NativeView=DataView;
  const bufferPrototype=ArrayBuffer.prototype, viewPrototype=DataView.prototype;
  const bufferLength=Object.getOwnPropertyDescriptor(bufferPrototype,'byteLength').get;
  const resizable=Object.getOwnPropertyDescriptor(bufferPrototype,'resizable')?.get;
  const mapEach=Map.prototype.forEach, mapSet=Map.prototype.set, setEach=Set.prototype.forEach, setAdd=Set.prototype.add;
  const mapSize=Object.getOwnPropertyDescriptor(mapPrototype,'size').get, setSize=Object.getOwnPropertyDescriptor(setPrototype,'size').get;
  const weakGet=WeakMap.prototype.get, weakSet=WeakMap.prototype.set;
  const dateTime=Date.prototype.getTime, regexpSource=Object.getOwnPropertyDescriptor(regexpPrototype,'source').get;
  const byteSet=Uint8Array.prototype.set, isView=ArrayBuffer.isView, nativeString=String, integer=Number.isInteger;
  const typedPrototype=proto(Uint8Array.prototype), typedName=Object.getOwnPropertyDescriptor(typedPrototype,Symbol.toStringTag).get;
  const typedBuffer=Object.getOwnPropertyDescriptor(typedPrototype,'buffer').get;
  const typedOffset=Object.getOwnPropertyDescriptor(typedPrototype,'byteOffset').get, typedLength=Object.getOwnPropertyDescriptor(typedPrototype,'length').get;
  const viewBuffer=Object.getOwnPropertyDescriptor(viewPrototype,'buffer').get, viewOffset=Object.getOwnPropertyDescriptor(viewPrototype,'byteOffset').get;
  const viewLength=Object.getOwnPropertyDescriptor(viewPrototype,'byteLength').get;
  const typed={Int8Array,Uint8Array,Uint8ClampedArray,Int16Array,Uint16Array,Int32Array,Uint32Array,Float32Array,Float64Array};
  if(typeof BigInt64Array!=='undefined')typed.BigInt64Array=BigInt64Array;
  if(typeof BigUint64Array!=='undefined')typed.BigUint64Array=BigUint64Array;
  const flags=[];
  for(const [name,flag] of [['hasIndices','d'],['global','g'],['ignoreCase','i'],['multiline','m'],['dotAll','s'],['unicode','u'],['unicodeSets','v'],['sticky','y']]){
    const getter=Object.getOwnPropertyDescriptor(regexpPrototype,name)?.get;if(getter)flags[flags.length]={getter,flag};
  }
  function append(list,value){define(list,list.length,{value,writable:true,enumerable:true,configurable:true});}
  function failure(message){throw new DOMException(message,'DataCloneError');}
  function quota(){throw new DOMException('Message clone size or complexity limit','QuotaExceededError');}
  // `moved` lists [given, taken] pairs of transferred objects: the copy holds the second of each.
  function clone(input,moved){
    const seen=new NativeWeakMap();let bytes=0,objects=0,steps=0;
    function charge(count){bytes+=count;if(bytes>262144)quota();}
    function copy(value,depth){
      if(++steps>65536 || depth>64)quota();
      if(value===null || value===undefined || typeof value==='boolean' || typeof value==='number'){charge(8);return value;}
      if(typeof value==='string'){charge(value.length*2+8);return value;}
      if(typeof value==='bigint'){charge(nativeString(value).length*2+8);return value;}
      if(typeof value!=='object')failure('Message contains an uncloneable value');
      const cached=apply(weakGet,seen,[value]);if(cached!==undefined)return cached;
      if(adapters.isPlatform(value))failure('Platform object cannot be cloned');
      if(++objects>4096)quota();charge(32);
      const prototype=proto(value);let result,record=false;
      if(isArray(value)){
        const length=value.length;if(!integer(length) || length<0 || length>4096)quota();charge(length*8);
        result=new NativeArray(length);
      }else if(prototype===objectPrototype || prototype===null){result=create(objectPrototype);}
      else if(prototype===mapPrototype){
        if(apply(mapSize,value,[])>4096)quota();result=new NativeMap();apply(weakSet,seen,[value,result]);
        const entries=[];apply(mapEach,value,[(item,key)=>append(entries,[key,item])]);
        for(let index=0;index<entries.length;index++)apply(mapSet,result,[copy(entries[index][0],depth+1),copy(entries[index][1],depth+1)]);
        return result;
      }else if(prototype===setPrototype){
        if(apply(setSize,value,[])>4096)quota();result=new NativeSet();apply(weakSet,seen,[value,result]);
        const entries=[];apply(setEach,value,[item=>append(entries,item)]);
        for(let index=0;index<entries.length;index++)apply(setAdd,result,[copy(entries[index],depth+1)]);
        return result;
      }else if(prototype===datePrototype){result=new NativeDate(apply(dateTime,value,[]));}
      else if(prototype===regexpPrototype){
        let options='';for(let index=0;index<flags.length;index++)if(apply(flags[index].getter,value,[]))options+=flags[index].flag;
        const source=apply(regexpSource,value,[]);charge(source.length*2+options.length*2);
        result=new NativeRegExp(source,options);
      }else if(prototype===bufferPrototype){
        if(resizable && apply(resizable,value,[]))throw new DOMException('Resizable message buffers are unsupported','NotSupportedError');
        const size=apply(bufferLength,value,[]);charge(size);result=new NativeBuffer(size);
        try{apply(byteSet,new NativeBytes(result),[new NativeBytes(value)]);}catch(_){failure('Detached message buffer');}
      }else if(isView(value)){
        const name=apply(typedName,value,[]);
        if(name!==undefined){
          const Type=typed[name];if(!Type || prototype!==Type.prototype)throw new DOMException('Message view subclass is unsupported','NotSupportedError');
          const buffer=copy(apply(typedBuffer,value,[]),depth+1);
          result=new Type(buffer,apply(typedOffset,value,[]),apply(typedLength,value,[]));
        }else{
          if(prototype!==viewPrototype)throw new DOMException('Message view subclass is unsupported','NotSupportedError');
          result=new NativeView(copy(apply(viewBuffer,value,[]),depth+1),apply(viewOffset,value,[]),apply(viewLength,value,[]));
        }
      }else{
        // Only own enumerable data survives. Never read a class constructor,
        // invoke its methods or install its prototype on the receiver.
        let hops=0;
        for(let base=prototype;base!==null && base!==objectPrototype;base=proto(base)){
          if(++hops>64 || ++steps>65536)quota();
          if(adapters.isPlatformPrototype(base))
            throw new DOMException('Message object type is outside the supported clone subset','NotSupportedError');
        }
        record=true;result=create(objectPrototype);
      }
      apply(weakSet,seen,[value,result]);
      if(record || prototype===objectPrototype || prototype===null || isArray(value)){
        const names=keys(value);
        for(let index=0;index<names.length;index++){
          const name=names[index];charge(name.length*2+8);
          define(result,name,{value:copy(value[name],depth+1),writable:true,enumerable:true,configurable:true});
        }
      }
      return result;
    }
    // A buffer is copied before anything is taken from the sender, so a refused message leaves it whole.
    if(moved)for(let index=0;index<moved.length;index++){
      const pair=moved[index];
      if(pair.taken===undefined)pair.taken=copy(pair.given,0);
      else apply(weakSet,seen,[pair.given,pair.taken]);
    }
    const value=copy(input,0);return {value,bytes};
  }
  return clone;
})
