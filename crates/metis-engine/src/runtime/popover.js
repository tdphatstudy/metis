// The popover attribute: panels that scripts or a button with `popovertarget` open over the page.
(DOMException, HTMLElement, HTMLButtonElement, HTMLInputElement, dom) => {
  'use strict';
  const {defineProperty}=Object,TypeErrorClass=TypeError;
  const open=dom.weakMap();
  let stack=[];
  const kind=node=>{
    const value=dom.get(node,'popover');
    return value===null?null:value==='' || dom.lower(value)==='auto'?'auto':dom.lower(value)==='hint'?'hint':'manual';
  };
  const isOpen=node=>!!open.get(node) && kind(node)!==null && dom.connected(node);
  class ToggleEvent extends dom.Event {
    #old='';#next='';
    constructor(type,options={}){
      if(!arguments.length)throw new TypeErrorClass('ToggleEvent requires a type');
      super(type,options);
      this.#old=dom.domString(options?.oldState??'');this.#next=dom.domString(options?.newState??'');
    }
    get oldState(){return this.#old;}
    get newState(){return this.#next;}
  }
  const tell=(node,opening,before)=>dom.dispatch(node,new ToggleEvent(before?'beforetoggle':'toggle',
    {cancelable:before && opening,oldState:opening?'closed':'open',newState:opening?'open':'closed'}));
  function check(node){
    if(!dom.isElement(node))throw new TypeErrorClass('Illegal HTMLElement invocation');
    if(kind(node)===null)throw new DOMException('Element has no popover attribute','NotSupportedError');
  }
  function hide(node){
    const state=open.get(node);if(!state)return;
    tell(node,false,true);
    if(!open.get(node))return;
    open.set(node,null);stack=stack.filter(other=>other!==node);dom.changed();
    if(state.previous)dom.focusAgain(state.previous);
    dom.later(()=>tell(node,false,false));
  }
  // The open panels that `node` is in, or was opened from.
  function around(node){
    const kept=[];
    for(let at=node;at;){
      const panel=stack.find(other=>dom.contains(other,at) || open.get(other)?.invoker && dom.contains(open.get(other).invoker,at));
      if(!panel || kept.includes(panel))break;
      kept.push(panel);at=open.get(panel)?.invoker;
    }
    return kept;
  }
  // Opening an automatic panel, or a click elsewhere, closes the others.
  function dismiss(node){
    if(!stack.length)return;
    const kept=around(node);
    for(const other of [...stack].reverse())if(!kept.includes(other) && kind(other)!=='manual')hide(other);
  }
  function show(node,invoker=null){
    check(node);
    if(isOpen(node))return;
    if(!dom.connected(node))throw new DOMException('Popover is not in the document','InvalidStateError');
    if(!tell(node,true,true) || isOpen(node) || kind(node)===null || !dom.connected(node))return;
    if(kind(node)==='auto')dismiss(invoker??node.parentNode);
    stack=stack.filter(other=>other!==node && isOpen(other));
    if(stack.length>=64)throw new DOMException('Too many open popovers','QuotaExceededError');
    const state={invoker,previous:null};
    open.set(node,state);stack.push(node);dom.changed();
    if(dom.get(node,'autofocus')!==null || dom.hasAutofocus(node))state.previous=dom.focusInside(node);
    dom.later(()=>tell(node,true,false));
  }
  const method=(name,value)=>defineProperty(HTMLElement.prototype,name,{value,writable:true,enumerable:true,configurable:true});
  method('showPopover',function showPopover(options){show(this,options?.source??null);});
  method('hidePopover',function hidePopover(){check(this);hide(this);});
  method('togglePopover',function togglePopover(options){
    check(this);
    const force=typeof options==='boolean'?options:options?.force;
    if(isOpen(this)){if(force!==true)hide(this);}
    else if(force!==false)show(this,options?.source??null);
    return isOpen(this);
  });
  defineProperty(HTMLElement.prototype,'popover',{enumerable:true,configurable:true,
    get(){if(!dom.isElement(this))throw new TypeErrorClass('Illegal HTMLElement invocation');return kind(this);},
    set(value){
      if(!dom.isElement(this))throw new TypeErrorClass('Illegal HTMLElement invocation');
      if(value===null)dom.remove(this,'popover');else dom.set(this,'popover',dom.domString(value));
    },
  });
  const explicit=dom.weakMap();
  const target=node=>{
    const chosen=explicit.get(node);
    if(chosen)return chosen;
    const id=dom.get(node,'popovertarget');
    return id?dom.byId(node,id):null;
  };
  for(const {prototype} of [HTMLButtonElement,HTMLInputElement]){
    defineProperty(prototype,'popoverTargetElement',{enumerable:true,configurable:true,
      get(){return target(this);},
      set(value){
        if(value===null){explicit.set(this,null);dom.remove(this,'popovertarget');return;}
        if(!dom.isElement(value))throw new TypeErrorClass('Expected an element');
        dom.set(this,'popovertarget','');explicit.set(this,value);
      },
    });
    defineProperty(prototype,'popoverTargetAction',{enumerable:true,configurable:true,
      get(){const value=dom.lower(dom.get(this,'popovertargetaction')??'');return value==='show' || value==='hide'?value:'toggle';},
      set(value){dom.set(this,'popovertargetaction',dom.domString(value));},
    });
  }
  function press(button){
    const panel=target(button);
    if(!panel || kind(panel)===null)return false;
    const action=button.popoverTargetAction;
    if(isOpen(panel)){if(action!=='show')hide(panel);}
    else if(action!=='hide')show(panel,button);
    return true;
  }
  // The Escape key closes the panel that opened last.
  function escape(){
    const node=[...stack].reverse().find(other=>isOpen(other) && kind(other)!=='manual');
    if(node)hide(node);
    return !!node;
  }
  return {ToggleEvent,isOpen,press,dismiss,escape};
}
