// Web Animations without a clock. A terminal shows no motion, so an animation is finished as
// soon as it starts: `finished` settles on a microtask, `finish` fires once, and nothing is
// ever left running that a page could wait on forever.
((DOMException, events) => {
  'use strict';
  const {Event,EventTarget,dispatchTrusted,defineHandlers}=events;
  const states=new WeakMap(),effects=new WeakMap();
  const stateOf=animation=>{
    const state=states.get(animation);
    if(!state)throw new TypeError('Illegal invocation');
    return state;
  };
  const timingOf=options=>{
    const timing={delay:0,endDelay:0,fill:'auto',iterationStart:0,iterations:1,duration:'auto',direction:'normal',easing:'linear'};
    if(typeof options==='number'){
      if(!(options>=0))throw new TypeError('Animation duration must be a non-negative number');
      timing.duration=options;
    }else if(options!=null){
      if(typeof options!=='object')throw new TypeError('Animation options must be a number or an object');
      for(const key of Object.keys(timing)){if(options[key]!==undefined)timing[key]=options[key];}
      if(options.id!==undefined)timing.id=String(options.id);
    }
    return timing;
  };
  const keyframesOf=keyframes=>{
    if(keyframes==null)return [];
    if(typeof keyframes!=='object')throw new TypeError('Keyframes must be an object, an array or null');
    if(Array.isArray(keyframes))return keyframes.map(frame=>({...frame}));
    // Property-indexed form: {opacity:[0,1]} becomes one keyframe per value.
    const names=Object.keys(keyframes),count=Math.max(0,...names.map(name=>Array.isArray(keyframes[name])?keyframes[name].length:1));
    return Array.from({length:count},(_,index)=>{
      const frame={};
      for(const name of names){const value=keyframes[name];frame[name]=Array.isArray(value)?value[index]:value;}
      return frame;
    });
  };
  class KeyframeEffect{
    constructor(target,keyframes,options){
      effects.set(this,{target:target??null,keyframes:keyframesOf(keyframes),timing:timingOf(options)});
    }
    get target(){return effects.get(this).target;}
    getKeyframes(){return effects.get(this).keyframes.map(frame=>({...frame}));}
    setKeyframes(keyframes){effects.get(this).keyframes=keyframesOf(keyframes);}
    getTiming(){return {...effects.get(this).timing};}
    getComputedTiming(){
      const timing=effects.get(this).timing,duration=typeof timing.duration==='number'?timing.duration:0;
      return {...timing,duration,activeDuration:duration*timing.iterations,endTime:timing.delay+duration*timing.iterations+timing.endDelay,localTime:null,progress:null,currentIteration:null};
    }
    updateTiming(options){Object.assign(effects.get(this).timing,timingOf({...effects.get(this).timing,...options}));}
  }
  const settled=(animation,state)=>{
    if(state.finishing)return;
    state.finishing=true;
    Promise.resolve().then(()=>{
      state.finishing=false;
      if(state.play!=='finished')return;
      state.resolveFinished(animation);
      dispatchTrusted(animation,new Event('finish'));
    });
  };
  class Animation extends EventTarget{
    constructor(effect=null,timeline=null){
      super();
      if(effect!==null && !effects.has(effect))throw new TypeError('Animation effect must be a KeyframeEffect');
      const state={play:'idle',effect,timeline,id:'',rate:1,finishing:false,resolveFinished:null,rejectFinished:null,finished:null};
      state.finished=new Promise((resolve,reject)=>{state.resolveFinished=resolve;state.rejectFinished=reject;});
      states.set(this,state);
    }
    get id(){return stateOf(this).id;}
    set id(value){stateOf(this).id=String(value);}
    get effect(){return stateOf(this).effect;}
    set effect(value){
      const state=stateOf(this);
      if(value!==null && !effects.has(value))throw new TypeError('Animation effect must be a KeyframeEffect');
      state.effect=value;
    }
    get timeline(){return stateOf(this).timeline;}
    get playState(){return stateOf(this).play;}
    get replaceState(){return 'active';}
    get pending(){return false;}
    get ready(){stateOf(this);return Promise.resolve(this);}
    get finished(){return stateOf(this).finished;}
    get currentTime(){const state=stateOf(this);return state.play==='idle'?null:effects.get(state.effect)?.timing.duration==='auto'?0:Number(effects.get(state.effect)?.timing.duration)||0;}
    set currentTime(value){stateOf(this);}
    get startTime(){return stateOf(this).play==='idle'?null:0;}
    set startTime(value){stateOf(this);}
    get playbackRate(){return stateOf(this).rate;}
    set playbackRate(value){const rate=Number(value);if(!Number.isFinite(rate))throw new TypeError('playbackRate must be finite');stateOf(this).rate=rate;}
    updatePlaybackRate(value){this.playbackRate=value;}
    play(){const state=stateOf(this);if(state.effect===null && state.play==='idle')return;state.play='finished';settled(this,state);}
    pause(){const state=stateOf(this);if(state.play!=='idle')state.play='paused';}
    finish(){const state=stateOf(this);if(state.play==='idle' && state.effect===null)throw new DOMException('Cannot finish an animation with no effect','InvalidStateError');state.play='finished';settled(this,state);}
    cancel(){
      const state=stateOf(this);
      if(state.play==='idle')return;
      const wasFinished=state.play==='finished';
      state.play='idle';
      if(!wasFinished){
        state.finished.catch(()=>{});
        state.rejectFinished(new DOMException('The animation was aborted','AbortError'));
      }
      state.finished=new Promise((resolve,reject)=>{state.resolveFinished=resolve;state.rejectFinished=reject;});
      dispatchTrusted(this,new Event('cancel'));
    }
    reverse(){const state=stateOf(this);state.rate=-state.rate;this.play();}
    persist(){stateOf(this);}
    commitStyles(){stateOf(this);}
  }
  defineHandlers(Animation.prototype,['finish','cancel','remove']);
  for(const Type of [KeyframeEffect,Animation])Object.defineProperty(Type.prototype,Symbol.toStringTag,{value:Type.name,configurable:true});
  // Element.animate: build the effect, start playing, and report it finished.
  function animate(target,keyframes,options){
    const animation=new Animation(new KeyframeEffect(target,keyframes,options),null);
    animation.play();
    return animation;
  }
  return {Animation,KeyframeEffect,animate};
})
