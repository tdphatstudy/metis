// Document-local stores. No shared state, disk access or profile bindings.
((adapters)=>{
  'use strict';
  const {PrivateMap,PrivateWeakMap,domString,DOMException}=adapters;
  const apply=Reflect.apply,arrayPush=Array.prototype.push;
  const STORAGE_KEY_LIMIT=1024,STORAGE_CHAR_LIMIT=1048576;
  const storageStates=PrivateWeakMap();
  class Storage {
    constructor(){throw new TypeError('Illegal constructor');}
    get length(){return storageState(this).data.size;}
    key(index){
      const state=storageState(this);index=Number(index)>>>0;let at=0,found=null;
      state.data.forEach((value,name)=>{if(at++===index)found=name;});
      return found;
    }
    getItem(name){
      if(arguments.length<1)throw new TypeError('getItem requires a key');
      const state=storageState(this);name=domString(name);
      return state.data.has(name)?state.data.get(name):null;
    }
    setItem(name,value){
      if(arguments.length<2)throw new TypeError('setItem requires a key and a value');
      const state=storageState(this);name=domString(name);value=domString(value);
      const old=state.data.has(name)?state.data.get(name):null;
      const next=state.chars-(old===null?0:name.length+old.length)+name.length+value.length;
      if(next>STORAGE_CHAR_LIMIT || old===null && state.data.size>=STORAGE_KEY_LIMIT)throw new DOMException('Storage quota exceeded','QuotaExceededError');
      state.data.set(name,value);state.chars=next;
    }
    removeItem(name){
      if(arguments.length<1)throw new TypeError('removeItem requires a key');
      const state=storageState(this);name=domString(name);
      if(state.data.has(name)){state.chars-=name.length+state.data.get(name).length;state.data.delete(name);}
    }
    clear(){const state=storageState(this);state.data.clear();state.chars=0;}
  }
  Object.defineProperty(Storage.prototype,Symbol.toStringTag,{value:'Storage',configurable:true});
  function storageState(receiver){
    const state=storageStates.get(receiver);
    if(!state)throw new TypeError('Illegal invocation');
    return state;
  }
  function makeStorage(){
    const state={data:PrivateMap(),chars:0};
    const target=Object.create(Storage.prototype);
    const proxy=new Proxy(target,{
      get(object,key,receiver){
        if(typeof key==='symbol' || key in Storage.prototype)return Reflect.get(object,key,receiver);
        return state.data.has(key)?state.data.get(key):undefined;
      },
      set(object,key,value){
        if(typeof key==='symbol')return false;
        if(key in Storage.prototype)return false;
        Storage.prototype.setItem.call(proxy,key,value);return true;
      },
      deleteProperty(object,key){if(typeof key==='string')Storage.prototype.removeItem.call(proxy,key);return true;},
      has(object,key){return typeof key==='string'?(key in Storage.prototype || state.data.has(key)):Reflect.has(object,key);},
      ownKeys(){const keys=[];state.data.forEach((value,name)=>{apply(arrayPush,keys,[name]);});return keys;},
      getOwnPropertyDescriptor(object,key){
        if(typeof key==='string' && state.data.has(key))return {value:state.data.get(key),writable:true,enumerable:true,configurable:true};
        return undefined;
      },
      defineProperty(){return false;},
    });
    storageStates.set(proxy,state);
    return proxy;
  }
  const localStorageObject=makeStorage(),sessionStorageObject=makeStorage();
  globalThis.Storage=Storage;
  Object.defineProperty(globalThis,'localStorage',{get:()=>localStorageObject,enumerable:true,configurable:true});
  Object.defineProperty(globalThis,'sessionStorage',{get:()=>sessionStorageObject,enumerable:true,configurable:true});
})
