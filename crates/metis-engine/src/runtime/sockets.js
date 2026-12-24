// WebSocket for page scripts. The broker owns the connection and decides whether it may be
// made; this side queues bounded actions and turns the broker's reports into events.
((DOMException, events, adapters) => {
  'use strict';
  const OPEN_LIMIT=8,SEQUENCE=1024,QUEUE=1048576,MESSAGE=262144,BATCH=64;
  const {Event,EventTarget,dispatchTrusted,defineHandlers,messageEvent}=events;
  const {string,encodeUtf8,blobBytes,makeBlob,parse:parseURL}=adapters;
  const states=new WeakMap(),live=new Map(),closes=new WeakMap();
  const Bytes=Uint8Array,isView=ArrayBuffer.isView;
  const alphabet='ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  const digits=Object.create(null);
  for(let i=0;i<64;i++)digits[alphabet[i]]=i;
  let sequence=0,actions=[],queued=0;
  const fail=(message,name)=>{throw new DOMException(message,name);};
  const usv=value=>string(value).toWellFormed();
  function encode(bytes){
    let text='';
    for(let i=0;i<bytes.length;i+=3){
      const word=bytes[i]<<16|(bytes[i+1]??0)<<8|(bytes[i+2]??0);
      text+=alphabet[word>>>18]+alphabet[word>>>12&63]+(i+1<bytes.length?alphabet[word>>>6&63]:'=')+(i+2<bytes.length?alphabet[word&63]:'=');
    }
    return text;
  }
  function decode(text){
    const length=text.length,padding=text[length-2]==='='?2:text[length-1]==='='?1:0,bytes=new Bytes(length/4*3-padding);
    for(let i=0,at=0;i<length;i+=4){
      const word=digits[text[i]]<<18|digits[text[i+1]]<<12|digits[text[i+2]]<<6|digits[text[i+3]];
      bytes[at++]=word>>>16;if(at<bytes.length)bytes[at++]=word>>>8;if(at<bytes.length)bytes[at++]=word;
    }
    return bytes;
  }
  function data(socket){
    const state=states.get(socket);
    if(!state)throw new TypeError('Illegal WebSocket invocation');
    return state;
  }
  class CloseEvent extends Event{
    constructor(type,options={}){
      if(!arguments.length)throw new TypeError('CloseEvent requires a type');
      super(type,options);
      closes.set(this,{wasClean:!!options?.wasClean,code:(+(options?.code??0)||0)&65535,reason:options?.reason===undefined?'':usv(options.reason)});
    }
    get wasClean(){return closes.get(this).wasClean;}
    get code(){return closes.get(this).code;}
    get reason(){return closes.get(this).reason;}
  }
  class WebSocket extends EventTarget{
    constructor(url,protocols=[]){
      if(!arguments.length)throw new TypeError('WebSocket requires a URL');
      super();
      const parsed=parseURL(string(url));
      if(!parsed)fail('Invalid WebSocket URL','SyntaxError');
      if(parsed.protocol==='http:')parsed.protocol='ws:';else if(parsed.protocol==='https:')parsed.protocol='wss:';
      if(parsed.protocol!=='ws:' && parsed.protocol!=='wss:')fail('A WebSocket URL starts with ws: or wss:','SyntaxError');
      parsed.hash='';
      const names=typeof protocols==='string'?[protocols]:Array.from(protocols,string);
      if(names.length>32 || new Set(names.map(name=>name.toLowerCase())).size!==names.length || names.some(name=>name.length>256 || !/^[!#$%&'*+.^_`|~0-9A-Za-z-]+$/.test(name)))
        fail('Invalid WebSocket protocols','SyntaxError');
      if(live.size>=OPEN_LIMIT || sequence>=SEQUENCE)fail('Too many WebSockets','QuotaExceededError');
      const id=++sequence,state={id,url:parsed.href,ready:0,protocol:'',binary:'blob',buffered:0};
      states.set(this,state);live.set(id,this);
      actions.push({action:'open',id,url:state.url,protocols:names});
    }
    get url(){return data(this).url;}
    get readyState(){return data(this).ready;}
    get protocol(){return data(this).protocol;}
    get extensions(){data(this);return '';}
    get bufferedAmount(){return data(this).buffered;}
    get binaryType(){return data(this).binary;}
    set binaryType(value){const state=data(this);value=string(value);if(value==='blob' || value==='arraybuffer')state.binary=value;}
    send(value){
      const state=data(this);
      if(!arguments.length)throw new TypeError('send requires data');
      if(state.ready===0)fail('The WebSocket is still connecting','InvalidStateError');
      let bytes=blobBytes(value),text=null;
      if(!bytes)bytes=isView(value)?new Bytes(value.buffer,value.byteOffset,value.byteLength):value instanceof ArrayBuffer?new Bytes(value):null;
      if(!bytes){text=usv(value);bytes=encodeUtf8(text);}
      const size=bytes.length;
      if(state.ready!==1){state.buffered+=size;return;}
      if(size>MESSAGE)fail('WebSocket messages are limited to 256 KiB','QuotaExceededError');
      if(queued+size>QUEUE || actions.length>=1024)fail('Too much WebSocket data is waiting','QuotaExceededError');
      state.buffered+=size;queued+=size;
      actions.push(text===null?{action:'binary',id:state.id,data:encode(bytes),size}:{action:'text',id:state.id,data:text,size});
    }
    close(code,reason=''){
      const state=data(this);
      if(code!==undefined){code=Math.min(65535,Math.max(0,Math.round(+code||0)));if(code!==1000 && !(code>=3000 && code<=4999))fail('Invalid WebSocket close code','InvalidAccessError');}
      reason=usv(reason);
      if(encodeUtf8(reason).length>123)fail('The close reason is too long','SyntaxError');
      if(state.ready>1)return;
      state.ready=2;
      actions.push({action:'close',id:state.id,code:code??(reason?1000:null),reason});
    }
  }
  defineHandlers(WebSocket.prototype,['open','message','error','close']);
  for(const target of [WebSocket,WebSocket.prototype])for(const [name,value] of [['CONNECTING',0],['OPEN',1],['CLOSING',2],['CLOSED',3]])
    Object.defineProperty(target,name,{value,enumerable:true});
  for(const type of [WebSocket,CloseEvent])Object.defineProperty(type.prototype,Symbol.toStringTag,{value:type.name,configurable:true});
  function finish(socket,code,reason,clean){
    const state=data(socket);
    live.delete(state.id);state.ready=3;
    if(!clean)dispatchTrusted(socket,new Event('error'));
    dispatchTrusted(socket,new CloseEvent('close',{code,reason,wasClean:clean}));
  }
  return {
    WebSocket,CloseEvent,
    pending:()=>live.size>0 || actions.length>0,
    take(){
      if(!actions.length)return null;
      const batch=[];let size=0;
      while(actions.length && batch.length<BATCH && (!batch.length || size+(actions[0].size??0)<=MESSAGE)){
        const {size:length=0,...action}=actions.shift();
        size+=length;queued-=length;
        const socket=live.get(action.id);if(socket)data(socket).buffered-=length;
        batch.push(action);
      }
      return batch;
    },
    // A handler that throws is reported by the dispatcher and does not stop the next event.
    deliver(reports){
      for(const report of reports){
        if(report.event==='lost'){for(const socket of [...live.values()])finish(socket,1006,'',false);actions=[];queued=0;continue;}
        const socket=live.get(report.id);if(!socket)continue;
        const state=data(socket);
        if(report.event==='open'){
          if(state.ready)continue;
          state.ready=1;state.protocol=report.protocol;dispatchTrusted(socket,new Event('open'));
        }else if(report.event==='close'){
          if(report.note)events.note('WebSocket: '+report.note);
          finish(socket,report.code,report.reason,report.clean);
        }else if(state.ready===1){
          const value=report.event==='text'?report.data:decode(report.data);
          dispatchTrusted(socket,messageEvent(typeof value==='string'?value:state.binary==='blob'?makeBlob(value):value.buffer,parseURL(state.url).origin));
        }
      }
    },
  };
})
