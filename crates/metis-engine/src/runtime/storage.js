// In-memory stores. They start with what the broker kept for this origin and report what
// changed; there is no disk access or profile binding here.
((adapters)=>{
  'use strict';
  const {Event,dispatch,PrivateMap,PrivateWeakMap,domString,DOMException,initial}=adapters;
  const wellFormed=String.prototype.toWellFormed,createObject=Object.create,defineProperty=Object.defineProperty,objectKeys=Object.keys;
  const stringify=JSON.stringify,apply=Reflect.apply,arrayPush=Array.prototype.push;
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
      if(old===value)return;
      state.data.set(name,value);state.chars=next;state.changed.set(name,value);
    }
    removeItem(name){
      if(arguments.length<1)throw new TypeError('removeItem requires a key');
      const state=storageState(this);name=domString(name);
      if(state.data.has(name)){state.chars-=name.length+state.data.get(name).length;state.data.delete(name);state.changed.set(name,null);}
    }
    clear(){
      const state=storageState(this);
      if(!state.data.size)return;
      state.data.clear();state.chars=0;state.changed.clear();state.cleared=true;
    }
  }
  Object.defineProperty(Storage.prototype,Symbol.toStringTag,{value:'Storage',configurable:true});
  function storageState(receiver){
    const state=storageStates.get(receiver);
    if(!state)throw new TypeError('Illegal invocation');
    return state;
  }
  function makeStorage(entries){
    const state={data:PrivateMap(),chars:0,changed:PrivateMap(),cleared:false};
    for(const name of objectKeys(entries)){state.data.set(name,entries[name]);state.chars+=name.length+entries[name].length;}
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
  const localStorageObject=makeStorage(initial.local),sessionStorageObject=makeStorage(initial.session);
  class StorageEvent extends Event {
    constructor(type,init={}){
      super(type,init);
      const nullable=v=>v==null?null:domString(v);
      defineProperty(this,'key',{value:nullable(init.key),enumerable:true});
      defineProperty(this,'oldValue',{value:nullable(init.oldValue),enumerable:true});
      defineProperty(this,'newValue',{value:nullable(init.newValue),enumerable:true});
      defineProperty(this,'url',{value:init.url===undefined?'':domString(init.url),enumerable:true});
      defineProperty(this,'storageArea',{value:init.storageArea??null,enumerable:true});
    }
  }
  globalThis.StorageEvent=StorageEvent;
  globalThis.Storage=Storage;
  Object.defineProperty(globalThis,'localStorage',{get:()=>localStorageObject,enumerable:true,configurable:true});
  Object.defineProperty(globalThis,'sessionStorage',{get:()=>sessionStorageObject,enumerable:true,configurable:true});
  // Page code can patch every prototype, so the report is built from own properties of
  // objects without one. The wire carries no lone surrogates.
  function take(storage){
    const state=storageStates.get(storage),entries=createObject(null),report=createObject(null);
    state.changed.forEach((value,name)=>{
      defineProperty(entries,apply(wellFormed,name,[]),{value:value===null?null:apply(wellFormed,value,[]),enumerable:true,configurable:true,writable:true});
    });
    report.cleared=state.cleared;report.entries=entries;
    state.changed.clear();state.cleared=false;
    return report;
  }
  const queue=createObject(null);
  let cursor=0,end=0;
  return {
    pending(){return cursor<end;},
    tick(){
      if(cursor>=end)return;
      const init=queue[cursor];
      delete queue[cursor++];
      if(cursor===end)cursor=end=0;
      dispatch(globalThis,new StorageEvent('storage',init));
    },
    // Preserve references held by the page. A broker refresh is never a page write.
    refresh(entries,source,cleared){
      const state=storageStates.get(localStorageObject);
      if(state.cleared || state.changed.size)throw new Error('Pending storage changes');
      const names=objectKeys(entries),data=PrivateMap();
      let chars=0;
      for(let i=0;i<names.length;i++){
        const name=names[i],value=entries[name];
        data.set(name,value);
        chars+=name.length+value.length;
      }
      // A paused realm observes the net difference at resume, not intermediate writes.
      if(source){
        const add=(key,oldValue,newValue)=>{
          if(end>=2*STORAGE_KEY_LIMIT+1)return;
          const init=createObject(null);
          init.key=key;init.oldValue=oldValue;init.newValue=newValue;
          init.storageArea=localStorageObject;init.url=source;
          queue[end++]=init;
        };
        if(cleared && state.data.size)add(null,null,null);
        if(!cleared)state.data.forEach((old,key)=>{if(!data.has(key))add(key,old,null);});
        data.forEach((value,key)=>{
          const old=cleared?null:(state.data.get(key)??null);
          if(old!==value)add(key,old,value);
        });
      }
      state.data=data;
      state.chars=chars;
    },
    take(databases,cookies){
      const local=storageStates.get(localStorageObject),session=storageStates.get(sessionStorageObject);
      if(databases===null && !cookies.length && !local.cleared && !session.cleared && !local.changed.size && !session.changed.size)return null;
      const report=createObject(null);report.databases=databases;report.cookies=cookies;report.local=take(localStorageObject);report.session=take(sessionStorageObject);
      return stringify(report);
    },
  };
})
