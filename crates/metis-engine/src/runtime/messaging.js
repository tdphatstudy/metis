((DOMException, events, clone) => {
  'use strict';
  const apply=Reflect.apply, create=Object.create, define=Object.defineProperty;
  const NativeWeakMap=WeakMap, NativeSet=Set, NativeArray=Array, arrayFrom=Array.from;
  const weakGet=WeakMap.prototype.get, weakSet=WeakMap.prototype.set, weakHas=WeakMap.prototype.has;
  const bufferLength=Object.getOwnPropertyDescriptor(ArrayBuffer.prototype,'byteLength').get;
  const bufferDetached=Object.getOwnPropertyDescriptor(ArrayBuffer.prototype,'detached').get, bufferTransfer=ArrayBuffer.prototype.transfer;
  const setAdd=Set.prototype.add, setHas=Set.prototype.has, splice=Array.prototype.splice;
  const iteratorSymbol=Symbol.iterator, EventTarget=events.EventTarget;
  const register=events.register, dispatch=events.dispatchTrusted, makeEvent=events.messageEvent;
  const channels=new NativeWeakMap(), ports=new NativeWeakMap();
  const queue=[];define(queue,'constructor',{value:undefined});
  let open=0, bytes=0, running=false;
  const get=(map,key)=>apply(weakGet,map,[key]), set=(map,key,value)=>apply(weakSet,map,[key,value]);
  function state(value){const result=get(ports,value);if(!result)throw new TypeError('Illegal MessagePort invocation');return result;}
  function channel(value){const result=get(channels,value);if(!result)throw new TypeError('Illegal MessageChannel invocation');return result;}
  function append(list,value){define(list,list.length,{value,writable:true,enumerable:true,configurable:true});}
  function quota(message){throw new DOMException(message,'QuotaExceededError');}
  const isBuffer=value=>{try{apply(bufferLength,value,[]);return true;}catch{return false;}};
  // The objects a sender gives away, each with the port that will stand for it, or null.
  function transfers(source,options){
    if(options==null)return null;
    if(typeof options!=='object' && typeof options!=='function')throw new TypeError('Expected message options or transfer sequence');
    const method=options[iteratorSymbol];
    let value=method==null?options.transfer:options, iterator=method;
    if(value===undefined)return null;
    if(value===null || (typeof value!=='object' && typeof value!=='function'))throw new TypeError('Expected transfer sequence');
    if(method==null)iterator=value[iteratorSymbol];
    if(typeof iterator!=='function')throw new TypeError('Expected iterable transfer sequence');
    const seen=new NativeSet(),moved=[];let count=0;
    const iterable={[iteratorSymbol](){return apply(iterator,value,[]);}};
    apply(arrayFrom,NativeArray,[iterable,item=>{
      if(++count>128)quota('Message transfer count limit');
      if(item===null || (typeof item!=='object' && typeof item!=='function'))throw new TypeError('Expected transferable object');
      if(item===source || apply(setHas,seen,[item]))throw new DOMException('Duplicate or source port in transfer list','DataCloneError');
      const record=get(ports,item);
      if(record?.moved || !record && (!isBuffer(item) || apply(bufferDetached,item,[])))throw new DOMException('Object cannot be transferred','DataCloneError');
      apply(setAdd,seen,[item]);
      const pair=create(null);pair.given=item;pair.taken=undefined;
      if(record){pair.taken=create(MessagePort.prototype);register(pair.taken);}
      append(moved,pair);return item;
    }]);
    return count?moved:null;
  }
  // The message was accepted: ports change hands with what is queued for them, buffers empty.
  function take(moved){
    const received=[];
    if(moved)for(let index=0;index<moved.length;index++){
      const {given,taken}=moved[index],record=get(ports,given);
      if(!record){apply(bufferTransfer,given,[0]);continue;}
      const left=create(null);left.object=given;left.peer=null;left.enabled=false;left.closed=true;left.moved=true;
      set(ports,given,left);
      record.object=taken;record.enabled=false;set(ports,taken,record);
      append(received,taken);
    }
    return received;
  }
  function makePort(){
    const object=create(MessagePort.prototype);register(object);
    const record={object,peer:null,enabled:false,closed:false,moved:false};set(ports,object,record);return record;
  }
  class MessagePort extends EventTarget {
    constructor(){throw new TypeError('Illegal constructor');}
    postMessage(message,options){
      const sender=state(this),target=sender.peer;
      if(!arguments.length)throw new TypeError('postMessage requires a message');
      const moved=transfers(this,options);
      // Serialization still happens on a disentangled port, so invalid data
      // cannot become silently accepted merely because the channel closed.
      const copied=clone(message,moved),lost=target===null || target.closed;
      if(!lost && queue.length>=128)quota('Queued message count limit (128)');
      if(!lost && bytes+copied.bytes>1048576)quota('Queued message byte limit (1048576)');
      const other=target?.object,received=take(moved);
      // A port sent through itself takes the message with it.
      if(lost || target.object!==other)return;
      append(queue,{target,data:copied.value,bytes:copied.bytes,ports:received});bytes+=copied.bytes;
    }
    start(){const record=state(this);if(!record.closed)record.enabled=true;}
    close(){
      const record=state(this);if(record.closed)return;
      record.closed=true;open--;
      const peer=record.peer;record.peer=null;if(peer?.peer===record)peer.peer=null;
      // Cancel incoming tasks and release their quota, including paused
      // queues. Already posted outbound tasks belong to the other port.
      for(let index=queue.length-1;index>=0;index--)if(queue[index].target===record){bytes-=queue[index].bytes;apply(splice,queue,[index,1]);}
    }
  }
  class MessageChannel {
    constructor(){
      if(open+2>128)quota('Open MessagePort count limit (128)');
      const first=makePort(),second=makePort();first.peer=second;second.peer=first;
      set(channels,this,{first:first.object,second:second.object});open+=2;
    }
    get port1(){return channel(this).first;}
    get port2(){return channel(this).second;}
  }
  define(MessagePort.prototype,Symbol.toStringTag,{value:'MessagePort',configurable:true});
  define(MessageChannel.prototype,Symbol.toStringTag,{value:'MessageChannel',configurable:true});
  events.defineHandlers(MessagePort.prototype,['message','messageerror']);
  const handler=Object.getOwnPropertyDescriptor(MessagePort.prototype,'onmessage');
  define(MessagePort.prototype,'onmessage',{enumerable:true,configurable:true,get:handler.get,set(value){
    const record=state(this);apply(handler.set,this,[value]);if(!record.closed)record.enabled=true;
  }});
  function ready(){for(let index=0;index<queue.length;index++)if(queue[index].target.enabled && !queue[index].target.closed)return index;return -1;}
  function tick(){
    if(running)return;
    const index=ready();if(index<0)return;
    const message=queue[index];apply(splice,queue,[index,1]);bytes-=message.bytes;
    running=true;
    try{dispatch(message.target.object,makeEvent(message.data,message.origin,message.source,message.ports));}
    finally{running=false;}
    // One message task per bridge tick lets the native VM run its promise /
    // observer checkpoint before another message, and bounds repost loops.
  }
  // window.postMessage: the same queue, so a message to the window is one task like any other,
  // delivered after the current script and bounded by the same count and byte limits.
  function postToWindow(win,message,options,origin){
    const moved=transfers(win,options),copied=clone(message,moved);
    if(queue.length>=128)quota('Queued message count limit (128)');
    if(bytes+copied.bytes>1048576)quota('Queued message byte limit (1048576)');
    append(queue,{target:{object:win,enabled:true,closed:false},data:copied.value,bytes:copied.bytes,origin,source:win,ports:take(moved)});bytes+=copied.bytes;
  }
  // structuredClone: the same rules without a queue.
  function structured(value,options){
    const moved=transfers(null,options),copied=clone(value,moved);
    take(moved);return copied.value;
  }
  return {MessageChannel,MessagePort,postToWindow,structured,isPort:value=>apply(weakHas,ports,[value]),tick,pending:()=>ready()>=0};
})
