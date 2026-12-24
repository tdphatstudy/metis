// IndexedDB for the one document of this realm. Transactions run one after another.
// A write transaction edits the live tables; an abort drops them and the next reader
// rebuilds them from the last committed text, which is also what the broker files.
((events,DOMException,initial,clone)=>{
  'use strict';
  const {EventTarget,Event,dispatchTrusted:dispatch,defineHandlers}=events;
  const parse=JSON.parse,stringify=JSON.stringify,create=Object.create,keys=Object.keys;
  const define=Object.defineProperty,has=Object.hasOwn,isArray=Array.isArray,finite=Number.isFinite;
  const floor=Math.floor,isView=ArrayBuffer.isView,codeUnit=String.prototype.charCodeAt,apply=Reflect.apply;
  // The broker keeps 256 KiB per origin, counted in UTF-8 bytes.
  const MAX_BYTES=262144,MAX_JOBS=8192,MAX_QUEUE=128,MAX_DEPTH=64;
  const error=(name,message=name)=>new DOMException(message,name);
  const fail=(name,message)=>{throw error(name,message);};
  const dict=()=>create(null);
  const illegal=()=>{throw new TypeError('Illegal constructor');};
  const token={};

  // ---- Keys. A key is held as JSON-ready data: numbers and strings as they are, dates as
  // {d}, infinities as {n}, bytes as {b} in hexadecimal and arrays of these.
  const HEX=[];for(let i=0;i<256;i++)HEX[i]=(i<16?'0':'')+i.toString(16);
  function hex(value){
    const bytes=isView(value)?new Uint8Array(value.buffer,value.byteOffset,value.byteLength):new Uint8Array(value);
    if(bytes.length>MAX_BYTES)fail('QuotaExceededError');
    let text='';for(let i=0;i<bytes.length;i++)text+=HEX[bytes[i]];
    return text;
  }
  function bytes(text){
    const result=new Uint8Array(text.length/2);
    for(let i=0;i<result.length;i++)result[i]=parseInt(text.slice(i*2,i*2+2),16);
    return result.buffer;
  }
  function toKey(value,depth=0){
    if(depth>MAX_DEPTH)fail('DataError','Key nesting limit');
    if(typeof value==='string')return value;
    if(typeof value==='number'){
      if(value!==value)fail('DataError','NaN is not a valid key');
      return finite(value)?value+0:{n:value>0?1:-1};
    }
    if(value instanceof Date){
      const time=value.getTime();
      if(time!==time)fail('DataError','Invalid date key');
      return {d:time};
    }
    if(value instanceof ArrayBuffer||isView(value))return {b:hex(value)};
    if(isArray(value)){
      const result=[];
      for(let i=0;i<value.length;i++){
        if(!has(value,i))fail('DataError','Array keys cannot have holes');
        result[i]=toKey(value[i],depth+1);
      }
      return result;
    }
    fail('DataError','The value is not a valid key');
  }
  function fromKey(key){
    if(typeof key!=='object')return key;
    if(isArray(key))return key.map(fromKey);
    if(has(key,'d'))return new Date(key.d);
    if(has(key,'n'))return key.n*Infinity;
    return bytes(key.b);
  }
  // Numbers sort before dates, then strings, bytes and arrays.
  const rank=key=>typeof key==='number'||has(key,'n')?0:typeof key==='string'?2:isArray(key)?4:has(key,'d')?1:3;
  const scalar=key=>typeof key!=='object'?key:has(key,'n')?key.n*Infinity:has(key,'d')?key.d:key.b;
  function compare(a,b){
    const left=rank(a),right=rank(b);
    if(left!==right)return left<right?-1:1;
    if(left===4){
      for(let i=0;i<a.length&&i<b.length;i++){const order=compare(a[i],b[i]);if(order)return order;}
      return a.length-b.length<0?-1:a.length>b.length?1:0;
    }
    const x=scalar(a),y=scalar(b);
    return x<y?-1:x>y?1:0;
  }

  // ---- Values. Plain JSON data stays readable; anything else becomes {"$":type,"v":data}.
  const views=dict();
  for(const Type of [Int8Array,Uint8Array,Uint8ClampedArray,Int16Array,Uint16Array,Int32Array,Uint32Array,
    Float32Array,Float64Array,BigInt64Array,BigUint64Array,DataView])views[Type.name]=Type;
  function pack(value,depth=0){
    // The clone keeps cycles, which this text form cannot.
    if(depth>MAX_DEPTH)fail('DataCloneError','The value is cyclic or too deep');
    const wrap=(type,data)=>({$:type,v:data});
    if(value===null||typeof value==='string'||typeof value==='boolean')return value;
    if(value===undefined)return wrap('u');
    if(typeof value==='number')return finite(value)&&!Object.is(value,-0)?value:wrap('n',Object.is(value,-0)?'-0':String(value));
    if(typeof value==='bigint')return wrap('i',String(value));
    const next=item=>pack(item,depth+1);
    if(isArray(value)){
      const result=[];
      for(let i=0;i<value.length;i++)result[i]=next(value[i]);
      return result;
    }
    if(value instanceof Date)return wrap('d',finite(value.getTime())?value.getTime():null);
    if(value instanceof RegExp)return wrap('r',[value.source,value.flags]);
    if(value instanceof Map)return wrap('m',Array.from(value,pair=>[next(pair[0]),next(pair[1])]));
    if(value instanceof Set)return wrap('s',Array.from(value,next));
    if(value instanceof ArrayBuffer)return wrap('b',hex(value));
    if(isView(value))return wrap('v',[value[Symbol.toStringTag],hex(value)]);
    const result=dict();
    for(const name of keys(value))result[name]=next(value[name]);
    return has(result,'$')?wrap('o',result):result;
  }
  function unpack(value){
    if(value===null||typeof value!=='object')return value;
    if(isArray(value)){for(let i=0;i<value.length;i++)value[i]=unpack(value[i]);return value;}
    const plain=source=>{
      for(const name of keys(source)){
        const item=source[name];
        if(item!==null&&typeof item==='object')define(source,name,{value:unpack(item),writable:true,enumerable:true,configurable:true});
      }
      return source;
    };
    if(!has(value,'$'))return plain(value);
    const data=value.v;
    switch(value.$){
      case 'u':return undefined;
      case 'n':return Number(data);
      case 'i':return BigInt(data);
      case 'd':return new Date(data===null?NaN:data);
      case 'r':return new RegExp(data[0],data[1]);
      case 'm':return new Map(data.map(pair=>[unpack(pair[0]),unpack(pair[1])]));
      case 's':return new Set(data.map(unpack));
      case 'b':return bytes(data);
      case 'v':return new views[data[0]](bytes(data[1]));
      default:return plain(data);
    }
  }

  // ---- Key paths.
  const identifier=/^[\p{ID_Start}$_][\p{ID_Continue}$\u200C\u200D]*$/u;
  function toPath(path){
    const one=text=>{
      text=String(text);
      if(text!=='')for(const part of text.split('.'))if(!identifier.test(part))fail('SyntaxError','Invalid key path');
      return text;
    };
    if(!isArray(path))return one(path);
    if(!path.length)fail('SyntaxError','Invalid key path');
    return path.map(one);
  }
  const showPath=path=>isArray(path)?path.slice():path;
  // undefined when the path leads nowhere.
  function follow(value,path){
    if(path==='')return value;
    for(const part of path.split('.')){
      if(typeof value==='string'&&part==='length'){value=value.length;continue;}
      if(value===null||typeof value!=='object'||!has(value,part))return undefined;
      value=value[part];
    }
    return value;
  }
  function extract(value,path){
    if(!isArray(path))return follow(value,path);
    const result=[];
    for(let i=0;i<path.length;i++){
      result[i]=follow(value,path[i]);
      if(result[i]===undefined)return undefined;
    }
    return result;
  }
  function inject(value,path,key){
    const parts=path.split('.'),last=parts.pop();
    for(const part of parts){
      if(!has(value,part))define(value,part,{value:{},writable:true,enumerable:true,configurable:true});
      value=value[part];
    }
    define(value,last,{value:key,writable:true,enumerable:true,configurable:true});
  }
  function injectable(value,path){
    if(value===null||typeof value!=='object')return false;
    const parts=path.split('.');parts.pop();
    for(const part of parts){
      if(!has(value,part))return true;
      value=value[part];
      if(value===null||typeof value!=='object')return false;
    }
    return true;
  }

  // ---- Tables. `rows` maps the text of a primary key to the text of its value. `order` and
  // each index list are sorted by key, then by primary key.
  function record(key,primary,id){return {key,primary,id};}
  const byRecord=(a,b)=>compare(a.key,b.key)||compare(a.primary,b.primary);
  // First position whose record is not before `wanted`.
  function seek(list,wanted){
    let low=0,high=list.length;
    while(low<high){const middle=(low+high)>>1;if(byRecord(list[middle],wanted)<0)low=middle+1;else high=middle;}
    return low;
  }
  // First position whose record is after `wanted`.
  function past(list,wanted){
    const at=seek(list,wanted);
    return at<list.length&&byRecord(list[at],wanted)===0?at+1:at;
  }
  // First position whose key is at least `key`, or above it.
  function seekKey(list,key,above){
    let low=0,high=list.length;
    while(low<high){
      const middle=(low+high)>>1,order=compare(list[middle].key,key);
      if(order<0||above&&order===0)low=middle+1;else high=middle;
    }
    return low;
  }
  function insert(list,item){
    const last=list.length;
    // Rows mostly arrive in key order.
    if(!last||byRecord(list[last-1],item)<0)list.push(item);
    else list.splice(seek(list,item),0,item);
  }
  function indexKeys(index,value){
    const raw=extract(value,index.keyPath);
    if(raw===undefined)return [];
    if(index.multi&&isArray(raw)){
      const seen=[];
      for(const item of raw){
        let key;try{key=toKey(item);}catch{continue;}
        if(!seen.some(other=>compare(other,key)===0))seen.push(key);
      }
      return seen;
    }
    try{return [toKey(raw)];}catch{return [];}
  }
  function build(store,index){
    index.list=[];
    for(const row of store.order)
      for(const key of indexKeys(index,unpack(parse(store.rows.get(row.id)))))index.list.push(record(key,row.key,row.id));
    index.list.sort(byRecord);
    if(index.unique)for(let i=1;i<index.list.length;i++)
      if(compare(index.list[i-1].key,index.list[i].key)===0)fail('ConstraintError','The index would hold a key twice');
  }
  const emptyStore=(keyPath,auto)=>({keyPath,auto,rows:new Map(),order:[],indexes:new Map()});
  function open(raw){
    const db={version:raw.version,stores:new Map()};
    for(const name of keys(raw.stores)){
      const source=raw.stores[name],store=emptyStore(source.keyPath??null,source.auto??0);
      for(const id of keys(source.rows)){
        const key=parse(id);store.rows.set(id,source.rows[id]);store.order.push(record(key,key,id));
      }
      store.order.sort(byRecord);
      for(const index of keys(source.indexes??{})){
        const {keyPath,unique,multi}=source.indexes[index],table={keyPath,unique:!!unique,multi:!!multi,list:[]};
        build(store,table);store.indexes.set(index,table);
      }
      db.stores.set(name,store);
    }
    return db;
  }
  function close(db){
    const stores=dict();
    for(const [name,store] of db.stores){
      const rows=dict(),indexes=dict();
      for(const [id,value] of store.rows)rows[id]=value;
      for(const [index,{keyPath,unique,multi}] of store.indexes)indexes[index]={keyPath,unique,multi};
      stores[name]={keyPath:store.keyPath,auto:store.auto,rows,indexes};
    }
    return {version:db.version,stores};
  }
  function removeRow(store,row){
    const {id,key}=row,text=store.rows.get(id);
    if(store.indexes.size){
      const value=unpack(parse(text));
      for(const index of store.indexes.values())for(const entry of indexKeys(index,value)){
        const at=seek(index.list,record(entry,key,id));
        if(index.list[at]?.id===id)index.list.splice(at,1);
      }
    }
    store.rows.delete(id);store.order.splice(seek(store.order,row),1);
  }
  function writeRow(store,key,value,text,mustBeNew){
    const id=stringify(key),row=record(key,key,id),exists=store.rows.has(id);
    if(exists&&mustBeNew)fail('ConstraintError','The key already exists');
    const entries=[];
    for(const index of store.indexes.values())for(const entry of indexKeys(index,value)){
      if(index.unique){
        const at=seekKey(index.list,entry,false),found=index.list[at];
        if(found&&found.id!==id&&compare(found.key,entry)===0)fail('ConstraintError','A unique index holds this key');
      }
      entries.push([index,entry]);
    }
    if(exists)removeRow(store,row);
    store.rows.set(id,text);insert(store.order,row);
    for(const [index,entry] of entries)insert(index.list,record(entry,key,id));
  }

  // ---- Committed state.
  let data,live=new Map(),snapshot,dirty=false;
  function load(text){
    data=dict();snapshot=text;live=new Map();
    if(text)try{
      const raw=parse(text);
      for(const name of keys(raw)){
        const db=raw[name];
        if(Number.isSafeInteger(db.version)&&db.version>0&&db.stores)data[name]=db;
      }
    }catch{}
  }
  load(initial||'');
  function database(name){
    let db=live.get(name);
    if(!db&&has(data,name)){db=open(data[name]);live.set(name,db);}
    return db;
  }
  // Stops counting once the text cannot fit.
  function fits(text){
    if(text.length>MAX_BYTES)return false;
    if(text.length*3<=MAX_BYTES)return true;
    let size=text.length;
    for(let i=0;i<text.length&&size<=MAX_BYTES;i++){const code=apply(codeUnit,text,[i]);if(code>127)size+=code>2047?2:1;}
    return size<=MAX_BYTES;
  }
  function publish(name,db){
    const next=Object.assign(dict(),data);
    if(db)next[name]=close(db);else delete next[name];
    const text=keys(next).length?stringify(next):'';
    if(!fits(text))fail('QuotaExceededError','IndexedDB storage limit for this site');
    data=next;snapshot=text;dirty=true;
  }

  // ---- Events. A request is not a tree node, so its events are repeated on the
  // transaction and the database with the request as their target.
  class IDBVersionChangeEvent extends Event {
    constructor(type,options={}){
      super(type,options);
      define(this,'oldVersion',{value:Number(options?.oldVersion??0),enumerable:true});
      define(this,'newVersion',{value:options?.newVersion==null?null:Number(options.newVersion),enumerable:true});
    }
  }
  function emit(path,type,cancelable=false){
    let allowed=true;
    for(const receiver of path){
      const event=new Event(type,{bubbles:path.length>1,cancelable});
      if(receiver!==path[0])define(event,'target',{value:path[0],enumerable:true});
      if(!dispatch(receiver,event))allowed=false;
    }
    return allowed;
  }
  const versionEvent=(target,type,oldVersion,newVersion)=>dispatch(target,new IDBVersionChangeEvent(type,{oldVersion,newVersion}));

  const internals=new WeakMap();
  const state=(object,Type)=>{
    const found=internals.get(object);
    if(!found||!(object instanceof Type))throw new TypeError('Illegal '+Type.name+' invocation');
    return found;
  };
  class IDBRequest extends EventTarget {
    constructor(key,source=null,transaction=null){
      if(key!==token)illegal();
      super();this.source=source;this.transaction=transaction;
      this.readyState='pending';this.result=undefined;this.error=null;
    }
  }
  class IDBOpenDBRequest extends IDBRequest {}
  defineHandlers(IDBRequest.prototype,['success','error']);
  defineHandlers(IDBOpenDBRequest.prototype,['blocked','upgradeneeded']);
  function success(request,value){
    request.result=value;request.error=null;request.readyState='done';emit([request],'success');
  }
  // True when the page did not cancel the error, which then aborts the transaction.
  function failure(request,reason,owner=null){
    request.readyState='done';request.result=undefined;request.error=reason;
    return emit(owner?[request,owner,owner.db]:[request],'error',true);
  }
  function names(items){
    const list=items.sort((a,b)=>a<b?-1:a>b?1:0);
    define(list,'contains',{value:name=>list.includes(String(name))});
    define(list,'item',{value:i=>list[i]??null});
    return list;
  }

  // ---- Queue of whole jobs: opening, deleting and transactions, strictly in order.
  const queue=dict();
  let start=0,end=0,active=null;
  const connected=new Set(),blocked=new Set();
  function enqueue(job){
    if(end-start>=MAX_QUEUE)fail('QuotaExceededError','Too many waiting transactions');
    queue[end++]=job;
  }
  // Runs `next` if every other connection to the database closes when asked. Otherwise
  // `retry` starts over after the last one closes, because the version can differ by then.
  function whenClosed(name,request,oldVersion,newVersion,next,retry){
    const others=()=>{
      const list=[];
      for(const db of connected)if(internals.get(db).name===name)list.push(db);
      return list;
    };
    for(const db of others())if(!internals.get(db).closed)versionEvent(db,'versionchange',oldVersion,newVersion);
    if(!others().length)return next();
    versionEvent(request,'blocked',oldVersion,newVersion);
    // The handler may have closed them.
    if(others().length)blocked.add({name,retry});else next();
  }
  function disconnect(db){
    const connection=internals.get(db);
    connection.closed=true;connected.delete(db);
    for(const other of connected)if(internals.get(other).name===connection.name)return;
    for(const waiting of blocked)if(waiting.name===connection.name){
      blocked.delete(waiting);
      // Ahead of the others: it was asked for first.
      queue[--start]=waiting.retry;
    }
  }

  class IDBTransaction extends EventTarget {
    constructor(key,db,mode,scope,request){
      if(key!==token)illegal();
      super();this.db=db;this.mode=mode;this.error=null;this.durability='default';
      const tx={owner:this,name:internals.get(db).name,mode,scope:new Set(scope),request,
        jobs:[],index:0,done:false,committing:false,reason:null,tables:null,wrote:!!request,stores:new Map()};
      internals.set(this,tx);
      if(!request)enqueue(()=>{active=tx;tx.tables=database(tx.name);if(!tx.tables)tx.reason=error('InvalidStateError');});
    }
    get objectStoreNames(){return names(Array.from(state(this,IDBTransaction).scope));}
    objectStore(name){
      const tx=state(this,IDBTransaction);name=String(name);
      if(tx.done)fail('InvalidStateError','The transaction has finished');
      if(!tx.scope.has(name))fail('NotFoundError','No such object store in this transaction');
      let store=tx.stores.get(name);
      if(!store){store=new IDBObjectStore(token,this,name);tx.stores.set(name,store);}
      return store;
    }
    abort(){
      const tx=state(this,IDBTransaction);
      if(tx.done||tx.reason||tx.committing)fail('InvalidStateError','The transaction has finished');
      tx.reason=error('AbortError');tx.requested=true;
    }
    commit(){usable(this).committing=true;}
  }
  defineHandlers(IDBTransaction.prototype,['complete','abort','error']);
  function usable(transaction){
    const tx=state(transaction,IDBTransaction);
    if(tx.done||tx.reason||tx.committing)fail('TransactionInactiveError','The transaction has finished');
    return tx;
  }
  function submit(tx,request,run){
    if(tx.jobs.length-tx.index>=MAX_JOBS)fail('QuotaExceededError','Too many waiting requests');
    if(tx.index>1024){tx.jobs.splice(0,tx.index);tx.index=0;}
    request.readyState='pending';
    tx.jobs.push({request,run});
    return request;
  }
  // The store behind a handle. Another transaction may have rebuilt the tables since the
  // handle was made, except during an upgrade, which can also delete and recreate a name.
  function tableOf(handle){
    const table=handle.table??handle.tx.tables?.stores.get(handle.name);
    if(!table)fail('InvalidStateError','The object store was deleted');
    return table;
  }
  function ask(handle,source,write,run){
    const tx=usable(handle.tx.owner);
    if(handle.deleted)fail('InvalidStateError','The object store was deleted');
    if(write&&tx.mode==='readonly')fail('ReadOnlyError','The transaction is read-only');
    return submit(tx,new IDBRequest(token,source,tx.owner),()=>{
      if(write)tx.wrote=true;
      return run(tableOf(handle));
    });
  }

  // ---- Ranges.
  class IDBKeyRange {
    constructor(key,lower,upper,lowerOpen,upperOpen){
      if(key!==token)illegal();
      internals.set(this,{lower,upper,lowerOpen,upperOpen});
    }
    get lower(){const {lower}=state(this,IDBKeyRange);return lower===undefined?undefined:fromKey(lower);}
    get upper(){const {upper}=state(this,IDBKeyRange);return upper===undefined?undefined:fromKey(upper);}
    get lowerOpen(){return state(this,IDBKeyRange).lowerOpen;}
    get upperOpen(){return state(this,IDBKeyRange).upperOpen;}
    includes(key){return inside(state(this,IDBKeyRange),toKey(key));}
    static only(value){const key=toKey(value);return new IDBKeyRange(token,key,key,false,false);}
    static lowerBound(value,open=false){return new IDBKeyRange(token,toKey(value),undefined,!!open,true);}
    static upperBound(value,open=false){return new IDBKeyRange(token,undefined,toKey(value),true,!!open);}
    static bound(lower,upper,lowerOpen=false,upperOpen=false){
      lower=toKey(lower);upper=toKey(upper);
      const order=compare(lower,upper);
      if(order>0||order===0&&(lowerOpen||upperOpen))fail('DataError','The range is empty');
      return new IDBKeyRange(token,lower,upper,!!lowerOpen,!!upperOpen);
    }
  }
  function inside(range,key){
    if(range.lower!==undefined){const order=compare(key,range.lower);if(order<0||order===0&&range.lowerOpen)return false;}
    if(range.upper!==undefined){const order=compare(key,range.upper);if(order>0||order===0&&range.upperOpen)return false;}
    return true;
  }
  const everything={lower:undefined,upper:undefined,lowerOpen:true,upperOpen:true};
  function toRange(query,required=false){
    if(query instanceof IDBKeyRange)return state(query,IDBKeyRange);
    if(query==null&&!required)return everything;
    const key=toKey(query);
    return {lower:key,upper:key,lowerOpen:false,upperOpen:false};
  }
  // Half-open span of a sorted list.
  function span(list,range){
    const from=range.lower===undefined?0:seekKey(list,range.lower,range.lowerOpen);
    const to=range.upper===undefined?list.length:seekKey(list,range.upper,!range.upperOpen);
    return [from,Math.max(from,to)];
  }
  function limit(count){
    if(count===undefined)return Infinity;
    count=Number(count);
    if(!finite(count)||count<0||count>4294967295)throw new TypeError('Invalid count');
    return floor(count)||Infinity;
  }
  const readValue=(table,row)=>unpack(parse(table.rows.get(row.id)));
  const pick=(list,query)=>{const [from,to]=span(list,query);return from<to?list[from]:null;};

  // What a store and an index share: `rows` gives the sorted list to read.
  function readers(Type,handleOf,rows){
    const read=(self,query,required,run)=>{
      const range=toRange(query,required),handle=handleOf(self);
      return ask(handle,self,false,table=>run(table,rows(handle,table),range));
    };
    const methods={
      get(query){return read(this,query,true,(table,list,range)=>{const row=pick(list,range);return row?readValue(table,row):undefined;});},
      getKey(query){return read(this,query,true,(table,list,range)=>{const row=pick(list,range);return row?fromKey(row.primary):undefined;});},
      getAll(query,count){
        const most=limit(count);
        return read(this,query,false,(table,list,range)=>{const [from,to]=span(list,range);return list.slice(from,Math.min(to,from+most)).map(row=>readValue(table,row));});
      },
      getAllKeys(query,count){
        const most=limit(count);
        return read(this,query,false,(table,list,range)=>{const [from,to]=span(list,range);return list.slice(from,Math.min(to,from+most)).map(row=>fromKey(row.primary));});
      },
      count(query){return read(this,query,false,(table,list,range)=>{const [from,to]=span(list,range);return to-from;});},
      openCursor(query,direction='next'){return openCursor(this,query,direction,IDBCursorWithValue);},
      openKeyCursor(query,direction='next'){return openCursor(this,query,direction,IDBCursor);},
    };
    function openCursor(self,query,direction,Cursor){
      if(!['next','nextunique','prev','prevunique'].includes(direction))throw new TypeError('Invalid cursor direction');
      const range=toRange(query),handle=handleOf(self);
      const cursor=new Cursor(token,self,direction),position=internals.get(cursor);
      Object.assign(position,{handle,range,rows:table=>rows(handle,table)});
      position.request=ask(handle,self,false,table=>advance(cursor,position,table,1));
      return position.request;
    }
    for(const name of keys(methods))define(Type.prototype,name,{value:methods[name],writable:true,enumerable:true,configurable:true});
  }

  // ---- Cursors. The position is a key, not a row number, so rows can come and go.
  function step(position,table,target,primary){
    const list=position.rows(table),[from,to]=span(list,position.range),{current,direction}=position;
    const backwards=direction[0]==='p',unique=direction.length>4;
    let at;
    if(!backwards){
      at=from;
      if(current)at=Math.max(at,unique?seekKey(list,current.key,true):past(list,current));
      if(target!==undefined)at=Math.max(at,primary===undefined?seekKey(list,target,false):seek(list,record(target,primary)));
      return at<to?list[at]:null;
    }
    at=to-1;
    if(current)at=Math.min(at,(unique?seekKey(list,current.key,false):seek(list,current))-1);
    if(target!==undefined)at=Math.min(at,(primary===undefined?seekKey(list,target,true):past(list,record(target,primary)))-1);
    if(at<from)return null;
    // Of several rows with one key, a unique cursor shows the first.
    return unique?list[Math.max(from,seekKey(list,list[at].key,false))]:list[at];
  }
  function advance(cursor,position,table,count,target,primary){
    for(let i=0;i<count;i++){
      const row=step(position,table,target,primary);
      if(!row){position.ready=false;return null;}
      position.current=row;
    }
    position.ready=true;
    position.key=fromKey(position.current.key);position.primary=fromKey(position.current.primary);
    if(cursor instanceof IDBCursorWithValue)position.value=readValue(table,position.current);
    return cursor;
  }
  function move(cursor,count,target,primary){
    const position=state(cursor,IDBCursor),tx=usable(position.handle.tx.owner);
    if(!position.ready)fail('InvalidStateError','The cursor is moving or has finished');
    if(target!==undefined){
      const order=compare(target,position.current.key)||(primary===undefined?0:compare(primary,position.current.primary));
      if(position.direction[0]==='p'?order>=0:order<=0)fail('DataError','The key is not ahead of the cursor');
    }
    submit(tx,position.request,()=>advance(cursor,position,tableOf(position.handle),count,target,primary));
    position.ready=false;
  }
  function editable(cursor){
    const position=state(cursor,IDBCursor),tx=usable(position.handle.tx.owner);
    if(tx.mode==='readonly')fail('ReadOnlyError','The transaction is read-only');
    if(!position.ready||!(cursor instanceof IDBCursorWithValue))fail('InvalidStateError','The cursor has no value');
    return position;
  }
  class IDBCursor {
    constructor(key,source,direction){
      if(key!==token)illegal();
      internals.set(this,{source,direction,current:null,ready:false});
    }
    get source(){return state(this,IDBCursor).source;}
    get direction(){return state(this,IDBCursor).direction;}
    get key(){return state(this,IDBCursor).key;}
    get primaryKey(){return state(this,IDBCursor).primary;}
    get request(){return state(this,IDBCursor).request;}
    advance(count){
      count=Number(count);
      if(!finite(count)||floor(count)<1||count>4294967295)throw new TypeError('Invalid cursor step');
      move(this,floor(count));
    }
    continue(key){move(this,1,key===undefined?undefined:toKey(key));}
    continuePrimaryKey(key,primary){
      const position=state(this,IDBCursor);
      if(!(position.source instanceof IDBIndex)||position.direction.length>4)fail('InvalidAccessError','The cursor does not follow an index');
      move(this,1,toKey(key),toKey(primary));
    }
    update(value){
      const position=editable(this),{handle,current}=position,copy=clone(value).value;
      if(handle.keyPath!==null){
        const key=extract(copy,handle.keyPath);
        if(key===undefined||compare(toKey(key),current.primary)!==0)fail('DataError','The new value has another key');
      }
      const text=stringify(pack(copy));
      return ask(handle,this,true,table=>{writeRow(table,current.primary,copy,text,false);return fromKey(current.primary);});
    }
    delete(){
      const {handle,current}=editable(this);
      return ask(handle,this,true,table=>{
        if(table.rows.has(current.id))removeRow(table,record(current.primary,current.primary,current.id));
      });
    }
  }
  class IDBCursorWithValue extends IDBCursor {
    get value(){return state(this,IDBCursorWithValue).value;}
  }

  // ---- Stores and indexes.
  function put(store,value,key,mustBeNew){
    const handle=state(store,IDBObjectStore),tx=usable(handle.tx.owner);
    if(tx.mode==='readonly')fail('ReadOnlyError','The transaction is read-only');
    const {keyPath,auto}=handle;
    if(keyPath!==null&&key!==undefined)fail('DataError','This store takes keys from its values');
    if(keyPath===null&&!auto&&key===undefined)fail('DataError','This store needs a key');
    let wanted=key===undefined?undefined:toKey(key);
    // The page may change its object after this call.
    const copy=clone(value).value;
    if(keyPath!==null){
      const found=extract(copy,keyPath);
      if(found!==undefined)wanted=toKey(found);
      else if(!auto||!injectable(copy,keyPath))fail('DataError','The value has no key');
    }
    let text=wanted===undefined&&keyPath!==null?null:stringify(pack(copy));
    if(text!==null&&!fits(text))fail('QuotaExceededError','IndexedDB storage limit for this site');
    return ask(handle,store,true,table=>{
      if(wanted===undefined){
        if(table.auto>9007199254740992)fail('ConstraintError','The key generator is used up');
        wanted=table.auto;
        if(keyPath!==null){inject(copy,keyPath,wanted);text=stringify(pack(copy));}
      }
      writeRow(table,wanted,copy,text,mustBeNew);
      if(table.auto&&typeof wanted==='number'&&wanted>=table.auto)table.auto=Math.min(floor(wanted),9007199254740992)+1;
      return fromKey(wanted);
    });
  }
  function upgrading(handle){
    const tx=handle.tx;
    if(!tx.request||handle.deleted)fail('InvalidStateError','Indexes change only during an upgrade');
    return usable(tx.owner);
  }
  class IDBObjectStore {
    constructor(key,transaction,name){
      if(key!==token)illegal();
      const tx=internals.get(transaction),table=(tx.tables??database(tx.name))?.stores.get(name);
      if(!table)fail('NotFoundError','No such object store');
      internals.set(this,{tx,name,keyPath:table.keyPath,auto:!!table.auto,table:tx.request?table:null,deleted:false,indexes:new Map()});
    }
    get name(){return state(this,IDBObjectStore).name;}
    get keyPath(){return showPath(state(this,IDBObjectStore).keyPath);}
    get autoIncrement(){return state(this,IDBObjectStore).auto;}
    get transaction(){return state(this,IDBObjectStore).tx.owner;}
    get indexNames(){return names(Array.from(currentTable(state(this,IDBObjectStore)).indexes.keys()));}
    put(value,key){return put(this,value,key,false);}
    add(value,key){return put(this,value,key,true);}
    delete(query){
      const range=toRange(query,true);
      return ask(state(this,IDBObjectStore),this,true,table=>{
        const [from,to]=span(table.order,range);
        for(const row of table.order.slice(from,to))removeRow(table,row);
      });
    }
    clear(){
      return ask(state(this,IDBObjectStore),this,true,table=>{
        table.rows.clear();table.order.length=0;
        for(const index of table.indexes.values())index.list.length=0;
      });
    }
    index(name){
      const handle=state(this,IDBObjectStore);name=String(name);
      if(handle.deleted||handle.tx.done)fail('InvalidStateError','The transaction has finished');
      if(!currentTable(handle).indexes.has(name))fail('NotFoundError','No such index');
      let index=handle.indexes.get(name);
      if(!index){index=new IDBIndex(token,this,name);handle.indexes.set(name,index);}
      return index;
    }
    createIndex(name,keyPath,options){
      const handle=state(this,IDBObjectStore),tx=upgrading(handle);
      if(arguments.length<2)throw new TypeError('createIndex requires a name and a key path');
      name=String(name);
      if(handle.table.indexes.has(name))fail('ConstraintError','The index already exists');
      const path=toPath(keyPath),index={keyPath:path,unique:!!options?.unique,multi:!!options?.multiEntry,list:[]};
      if(index.multi&&isArray(path))fail('InvalidAccessError','A multi-entry index takes one key path');
      try{build(handle.table,index);}
      catch(reason){index.list=[];if(!tx.reason)tx.reason=reason;}
      handle.table.indexes.set(name,index);handle.indexes.delete(name);
      const result=new IDBIndex(token,this,name);handle.indexes.set(name,result);
      return result;
    }
    deleteIndex(name){
      const handle=state(this,IDBObjectStore);upgrading(handle);name=String(name);
      if(!handle.table.indexes.delete(name))fail('NotFoundError','No such index');
      handle.indexes.delete(name);
    }
  }
  function currentTable(handle){
    const table=handle.table??(handle.tx.tables??database(handle.tx.name))?.stores.get(handle.name);
    if(!table)fail('InvalidStateError','The object store was deleted');
    return table;
  }
  class IDBIndex {
    constructor(key,store,name){
      if(key!==token)illegal();
      const {keyPath,unique,multi}=currentTable(internals.get(store)).indexes.get(name);
      internals.set(this,{store,name,keyPath,unique,multi});
    }
    get name(){return state(this,IDBIndex).name;}
    get objectStore(){return state(this,IDBIndex).store;}
    get keyPath(){return showPath(state(this,IDBIndex).keyPath);}
    get unique(){return state(this,IDBIndex).unique;}
    get multiEntry(){return state(this,IDBIndex).multi;}
  }
  readers(IDBObjectStore,self=>state(self,IDBObjectStore),(handle,table)=>table.order);
  // The index handle borrows its store's handle and names the list to read.
  readers(IDBIndex,self=>{
    const index=state(self,IDBIndex);
    if(!index.handle)index.handle=Object.assign(create(internals.get(index.store)),{index:index.name});
    return index.handle;
  },(handle,table)=>{
    const index=table.indexes.get(handle.index);
    if(!index)fail('InvalidStateError','The index was deleted');
    return index.list;
  });

  class IDBDatabase extends EventTarget {
    constructor(key,name,version){
      if(key!==token)illegal();
      super();internals.set(this,{name,version,closed:false,upgrade:null});
    }
    get name(){return state(this,IDBDatabase).name;}
    get version(){return state(this,IDBDatabase).version;}
    get objectStoreNames(){
      const {name,upgrade}=state(this,IDBDatabase);
      return names(upgrade?Array.from(upgrade.scope):has(data,name)?keys(data[name].stores):[]);
    }
    createObjectStore(name,options){
      const tx=changing(this);name=String(name);
      const keyPath=options?.keyPath==null?null:toPath(options.keyPath),auto=!!options?.autoIncrement;
      if(tx.scope.has(name))fail('ConstraintError','The object store already exists');
      if(auto&&(keyPath===''||isArray(keyPath)))fail('InvalidAccessError','A key generator needs one named key path');
      tx.tables.stores.set(name,emptyStore(keyPath,auto?1:0));
      tx.scope.add(name);tx.stores.delete(name);
      return tx.owner.objectStore(name);
    }
    deleteObjectStore(name){
      const tx=changing(this);name=String(name);
      if(!tx.scope.delete(name))fail('NotFoundError','No such object store');
      const handle=internals.get(tx.stores.get(name));
      if(handle)handle.deleted=true;
      tx.stores.delete(name);tx.tables.stores.delete(name);
    }
    transaction(storeNames,mode='readonly'){
      const {name,version,closed,upgrade}=state(this,IDBDatabase);
      if(closed||upgrade||data[name]?.version!==version)fail('InvalidStateError','The database connection is closed');
      const scope=storeNames!==null&&typeof storeNames==='object'?Array.from(storeNames,String):[String(storeNames)];
      for(const key of scope)if(!has(data[name].stores,key))fail('NotFoundError','No such object store');
      if(!scope.length)fail('InvalidAccessError','A transaction needs an object store');
      if(mode!=='readonly'&&mode!=='readwrite')throw new TypeError('Invalid transaction mode');
      return new IDBTransaction(token,this,mode,scope);
    }
    close(){state(this,IDBDatabase);disconnect(this);}
  }
  defineHandlers(IDBDatabase.prototype,['abort','error','versionchange','close']);
  function changing(db){
    const {upgrade}=state(db,IDBDatabase);
    if(!upgrade||upgrade.done)fail('InvalidStateError','Object stores change only during an upgrade');
    return usable(upgrade.owner);
  }

  class IDBFactory {
    constructor(key){if(key!==token)illegal();}
    cmp(a,b){
      if(arguments.length<2)throw new TypeError('cmp requires two keys');
      return compare(toKey(a),toKey(b));
    }
    open(name,version){
      if(!arguments.length)throw new TypeError('open requires a name');
      name=String(name);
      if(version!==undefined){
        version=Number(version);
        if(!finite(version)||floor(version)<1||version>Number.MAX_SAFE_INTEGER)throw new TypeError('Invalid database version');
        version=floor(version);
      }
      const request=new IDBOpenDBRequest(token);
      function connect(){
        const oldVersion=data[name]?.version??0,newVersion=version??(oldVersion||1);
        if(newVersion<oldVersion)return failure(request,error('VersionError','The stored database is newer'));
        if(newVersion===oldVersion){
          const db=new IDBDatabase(token,name,newVersion);
          connected.add(db);
          return success(request,db);
        }
        whenClosed(name,request,oldVersion,newVersion,()=>upgrade(oldVersion,newVersion),connect);
      }
      function upgrade(oldVersion,newVersion){
        const tables=database(name)??{version:0,stores:new Map()};
        const db=new IDBDatabase(token,name,newVersion);
        const transaction=new IDBTransaction(token,db,'versionchange',Array.from(tables.stores.keys()),request);
        const tx=internals.get(transaction);
        tables.version=newVersion;live.set(name,tables);
        tx.tables=tables;active=tx;internals.get(db).upgrade=tx;connected.add(db);
        request.result=db;request.transaction=transaction;request.readyState='done';
        versionEvent(request,'upgradeneeded',oldVersion,newVersion);
      }
      enqueue(connect);
      return request;
    }
    deleteDatabase(name){
      if(!arguments.length)throw new TypeError('deleteDatabase requires a name');
      name=String(name);
      const request=new IDBOpenDBRequest(token);
      function remove(){
        const oldVersion=data[name]?.version??0;
        whenClosed(name,request,oldVersion,null,()=>{
          if(oldVersion){publish(name,null);live.delete(name);}
          request.result=undefined;request.readyState='done';
          versionEvent(request,'success',oldVersion,null);
        },remove);
      }
      enqueue(remove);
      return request;
    }
    databases(){return Promise.resolve(keys(data).map(name=>({name,version:data[name].version})));}
  }

  function finish(tx,reason){
    active=null;
    const {owner,request}=tx;
    if(!reason&&tx.wrote){
      try{publish(tx.name,tx.tables);}catch(problem){reason=problem;}
    }
    tx.done=true;
    if(request){internals.get(owner.db).upgrade=null;request.transaction=null;}
    if(!reason){
      emit([owner],'complete');
      if(!request)return;
      if(internals.get(owner.db).closed)failure(request,error('AbortError','The connection was closed'));
      else success(request,owner.db);
      return;
    }
    // Rebuild from the committed text on next use.
    live.delete(tx.name);
    owner.error=tx.requested?null:reason;
    if(request){internals.get(owner.db).version=data[tx.name]?.version??0;disconnect(owner.db);}
    for(let i=tx.index;i<tx.jobs.length;i++)failure(tx.jobs[i].request,error('AbortError'),owner);
    emit([owner,owner.db],'abort');
    if(request)failure(request,error('AbortError','The upgrade was aborted'));
  }
  const classes={IDBFactory,IDBDatabase,IDBRequest,IDBOpenDBRequest,IDBTransaction,IDBObjectStore,IDBIndex,
    IDBCursor,IDBCursorWithValue,IDBKeyRange,IDBVersionChangeEvent};
  for(const name of keys(classes)){
    define(classes[name].prototype,Symbol.toStringTag,{value:name,configurable:true});
    define(globalThis,name,{value:classes[name],writable:true,configurable:true});
  }
  define(globalThis,'indexedDB',{value:new IDBFactory(token),writable:true,enumerable:true,configurable:true});
  const pending=()=>!!active||start<end;
  return {
    // Runs one step and says whether another is waiting. The host drains promise jobs in
    // between, so a page can add requests before the transaction completes.
    tick(){
      if(active){
        const tx=active;
        if(tx.reason)finish(tx,tx.reason);
        else if(tx.index===tx.jobs.length)finish(tx,null);
        else{
          const {request,run}=tx.jobs[tx.index++];
          let result,problem=null;
          try{result=run();}catch(reason){problem=reason;}
          if(!problem)success(request,result);
          else if(failure(request,problem,tx.owner)&&!tx.reason)tx.reason=problem;
        }
      }else if(start<end){
        const job=queue[start];delete queue[start++];
        job();
      }
      return pending();
    },
    pending,
    take(){if(!dirty)return null;dirty=false;return snapshot;},
    refresh(text){
      if(text===snapshot)return;
      if(active&&!active.reason)active.reason=error('AbortError','Another tab changed the database');
      load(text);dirty=false;
    },
  };
})
