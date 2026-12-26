// WHATWG streams with default readers and writers. Byte streams are read whole chunks at a
// time: there is no "bring your own buffer" reader.
((string, text) => {
  'use strict';
  const PromiseType=Promise,then=Promise.prototype.then,apply=Reflect.apply,states=new WeakMap();
  const LIMIT=4096;
  const check=(value,kind)=>{
    const state=value!==null && typeof value==='object'?states.get(value):undefined;
    if(!state || state.kind!==kind)throw new TypeError('Illegal '+kind+' invocation');
    return state;
  };
  const promise=value=>new PromiseType(resolve=>resolve(value));
  const attempt=run=>{try{return promise(run());}catch(error){return PromiseType.reject(error);}};
  const after=(value,done,failed)=>apply(then,value,[done,failed]);
  const quiet=value=>{after(value,undefined,()=>{});return value;};
  function deferred(){const entry={};entry.promise=new PromiseType((resolve,reject)=>{entry.resolve=resolve;entry.reject=reject;});quiet(entry.promise);return entry;}
  function strategyOf(strategy,fallback){
    const size=strategy?.size,limit=strategy?.highWaterMark===undefined?fallback:+strategy.highWaterMark;
    if(limit!==limit || limit<0)throw new RangeError('Invalid highWaterMark');
    if(size!==undefined && typeof size!=='function')throw new TypeError('size must be a function');
    return {limit,size:size??(()=>1)};
  }
  function measured(state,chunk){
    const size=+apply(state.size,undefined,[chunk]);
    if(!(size>=0) || size===Infinity)throw new RangeError('Invalid chunk size');
    if(state.queue.length>=LIMIT)throw new RangeError('Stream queue limit');
    return size;
  }

  class ReadableStreamDefaultController{
    constructor(){throw new TypeError('Illegal constructor');}
    get desiredSize(){return room(check(this,'ReadableStreamDefaultController').stream);}
    get byobRequest(){return null;}
    enqueue(chunk){
      const {stream}=check(this,'ReadableStreamDefaultController');
      if(stream.state!=='readable' || stream.closing)throw new TypeError('The stream is closing');
      if(stream.waiting.length)stream.waiting.shift().resolve({value:chunk,done:false});
      else{
        let size;
        try{size=measured(stream,chunk);}catch(error){failRead(stream,error);throw error;}
        stream.queue.push({chunk,size});stream.total+=size;
      }
      pull(stream);
    }
    close(){
      const {stream}=check(this,'ReadableStreamDefaultController');
      if(stream.state!=='readable' || stream.closing)throw new TypeError('The stream is closing');
      stream.closing=true;
      if(!stream.queue.length)finishRead(stream);
    }
    error(reason){failRead(check(this,'ReadableStreamDefaultController').stream,reason);}
  }
  const room=stream=>stream.state==='errored'?null:stream.state==='closed'?0:stream.limit-stream.total;
  function finishRead(stream){
    stream.state='closed';
    for(const read of stream.waiting.splice(0))read.resolve({value:undefined,done:true});
    stream.reader?.closed.resolve();
  }
  function failRead(stream,reason){
    if(stream.state!=='readable')return;
    stream.state='errored';stream.error=reason;stream.queue=[];stream.total=0;
    for(const read of stream.waiting.splice(0))read.reject(reason);
    stream.reader?.closed.reject(reason);
  }
  function pull(stream){
    if(!stream.started || stream.state!=='readable' || stream.closing || !(stream.waiting.length || room(stream)>0))return;
    if(stream.pulling){stream.again=true;return;}
    if(!stream.source.pull)return;
    stream.pulling=true;
    after(attempt(()=>apply(stream.source.pull,stream.source.object,[stream.controller])),()=>{
      stream.pulling=false;
      if(stream.again){stream.again=false;pull(stream);}
    },error=>failRead(stream,error));
  }
  function read(stream){
    stream.disturbed=true;
    if(stream.state==='errored')return PromiseType.reject(stream.error);
    if(stream.queue.length){
      const {chunk,size}=stream.queue.shift();stream.total=stream.queue.length?stream.total-size:0;
      if(stream.closing && !stream.queue.length)finishRead(stream);else pull(stream);
      return promise({value:chunk,done:false});
    }
    if(stream.state==='closed')return promise({value:undefined,done:true});
    if(stream.waiting.length>=LIMIT)return PromiseType.reject(new RangeError('Stream read limit'));
    const entry=deferred();stream.waiting.push(entry);pull(stream);
    return entry.promise;
  }
  function cancel(stream,reason){
    stream.disturbed=true;
    if(stream.state==='closed')return promise();
    if(stream.state==='errored')return PromiseType.reject(stream.error);
    stream.queue=[];stream.total=0;finishRead(stream);
    return after(attempt(()=>stream.source.cancel?apply(stream.source.cancel,stream.source.object,[reason]):undefined),()=>undefined);
  }
  function actions(object,names){
    const result={object};
    if(object===null || typeof object!=='object')throw new TypeError('Expected an object');
    for(const name of names){
      const action=object[name];
      if(action!==undefined && typeof action!=='function')throw new TypeError(name+' must be a function');
      result[name]=action;
    }
    return result;
  }
  class ReadableStream{
    constructor(source={},strategy={}){
      const given=actions(source,['start','pull','cancel']),bytes=source.type;
      if(bytes!==undefined && string(bytes)!=='bytes')throw new TypeError('Unsupported stream type');
      const controller=Object.create(ReadableStreamDefaultController.prototype);
      const stream={kind:'ReadableStream',state:'readable',error:undefined,queue:[],total:0,waiting:[],reader:null,
        source:given,controller,started:false,pulling:false,again:false,closing:false,disturbed:false,...strategyOf(strategy,bytes===undefined?1:0)};
      states.set(this,stream);states.set(controller,{kind:'ReadableStreamDefaultController',stream});
      const started=given.start?apply(given.start,source,[controller]):undefined;
      after(promise(started),()=>{stream.started=true;pull(stream);},error=>failRead(stream,error));
    }
    static from(items){
      if(items===null || items===undefined)throw new TypeError('Expected an iterable');
      const iterator=typeof items[Symbol.asyncIterator]==='function'?items[Symbol.asyncIterator]():items[Symbol.iterator]();
      return new ReadableStream({
        async pull(controller){const {value,done}=await iterator.next();if(done)controller.close();else controller.enqueue(await value);},
        async cancel(reason){await iterator.return?.(reason);},
      },{highWaterMark:0});
    }
    get locked(){return check(this,'ReadableStream').reader!==null;}
    cancel(reason){return attempt(()=>{const stream=check(this,'ReadableStream');if(stream.reader)throw new TypeError('The stream is locked');return cancel(stream,reason);});}
    getReader(options){
      check(this,'ReadableStream');
      if(options?.mode!==undefined)throw new TypeError('Only default readers are supported');
      return new ReadableStreamDefaultReader(this);
    }
    tee(){
      const reader=this.getReader(),branches=[],canceled=[false,false];let reading=false;
      const next=()=>{
        if(reading)return;
        reading=true;
        return after(reader.read(),({value,done})=>{
          reading=false;
          branches.forEach((controller,index)=>{if(!canceled[index])if(done)controller.close();else controller.enqueue(value);});
        },error=>{for(const controller of branches)controller.error(error);});
      };
      const branch=index=>new ReadableStream({start(controller){branches[index]=controller;},pull:next,
        cancel(reason){canceled[index]=true;if(canceled[0] && canceled[1])return reader.cancel(reason);}});
      return [branch(0),branch(1)];
    }
    pipeThrough(pair,options){
      const {readable,writable}=pair;check(readable,'ReadableStream');check(writable,'WritableStream');
      quiet(this.pipeTo(writable,options));
      return readable;
    }
    async pipeTo(target,options={}){
      check(this,'ReadableStream');check(target,'WritableStream');
      if(this.locked || target.locked)throw new TypeError('The stream is locked');
      const reader=this.getReader(),writer=target.getWriter(),signal=options?.signal;
      let stopped,stop=new PromiseType(resolve=>{stopped=resolve;});
      const abort=()=>stopped({aborted:true});
      if(signal){if(signal.aborted)abort();else signal.addEventListener('abort',abort);}
      try{
        for(;;){
          const ready=await PromiseType.race([stop,after(writer.ready,()=>null,error=>({failed:error}))]);
          if(ready?.aborted){
            if(!options.preventAbort)quiet(writer.abort(signal.reason));
            if(!options.preventCancel)quiet(reader.cancel(signal.reason));
            throw signal.reason;
          }
          if(ready){if(!options.preventCancel)quiet(reader.cancel(ready.failed));throw ready.failed;}
          let step;
          try{step=await PromiseType.race([stop,reader.read()]);}
          catch(error){if(!options.preventAbort)await writer.abort(error);throw error;}
          if(step.aborted)continue;
          if(step.done){if(!options.preventClose)await writer.close();return;}
          quiet(writer.write(step.value));
        }
      }finally{
        signal?.removeEventListener('abort',abort);
        reader.releaseLock();writer.releaseLock();
      }
    }
    async *values(options){
      const reader=this.getReader();let ended=false;
      try{
        for(;;){
          let step;
          try{step=await reader.read();}catch(error){ended=true;throw error;}
          if(step.done){ended=true;return;}
          yield step.value;
        }
      }finally{if(!ended && !options?.preventCancel)await reader.cancel();reader.releaseLock();}
    }
  }
  Object.defineProperty(ReadableStream.prototype,Symbol.asyncIterator,{value:ReadableStream.prototype.values,writable:true,configurable:true});
  class ReadableStreamDefaultReader{
    constructor(target){
      const stream=check(target,'ReadableStream');
      if(stream.reader)throw new TypeError('The stream is locked');
      const closed=deferred(),reader={kind:'ReadableStreamDefaultReader',stream,closed};
      stream.reader=reader;states.set(this,reader);
      if(stream.state==='closed')closed.resolve();else if(stream.state==='errored')closed.reject(stream.error);
    }
    get closed(){return check(this,'ReadableStreamDefaultReader').closed.promise;}
    read(){return attempt(()=>{const {stream}=check(this,'ReadableStreamDefaultReader');if(!stream)throw new TypeError('The reader was released');return read(stream);});}
    cancel(reason){return attempt(()=>{const {stream}=check(this,'ReadableStreamDefaultReader');if(!stream)throw new TypeError('The reader was released');return cancel(stream,reason);});}
    releaseLock(){
      const reader=check(this,'ReadableStreamDefaultReader'),{stream}=reader;
      if(!stream)return;
      const error=new TypeError('The reader was released');
      for(const entry of stream.waiting.splice(0))entry.reject(error);
      reader.closed.reject(error);
      if(stream.state!=='readable'){reader.closed=deferred();reader.closed.reject(error);}
      stream.reader=null;reader.stream=null;
    }
  }

  class WritableStreamDefaultController{
    constructor(){throw new TypeError('Illegal constructor');}
    get signal(){return check(this,'WritableStreamDefaultController').stream.abortion.signal;}
    error(reason){failWrite(check(this,'WritableStreamDefaultController').stream,reason);}
  }
  function failWrite(stream,reason){
    if(stream.state!=='writable')return;
    stream.state='errored';stream.error=reason;stream.total=0;
    for(const entry of stream.queue.splice(0))entry.done.reject(reason);
    stream.closed.reject(reason);
    const writer=stream.writer;
    if(writer){writer.ready.reject(reason);if(!stream.full){writer.ready=deferred();writer.ready.reject(reason);}}
  }
  function pressure(stream){
    const full=stream.state==='writable' && !stream.closing && stream.limit-stream.total<=0;
    if(full===stream.full)return;
    stream.full=full;
    if(!stream.writer)return;
    if(full)stream.writer.ready=deferred();else stream.writer.ready.resolve();
  }
  function advance(stream){
    if(!stream.started || stream.writing || stream.state!=='writable' || !stream.queue.length)return;
    const entry=stream.queue[0],{sink}=stream;
    stream.writing=true;
    const run=entry.close?()=>sink.close && apply(sink.close,sink.object,[]):()=>sink.write && apply(sink.write,sink.object,[entry.chunk,stream.controller]);
    after(attempt(run),()=>{
      stream.writing=false;
      if(stream.queue[0]===entry)stream.queue.shift();
      entry.done.resolve();
      if(stream.state!=='writable')return;
      if(entry.close){stream.state='closed';stream.closed.resolve();return;}
      stream.total=stream.queue.length?stream.total-entry.size:0;
      pressure(stream);advance(stream);
    },error=>{stream.writing=false;entry.done.reject(error);failWrite(stream,error);});
  }
  function push(stream,entry){
    if(stream.state==='errored')return PromiseType.reject(stream.error);
    if(stream.state==='closed' || stream.closing)return PromiseType.reject(new TypeError('The stream is closing'));
    if(!entry.close){
      try{entry.size=measured(stream,entry.chunk);}catch(error){failWrite(stream,error);return PromiseType.reject(error);}
      stream.total+=entry.size;
    }else stream.closing=true;
    entry.done=deferred();stream.queue.push(entry);
    pressure(stream);advance(stream);
    return entry.done.promise;
  }
  function abortWrite(stream,reason){
    if(stream.state!=='writable')return promise();
    failWrite(stream,reason);stream.abortion.abort(reason);
    return after(attempt(()=>stream.sink.abort?apply(stream.sink.abort,stream.sink.object,[reason]):undefined),()=>undefined);
  }
  class WritableStream{
    constructor(sink={},strategy={}){
      const given=actions(sink,['start','write','close','abort']);
      if(sink.type!==undefined)throw new RangeError('Unsupported sink type');
      const controller=Object.create(WritableStreamDefaultController.prototype);
      const stream={kind:'WritableStream',state:'writable',error:undefined,queue:[],total:0,writer:null,sink:given,controller,
        abortion:new AbortController(),started:false,writing:false,closing:false,full:false,closed:deferred(),...strategyOf(strategy,1)};
      states.set(this,stream);states.set(controller,{kind:'WritableStreamDefaultController',stream});
      const started=given.start?apply(given.start,sink,[controller]):undefined;
      pressure(stream);
      after(promise(started),()=>{stream.started=true;advance(stream);},error=>failWrite(stream,error));
    }
    get locked(){return check(this,'WritableStream').writer!==null;}
    getWriter(){return new WritableStreamDefaultWriter(this);}
    abort(reason){return attempt(()=>{const stream=check(this,'WritableStream');if(stream.writer)throw new TypeError('The stream is locked');return abortWrite(stream,reason);});}
    close(){return attempt(()=>{const stream=check(this,'WritableStream');if(stream.writer)throw new TypeError('The stream is locked');return push(stream,{close:true});});}
  }
  class WritableStreamDefaultWriter{
    constructor(target){
      const stream=check(target,'WritableStream');
      if(stream.writer)throw new TypeError('The stream is locked');
      const writer={kind:'WritableStreamDefaultWriter',stream,ready:deferred()};
      stream.writer=writer;states.set(this,writer);
      if(stream.state==='errored')writer.ready.reject(stream.error);else if(!stream.full)writer.ready.resolve();
    }
    get closed(){const {stream,lost}=check(this,'WritableStreamDefaultWriter');return stream?stream.closed.promise:lost;}
    get ready(){return check(this,'WritableStreamDefaultWriter').ready.promise;}
    get desiredSize(){const stream=owned(this);return stream.state==='errored'?null:stream.state==='closed'?0:stream.limit-stream.total;}
    write(chunk){return attempt(()=>push(owned(this),{chunk}));}
    close(){return attempt(()=>push(owned(this),{close:true}));}
    abort(reason){return attempt(()=>abortWrite(owned(this),reason));}
    releaseLock(){
      const writer=check(this,'WritableStreamDefaultWriter');
      if(!writer.stream)return;
      const error=new TypeError('The writer was released');
      writer.stream.writer=null;writer.stream=null;
      writer.lost=quiet(PromiseType.reject(error));writer.ready=deferred();writer.ready.reject(error);
    }
  }
  function owned(target){
    const {stream}=check(target,'WritableStreamDefaultWriter');
    if(!stream)throw new TypeError('The writer was released');
    return stream;
  }

  class TransformStreamDefaultController{
    constructor(){throw new TypeError('Illegal constructor');}
    get desiredSize(){return check(this,'TransformStreamDefaultController').output().desiredSize;}
    enqueue(chunk){check(this,'TransformStreamDefaultController').send(chunk);}
    error(reason){check(this,'TransformStreamDefaultController').fail(reason);}
    terminate(){const state=check(this,'TransformStreamDefaultController');state.output().close();state.input.error(new TypeError('The stream was terminated'));}
  }
  class TransformStream{
    constructor(transformer={},writableStrategy={},readableStrategy={}){
      const given=actions(transformer,['start','transform','flush','cancel']);
      const controller=Object.create(TransformStreamDefaultController.prototype);
      let output,wanted=deferred();
      // What was asked for is delivered once a chunk goes out, and not when a chunk comes in: one
      // that only adds to what `transform` keeps leaves the reader waiting for the next.
      const send=chunk=>{wanted=deferred();output.enqueue(chunk);};
      const state={kind:'TransformStreamDefaultController',output:()=>output,input:null,send,fail(reason){output.error(reason);state.input.error(reason);wanted.resolve();}};
      states.set(controller,state);
      const call=(name,...values)=>given[name]?apply(given[name],transformer,[...values,controller]):undefined;
      let begin;const begun=new PromiseType(resolve=>{begin=resolve;});
      const readable=new ReadableStream({
        start(value){output=value;return begun;},
        pull(){wanted.resolve();},
        cancel(reason){state.input.error(reason);wanted.resolve();return given.cancel?apply(given.cancel,transformer,[reason]):undefined;},
      },{highWaterMark:0,...readableStrategy});
      const writable=new WritableStream({
        start(value){state.input=value;return begun;},
        async write(chunk){
          await wanted.promise;
          try{if(given.transform)await call('transform',chunk);else send(chunk);}
          catch(error){output.error(error);throw error;}
        },
        async close(){
          try{await call('flush');if(states.get(readable).state==='readable' && !states.get(readable).closing)output.close();}
          catch(error){output.error(error);throw error;}
        },
        abort(reason){output.error(reason);return given.cancel?apply(given.cancel,transformer,[reason]):undefined;},
      },writableStrategy);
      states.set(this,{kind:'TransformStream',readable,writable});
      begin(call('start'));
    }
    get readable(){return check(this,'TransformStream').readable;}
    get writable(){return check(this,'TransformStream').writable;}
  }
  class CountQueuingStrategy{
    constructor(init){this.highWaterMark=+init.highWaterMark;}
    get size(){return ()=>1;}
  }
  class ByteLengthQueuingStrategy{
    constructor(init){this.highWaterMark=+init.highWaterMark;}
    get size(){return chunk=>chunk.byteLength;}
  }
  const pairs=new WeakMap();
  const pairOf=value=>{const pair=pairs.get(value);if(!pair)throw new TypeError('Illegal invocation');return pair;};
  class TextEncoderStream{
    constructor(){
      let held='';
      const encoder=new text.TextEncoder();
      pairs.set(this,{stream:new TransformStream({
        // Half of a surrogate pair waits for the other half.
        transform(chunk,controller){
          let value=held+string(chunk);held='';
          const last=value.charCodeAt(value.length-1);
          if(last>=0xD800 && last<=0xDBFF){held=value.slice(-1);value=value.slice(0,-1);}
          if(value)controller.enqueue(encoder.encode(value));
        },
        flush(controller){if(held)controller.enqueue(encoder.encode(held));},
      })});
    }
    get encoding(){pairOf(this);return 'utf-8';}
    get readable(){return pairOf(this).stream.readable;}
    get writable(){return pairOf(this).stream.writable;}
  }
  class TextDecoderStream{
    constructor(label='utf-8',options={}){
      const decoder=new text.TextDecoder(label,options);
      pairs.set(this,{decoder,stream:new TransformStream({
        transform(chunk,controller){const value=decoder.decode(chunk,{stream:true});if(value)controller.enqueue(value);},
        flush(controller){const value=decoder.decode();if(value)controller.enqueue(value);},
      })});
    }
    get encoding(){return pairOf(this).decoder.encoding;}
    get fatal(){return pairOf(this).decoder.fatal;}
    get ignoreBOM(){return pairOf(this).decoder.ignoreBOM;}
    get readable(){return pairOf(this).stream.readable;}
    get writable(){return pairOf(this).stream.writable;}
  }
  const classes={ReadableStream,ReadableStreamDefaultController,ReadableStreamDefaultReader,WritableStream,WritableStreamDefaultController,WritableStreamDefaultWriter,
    TransformStream,TransformStreamDefaultController,CountQueuingStrategy,ByteLengthQueuingStrategy,TextEncoderStream,TextDecoderStream};
  for(const name of Object.keys(classes))Object.defineProperty(classes[name].prototype,Symbol.toStringTag,{value:name,configurable:true});
  const find=value=>value!==null && typeof value==='object' && states.get(value)?.kind==='ReadableStream'?states.get(value):null;
  return {classes,is:value=>find(value)!==null,locked:value=>find(value).reader!==null,disturbed:value=>find(value).disturbed};
})
