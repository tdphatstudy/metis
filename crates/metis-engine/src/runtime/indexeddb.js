// A single document executes database tasks serially. A transaction operates
// on a private copy and publishes it only when all its requests have drained.
((events,DOMException,initial)=>{
  'use strict';
  const {EventTarget,Event,dispatchTrusted:dispatch,defineHandlers}=events;
  const parse=JSON.parse,stringify=JSON.stringify,create=Object.create,keys=Object.keys;
  const define=Object.defineProperty,has=Object.hasOwn;
  const error=name=>new DOMException(name,name);
  const fail=name=>{throw error(name);};
  const emit=(target,type,extras={},cancelable=false)=>{
    const event=new Event(type,{cancelable});
    for(const key of keys(extras))define(event,key,{value:extras[key]});
    return dispatch(target,event);
  };
  const copy=value=>parse(stringify(value));
  const dict=()=>create(null);
  function decode(text){
    const data=dict();
    if(text)try{
      const raw=parse(text);
      for(const name of keys(raw)){
        const db=raw[name];
        if(!Number.isSafeInteger(db.version)||db.version<1||!db.stores)continue;
        data[name]=db;
      }
    }catch{}
    return data;
  }
  let data=decode(initial),snapshot=initial||'',dirty=false;
  function publish(name,db){
    const next=Object.assign(dict(),data);
    if(db)next[name]=db;else delete next[name];
    const text=keys(next).length?stringify(next):'';
    // Conservative UTF-8 upper bound fits the broker's 256 KiB area.
    if(text.length>87000)fail('QuotaExceededError');
    data=next;snapshot=text;dirty=true;
  }
  const queue=dict();
  let start=0,end=0,active=null;
  function enqueue(job){
    if(end-start>=128)fail('QuotaExceededError');
    queue[end++]=job;
  }
  class IDBRequest extends EventTarget {
    constructor(source=null,transaction=null){
      super();this.source=source;this.transaction=transaction;
      this.readyState='pending';this.result=undefined;this.error=null;
    }
  }
  class IDBOpenDBRequest extends IDBRequest {}
  defineHandlers(IDBRequest.prototype,['success','error']);
  defineHandlers(IDBOpenDBRequest.prototype,['blocked','upgradeneeded']);
  function success(request,value){
    request.result=value;request.readyState='done';emit(request,'success');
  }
  function failure(request,reason){
    request.readyState='done';request.result=undefined;request.error=reason;
    return emit(request,'error',{},true);
  }
  const names=items=>{
    const list=items.sort();
    define(list,'contains',{value:name=>list.includes(String(name))});
    define(list,'item',{value:i=>list[i]??null});
    return list;
  };
  const transactions=new WeakMap(),connections=new WeakMap(),objects=new WeakMap();
  function state(transaction){
    const tx=transactions.get(transaction);
    if(!tx||tx.done||tx.abort)fail('TransactionInactiveError');
    return tx;
  }
  class IDBTransaction extends EventTarget {
    constructor(db,mode,scope,open){
      super();
      this.db=db;this.mode=mode;this.error=null;
      this.objectStoreNames=names(scope);
      const tx={owner:this,name:connections.get(db).name,mode,scope:new Set(scope),open,
        jobs:[],index:0,done:false,abort:false,working:null};
      transactions.set(this,tx);
      if(!open)enqueue(()=>{active=tx;tx.working=copy(data[tx.name]);});
    }
    objectStore(name){
      const tx=state(this);name=String(name);
      if(!tx.scope.has(name))fail('NotFoundError');
      return new IDBObjectStore(this,name);
    }
    abort(){state(this).abort=true;}
  }
  defineHandlers(IDBTransaction.prototype,['complete','abort','error']);
  function keyOf(value){
    if(typeof value!=='string'&&!Number.isFinite(value))fail('DataError');
    return stringify(value);
  }
  function request(store,write,fn){
    const {transaction,name}=objects.get(store),tx=state(transaction);
    if(write&&tx.mode==='readonly')fail('ReadOnlyError');
    if(tx.jobs.length>=1024)fail('QuotaExceededError');
    const req=new IDBRequest(store,transaction);
    tx.jobs.push({req,fn:()=>fn(tx.working.stores[name])});
    return req;
  }
  function put(store,value,key,unique){
    const encoded=stringify(value,(_,v)=>{
      if(v===undefined||typeof v==='function'||typeof v==='symbol'||typeof v==='bigint'||
          typeof v==='number'&&!Number.isFinite(v))fail('DataCloneError');
      return v;
    });
    if(encoded.length>87000)fail('QuotaExceededError');
    const field=objects.get(store).keyPath;
    if(field!==null){
      if(key!==undefined)fail('DataError');
      key=value?.[field];
    }
    const k=keyOf(key);
    return request(store,true,s=>{
      if(unique&&has(s.rows,k))fail('ConstraintError');
      s.rows[k]=encoded;return key;
    });
  }
  class IDBObjectStore {
    constructor(transaction,name){
      const tx=state(transaction);
      this.transaction=transaction;this.name=name;
      this.keyPath=(tx.working||data[tx.name]).stores[name].keyPath;
      objects.set(this,{transaction,name,keyPath:this.keyPath});
    }
    put(value,key){return put(this,value,key,false);}
    add(value,key){return put(this,value,key,true);}
    get(key){const k=keyOf(key);return request(this,false,s=>has(s.rows,k)?parse(s.rows[k]):undefined);}
    delete(key){const k=keyOf(key);return request(this,true,s=>{delete s.rows[k];});}
    clear(){return request(this,true,s=>{s.rows=dict();});}
    count(key){return request(this,false,s=>key===undefined?keys(s.rows).length:Number(has(s.rows,keyOf(key))));}
    getAll(query,count){
      if(query!=null)fail('NotSupportedError');
      return request(this,false,s=>keys(s.rows).sort((a,b)=>compare(parse(a),parse(b)))
        .slice(0,count||undefined).map(k=>parse(s.rows[k])));
    }
  }
  class IDBDatabase extends EventTarget {
    constructor(name,version){
      super();this.name=name;this.version=version;
      connections.set(this,{name,version,closed:false,upgrade:null});
    }
    get objectStoreNames(){
      const c=connections.get(this);
      return names(keys((c.upgrade?.working||data[c.name])?.stores||{}));
    }
    createObjectStore(name,options={}){
      const tx=connections.get(this).upgrade;
      if(!tx||tx.done)fail('InvalidStateError');
      name=String(name);
      if(options.autoIncrement||Array.isArray(options.keyPath))fail('NotSupportedError');
      if(has(tx.working.stores,name))fail('ConstraintError');
      define(tx.working.stores,name,{value:{keyPath:options.keyPath??null,rows:dict()},enumerable:true,configurable:true});
      tx.scope.add(name);tx.owner.objectStoreNames=this.objectStoreNames;
      return tx.owner.objectStore(name);
    }
    deleteObjectStore(name){
      const tx=connections.get(this).upgrade;
      if(!tx||tx.done)fail('InvalidStateError');
      name=String(name);
      if(!tx.scope.delete(name))fail('NotFoundError');
      delete tx.working.stores[name];tx.owner.objectStoreNames=this.objectStoreNames;
    }
    transaction(storeNames,mode='readonly'){
      const c=connections.get(this);
      if(c.closed||c.upgrade||data[c.name]?.version!==c.version)fail('InvalidStateError');
      if(!['readonly','readwrite'].includes(mode))throw new TypeError('Transaction mode');
      const scope=typeof storeNames==='string'?[storeNames]:Array.from(storeNames,String);
      if(!scope.length)fail('InvalidAccessError');
      for(const key of scope)if(!has(data[c.name].stores,key))fail('NotFoundError');
      return new IDBTransaction(this,mode,scope);
    }
    close(){connections.get(this).closed=true;}
  }
  defineHandlers(IDBDatabase.prototype,['abort','error','versionchange','close']);
  function compare(a,b){
    keyOf(a);keyOf(b);
    if(typeof a!==typeof b)return typeof a==='number'?-1:1;
    return a<b?-1:a>b?1:0;
  }
  class IDBFactory {
    cmp(a,b){return compare(a,b);}
    open(name,version){
      name=String(name);
      if(version!==undefined&&(!Number.isSafeInteger(version)||version<1))throw new TypeError('Invalid database version');
      const req=new IDBOpenDBRequest();
      enqueue(()=>{
        const old=data[name],oldVersion=old?.version||0,newVersion=version??(oldVersion||1);
        if(newVersion<oldVersion)return failure(req,error('VersionError'));
        const db=new IDBDatabase(name,newVersion);
        if(newVersion===oldVersion)return success(req,db);
        const transaction=new IDBTransaction(db,'versionchange',keys(old?.stores||{}),req);
        const tx=transactions.get(transaction);
        tx.working={version:newVersion,stores:old?copy(old.stores):dict()};
        active=tx;connections.get(db).upgrade=tx;
        req.result=db;req.transaction=transaction;req.readyState='done';
        emit(req,'upgradeneeded',{oldVersion,newVersion});
      });
      return req;
    }
    deleteDatabase(name){
      name=String(name);
      const req=new IDBOpenDBRequest();
      enqueue(()=>{publish(name,null);success(req,undefined);});
      return req;
    }
    databases(){return Promise.resolve(keys(data).map(name=>({name,version:data[name].version})));}
  }
  function finish(tx,reason){
    active=null;tx.done=true;
    const owner=tx.owner;
    if(tx.open){connections.get(owner.db).upgrade=null;tx.open.transaction=null;}
    if(!reason&&tx.mode!=='readonly'){
      try{publish(tx.name,tx.working);}catch(e){reason=e;}
    }
    if(reason){
      owner.error=reason;
      for(let i=tx.index;i<tx.jobs.length;i++)failure(tx.jobs[i].req,error('AbortError'));
      emit(owner,'abort');
      if(tx.open)failure(tx.open,reason);
    }else{
      emit(owner,'complete');
      if(tx.open)success(tx.open,owner.db);
    }
  }
  Object.assign(globalThis,{IDBFactory,IDBDatabase,IDBRequest,IDBOpenDBRequest,IDBTransaction,
    IDBObjectStore,indexedDB:new IDBFactory()});
  return {
    tick(){
      if(!active&&start<end){
        const job=queue[start];delete queue[start++];
        if(start===end)start=end=0;
        job();return;
      }
      const tx=active;if(!tx)return;
      if(tx.abort)return finish(tx,error('AbortError'));
      if(tx.index===tx.jobs.length)return finish(tx);
      const job=tx.jobs[tx.index++];
      try{success(job.req,job.fn());}
      catch(e){if(failure(job.req,e))finish(tx,e);}
    },
    pending(){return !!active||start<end;},
    take(){if(!dirty)return null;dirty=false;return snapshot;},
    refresh(text){
      if(text===snapshot)return;
      if(active)active.abort=true;
      data=decode(text);snapshot=text;dirty=false;
    }
  };
})
