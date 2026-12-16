// Autonomous custom elements. All state stays in this VM: definitions and
// reactions only call functions supplied by the same page.
((HTMLElement, DOMException, dom) => {
  'use strict';
  const apply=Reflect.apply,construct=Reflect.construct,setPrototype=Object.setPrototypeOf,create=Object.create;
  const define=Object.defineProperty,NativePromise=Promise,NativeTypeError=TypeError,from=Array.from;
  const MAX_DEFINITIONS=4096,MAX_ATTRIBUTES=1024;
  const byName=dom.map(),byConstructor=dom.map(),waiting=dom.map();
  // state: 'custom' or 'failed'. An element without an entry is still undefined.
  const states=dom.weakMap(),definitions=dom.weakMap(),reactions=dom.weakMap();
  const alreadyConstructed={};
  let active=false,defining=false,size=0;
  const fail=(message,name)=>{throw new DOMException(message,name);};
  const callbackNames=['connectedCallback','disconnectedCallback','adoptedCallback','attributeChangedCallback'];

  // One DOM operation collects the elements it affects and runs their callbacks
  // after the tree is consistent. Nested internal steps share the outer scope;
  // operations made by a callback get their own.
  let collecting=false,nested=0,queue=[];
  function push(list,value){define(list,list.length,{value,writable:true,enumerable:true,configurable:true});}
  function enqueue(element,reaction){
    let list=reactions.get(element);if(!list){list={items:[],next:0};reactions.set(element,list);}
    push(list.items,reaction);push(queue,element);
  }
  function hold(){if(!active)return;if(collecting)nested++;else collecting=true;}
  function release(){
    if(!collecting)return;
    if(nested){nested--;return;}
    collecting=false;if(!queue.length)return;
    const elements=queue;queue=[];
    for(let index=0;index<elements.length;index++){
      const element=elements[index],list=reactions.get(element);
      while(list.next<list.items.length){
        const reaction=list.items[list.next];list.items[list.next++]=undefined;
        if(list.next===list.items.length){list.items=[];list.next=0;}
        if(reaction===null)upgrade(element);
        else try{apply(reaction.callback,element,reaction.values);}catch(error){dom.reportError(error,'Custom element reaction');}
      }
    }
  }
  function react(element,name,values){
    const definition=definitions.get(element),callback=definition?.callbacks[name];
    if(callback && states.get(element)==='custom')enqueue(element,{callback,values});
  }
  function definitionFor(element){
    if(dom.owner(element)!==dom.document())return undefined;
    const name=dom.name(element);return name.namespaceURI===dom.HTML?byName.get(name.localName):undefined;
  }
  function tryUpgrade(element){if(!states.has(element) && definitionFor(element))enqueue(element,null);}
  function attributeReaction(element,definition,name,oldValue,value,namespace){
    if(definition.observed[name]===true)react(element,'attributeChangedCallback',[name,oldValue,value,namespace]);
  }
  function upgrade(element){
    const definition=definitionFor(element);if(!definition || states.has(element))return;
    definitions.set(element,definition);states.set(element,'failed');
    // Reactions for the existing state are queued now and run right after the
    // constructor, in the loop that called us.
    const initial=[];dom.attributes(element,(name,value,namespace)=>{if(definition.observed[name]===true)push(initial,[name,null,value,namespace]);});
    const connected=dom.connected(element),stack=definition.stack;
    push(stack,element);
    try{
      const result=construct(definition.constructor,[]);
      if(result!==element)throw new NativeTypeError('Custom element constructor returned a different object');
    }catch(error){
      definitions.set(element,undefined);reactions.set(element,{items:[],next:0});
      dom.reportError(error,'Custom element constructor');return;
    }finally{stack.length--;}
    states.set(element,'custom');
    const {attributeChangedCallback,connectedCallback}=definition.callbacks,list=reactions.get(element);
    const pending=list.items,start=list.next;list.items=[];list.next=0;
    for(let index=0;index<initial.length;index++)push(list.items,{callback:attributeChangedCallback,values:initial[index]});
    if(connected && connectedCallback)push(list.items,{callback:connectedCallback,values:[]});
    for(let index=start;index<pending.length;index++)push(list.items,pending[index]);
  }
  // Called by HTMLElement for `super()` and for `new MyElement()`.
  function constructElement(target){
    const definition=target===HTMLElement?undefined:byConstructor.get(target);
    if(!definition)throw new NativeTypeError('Illegal constructor');
    let prototype=target.prototype;
    if(prototype===null || typeof prototype!=='object' && typeof prototype!=='function')prototype=HTMLElement.prototype;
    const stack=definition.stack;
    if(!stack.length){
      const element=dom.allocate(definition.name,prototype);
      definitions.set(element,definition);states.set(element,'custom');return element;
    }
    const element=stack[stack.length-1];
    if(element===alreadyConstructed)throw new NativeTypeError('Custom element was already constructed');
    setPrototype(element,prototype);stack[stack.length-1]=alreadyConstructed;return element;
  }
  // createElement() runs the constructor immediately. A broken constructor is
  // reported and leaves an unknown element, so the calling page keeps running.
  function createElement(name,owner){
    if(!active || owner!==dom.document())return null;
    const definition=byName.get(name);if(!definition)return null;
    try{
      const pending=definition.stack;definition.stack=[];
      let element;try{element=construct(definition.constructor,[]);}finally{definition.stack=pending;}
      const bad=!dom.isElement(element)?'did not return an element':dom.name(element).localName!==name || dom.name(element).namespaceURI!==dom.HTML?'returned another element':
        dom.owner(element)!==owner || dom.parent(element)!==null?'returned an attached element':dom.hasContent(element)?'added attributes or children':null;
      if(bad)fail('Custom element constructor '+bad,'NotSupportedError');
      return element;
    }catch(error){
      dom.reportError(error,'Custom element constructor');
      const element=dom.allocateUnknown(name);states.set(element,'failed');return element;
    }
  }
  function visit(root,action){
    if(dom.isElement(root)){
      action(root);
      const shadow=dom.shadow(root);if(shadow)visit(shadow,action);
    }
    const children=dom.children(root);for(let index=0;index<children.length;index++)visit(children[index],action);
  }
  function inserted(node){
    if(!dom.connected(node))return;
    visit(node,element=>{if(states.get(element)==='custom')react(element,'connectedCallback',[]);else tryUpgrade(element);});
  }
  function removed(node){visit(node,element=>react(element,'disconnectedCallback',[]));}
  function cloned(node){visit(node,tryUpgrade);}
  function attribute(element,name,oldValue,value,namespace){
    const definition=definitions.get(element);if(definition)attributeReaction(element,definition,name,oldValue,value,namespace);
  }
  const adopted=(element,previous,next)=>react(element,'adoptedCallback',[previous,next]);

  const checks=dom.weakMap();
  function registry(value){if(!checks.has(value))throw new NativeTypeError('Illegal CustomElementRegistry invocation');}
  const isConstructor=value=>{
    if(typeof value!=='function')return false;
    try{construct(Object,[],value);return true;}catch(_){return false;}
  };
  class CustomElementRegistry {
    constructor(){throw new NativeTypeError('Illegal constructor');}
    define(name,constructor,options){
      registry(this);if(arguments.length<2)throw new NativeTypeError('define requires a name and a constructor');
      name=dom.domString(name);
      if(!isConstructor(constructor))throw new NativeTypeError('Custom element constructor is not a constructor');
      if(name.length>1024 || !dom.validName(name))fail('Invalid custom element name','SyntaxError');
      if(byName.has(name) || byConstructor.has(constructor))fail('Custom element is already defined','NotSupportedError');
      if(options!==undefined && options!==null && options.extends!==undefined)fail('Customized built-in elements are not supported','NotSupportedError');
      if(defining)fail('A custom element is already being defined','NotSupportedError');
      if(size>=MAX_DEFINITIONS)fail('Custom element definition limit','QuotaExceededError');
      const callbacks=create(null),observed=create(null);
      defining=true;
      try{
        const prototype=constructor.prototype;
        if(prototype===null || typeof prototype!=='object' && typeof prototype!=='function')throw new NativeTypeError('Custom element prototype is not an object');
        for(let index=0;index<callbackNames.length;index++){
          const callback=prototype[callbackNames[index]];
          if(callback!==undefined && typeof callback!=='function')throw new NativeTypeError(callbackNames[index]+' is not a function');
          callbacks[callbackNames[index]]=callback;
        }
        if(callbacks.attributeChangedCallback){
          const names=constructor.observedAttributes;
          if(names!==undefined){
            let count=0;
            apply(from,Array,[names,value=>{if(++count>MAX_ATTRIBUTES)fail('Observed attribute limit','QuotaExceededError');observed[dom.domString(value)]=true;}]);
          }
        }
      }finally{defining=false;}
      const definition={name,constructor,callbacks,observed,stack:[]};
      byName.set(name,definition);byConstructor.set(constructor,definition);size++;active=true;
      hold();
      try{visit(dom.document(),element=>{const data=dom.name(element);if(data.localName===name && data.namespaceURI===dom.HTML)tryUpgrade(element);});}
      finally{release();}
      const promise=waiting.get(name);if(promise){waiting.delete(name);promise.resolve(constructor);}
    }
    get(name){registry(this);if(!arguments.length)throw new NativeTypeError('get requires a name');return byName.get(dom.domString(name))?.constructor;}
    getName(constructor){registry(this);if(typeof constructor!=='function')throw new NativeTypeError('getName requires a constructor');return byConstructor.get(constructor)?.name??null;}
    whenDefined(name){
      registry(this);name=dom.domString(name);
      return new NativePromise((resolve,reject)=>{
        if(name.length>1024 || !dom.validName(name)){reject(new DOMException('Invalid custom element name','SyntaxError'));return;}
        const definition=byName.get(name);if(definition){resolve(definition.constructor);return;}
        const existing=waiting.get(name);
        if(existing){resolve(existing.promise);return;}
        if(waiting.size>=MAX_DEFINITIONS){reject(new DOMException('Custom element definition limit','QuotaExceededError'));return;}
        const entry={};entry.promise=new NativePromise(done=>{entry.resolve=done;});waiting.set(name,entry);resolve(entry.promise);
      });
    }
    upgrade(root){
      registry(this);dom.check(root);hold();
      try{visit(root,tryUpgrade);}finally{release();}
    }
  }
  define(CustomElementRegistry.prototype,Symbol.toStringTag,{value:'CustomElementRegistry',configurable:true});
  const customElements=create(CustomElementRegistry.prototype);checks.set(customElements,true);
  return {CustomElementRegistry,customElements,active:()=>active,hold,release,constructElement,createElement,inserted,removed,cloned,attribute,adopted,
    // Built-in names are always defined; a custom name is only once upgraded.
    defined:element=>{const name=dom.name(element);return name.namespaceURI!==dom.HTML || !dom.validName(name.localName) || states.get(element)==='custom';}};
})
