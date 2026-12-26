// Open shadow trees stay separate from light DOM. Only the terminal snapshot
// substitutes the rendered children, without moving nodes or changing ownership.
((Element, Text, DocumentFragment, Slot, dom) => {
  'use strict';
  const define=Object.defineProperty, TypeErrorClass=TypeError;
  const {roots,hosts,children,parent,rootOf,fragments}=dom;
  const allowed=new Set('article aside blockquote body div footer h1 h2 h3 h4 h5 h6 header main nav p section span'.split(' '));
  let active=false;
  // How each root was asked for. A closed one is known only to who attached it.
  const settings=dom.weakMap();
  const closed=root=>settings.get(root)?.mode==='closed';
  const distributions=dom.weakMap(),dirty=dom.map();
  function changed(target){
    if(!active || !target)return;
    // A nested host may contribute slots to an outer tree as well.
    const root=rootOf(target),own=roots.get(target);
    if(own)dirty.set(own,true);
    if(hosts.has(root))dirty.set(root,true);
    if(dirty.size)dom.signal(collectChanges);
  }
  function collectChanges(){
    const changedSlots=dom.map();
    for(const [root] of dirty){
      const before=distributions.get(root)?.bySlot,result=distribute(root),after=result.bySlot;
      distributions.set(root,result);
      for(const [slot,nodes] of after){
        const old=before?.get(slot);
        if(!old || old.length!==nodes.length || nodes.some((node,i)=>old[i]!==node))changedSlots.set(slot,true);
      }
      if(before)for(const [slot] of before)if(!after.has(slot))changedSlots.set(slot,true);
    }
    dirty.clear();
    return ()=>{for(const [slot] of changedSlots)dom.dispatch(slot);};
  }
  function hostOf(root){
    const host=hosts.get(root);
    if(!host)throw new TypeErrorClass('Illegal ShadowRoot invocation');
    return host;
  }
  class ShadowRoot extends DocumentFragment {
    constructor(){throw new TypeErrorClass('Illegal constructor');}
    get host(){return hostOf(this);}
    get mode(){hostOf(this);return settings.get(this).mode;}
    get delegatesFocus(){hostOf(this);return settings.get(this).delegatesFocus;}
    get clonable(){hostOf(this);return settings.get(this).clonable;}
    get serializable(){hostOf(this);return settings.get(this).serializable;}
    get slotAssignment(){hostOf(this);return 'named';}
    get innerHTML(){return fragments.get(hostOf(this),this);}
    set innerHTML(value){fragments.set(hostOf(this),value,this);}
    get activeElement(){hostOf(this);return dom.focus(this);}
    // No pixel geometry exists in the worker, so no point is over an element.
    elementFromPoint(x,y){hostOf(this);if(arguments.length<2)throw new TypeErrorClass('elementFromPoint requires x and y');Number(x);Number(y);return null;}
    elementsFromPoint(x,y){hostOf(this);if(arguments.length<2)throw new TypeErrorClass('elementsFromPoint requires x and y');Number(x);Number(y);return [];}
  }
  define(ShadowRoot.prototype,Symbol.toStringTag,{value:'ShadowRoot',configurable:true});
  define(Element.prototype,'shadowRoot',{enumerable:true,configurable:true,get(){
    dom.name(this);const root=roots.get(this);return root && !closed(root)?root:null;
  }});
  define(Element.prototype,'attachShadow',{enumerable:true,configurable:true,writable:true,value:function attachShadow(init){
    const name=dom.name(this),mode=dom.string(init?.mode),assignment=init?.slotAssignment;
    if(mode!=='open' && mode!=='closed')throw new TypeErrorClass('Invalid shadow mode');
    if(assignment!==undefined && assignment!=='named' && assignment!=='manual')throw new TypeErrorClass('Invalid slot assignment');
    const present=roots.get(this);
    if(present && settings.get(present).written && settings.get(present).mode===mode){
      // The markup brought this root. Whoever asks for one takes it over, empty.
      settings.get(present).written=false;
      dom.empty(present);
      return present;
    }
    if(assignment==='manual' || present || !mayHost(name))dom.fail('NotSupportedError');
    return attach(this,{mode,delegatesFocus:!!init.delegatesFocus,clonable:!!init.clonable,serializable:!!init.serializable});
  }});
  const mayHost=name=>name.namespaceURI===dom.html && (allowed.has(name.localName) || dom.validName(name.localName));
  // The root that `<template shadowrootmode>` in the page's own markup gives its parent, or null.
  function written(host,attrs){
    const mode=dom.lower(attrs?.shadowrootmode??'');
    if(mode!=='open' && mode!=='closed' || !dom.names.has(host) || roots.has(host) || !mayHost(dom.names.get(host)))return null;
    const has=name=>attrs[name]!==undefined;
    return attach(host,{mode,delegatesFocus:has('shadowrootdelegatesfocus'),clonable:has('shadowrootclonable'),serializable:has('shadowrootserializable'),written:true});
  }
  function attach(host,wanted){
    const root=dom.allocate(ShadowRoot,host);
    settings.set(root,wanted);roots.set(host,root);hosts.set(root,host);active=true;dom.changed();
    return root;
  }
  // The root a copy of this host starts with, or null.
  function cloned(host,copy){
    const root=roots.get(host);
    return root && settings.get(root).clonable ? attach(copy,{...settings.get(root)}) : null;
  }
  // Whether a listener on `listener` may not learn of `node`: it is inside a
  // closed tree that the listener is not a part of.
  function concealed(node,listener){
    for(let root=rootOf(node);hosts.has(root);root=rootOf(hosts.get(root))){
      if(!closed(root))continue;
      let inside=false;
      for(let own=listener;own;own=hosts.get(own)){
        own=rootOf(own);
        if(own===root){inside=true;break;}
      }
      if(!inside)return true;
    }
    return false;
  }
  define(Element.prototype,'slot',{enumerable:true,configurable:true,
    get(){dom.name(this);return this.attrs.slot??'';},
    set(value){dom.name(this);this.setAttribute('slot',dom.string(value));}
  });

  function slot(node){
    const name=dom.names.get(node);
    return name?.namespaceURI===dom.html && name.localName==='slot';
  }
  const slottable=node=>dom.names.has(node) || dom.type(node)===3;
  // Slots are indexed in shadow tree order. Nested hosts have light children
  // in this tree, but their own shadow roots are separate distribution scopes.
  function distribute(root){
    const saved=distributions.get(root);
    if(saved && !dirty.has(root))return saved;
    const first=dom.map(),bySlot=dom.map(),byChild=dom.weakMap();
    const pending=[root];
    let visited=0;
    while(pending.length){
      if(++visited>50000)throw new RangeError('Shadow tree exceeds limits');
      const node=pending.pop();
      if(slot(node)){
        const name=node.attrs.name??'';
        if(!first.has(name))first.set(name,node);
      }
      const list=children(node);
      for(let i=list.length-1;i>=0;i--)pending.push(list[i]);
    }
    const light=children(hostOf(root));
    for(let i=0;i<light.length;i++){
      const node=light[i];
      if(!slottable(node))continue;
      const target=first.get(dom.names.has(node)?node.attrs.slot??'':'');
      if(!target)continue;
      let list=bySlot.get(target);
      if(!list){list=[];bySlot.set(target,list);}
      list.push(node);byChild.set(node,target);
    }
    const result={bySlot,byChild,id:dom.id(root)};
    // A synchronous query must not consume the previous assignment before
    // the mutation microtask takes its copy.
    if(!dirty.has(root))distributions.set(root,result);
    return result;
  }
  function assignedSlot(node){
    const root=active && roots.get(parent(node));
    return root ? distribute(root).byChild.get(node)??null : null;
  }
  for(const Type of [Element,Text])define(Type.prototype,'assignedSlot',{enumerable:true,configurable:true,
    get(){dom.check(this);const slot=assignedSlot(this);return slot && !closed(rootOf(slot))?slot:null;}
  });
  function assigned(node,flatten,depth=0){
    if(!slot(node))throw new TypeErrorClass('Illegal HTMLSlotElement invocation');
    if(depth>256)throw new RangeError('Slot depth exceeds limits');
    const root=rootOf(node);
    if(!hosts.has(root))return [];
    const list=distribute(root).bySlot.get(node);
    if(!flatten)return list ? list.slice() : [];
    const result=[];
    for(const item of list??children(node)){
      if(slot(item) && hosts.has(rootOf(item))){
        for(const child of assigned(item,true,depth+1))result.push(child);
      }else if(slottable(item))result.push(item);
    }
    return result;
  }
  define(Slot.prototype,'assignedNodes',{enumerable:true,configurable:true,writable:true,
    value:function assignedNodes(options){return assigned(this,!!options?.flatten);}
  });
  define(Slot.prototype,'assignedElements',{enumerable:true,configurable:true,writable:true,
    value:function assignedElements(options){return assigned(this,!!options?.flatten).filter(node=>dom.names.has(node));}
  });

  function projection(document){
    if(!active)return null;
    const overrides=dom.weakMap(),scopes=dom.weakMap();
    // Check the physical tree too, including unassigned nodes, hidden fallback
    // and inert template contents. The serializer bounds projected depth again.
    const pending=[[document,0,null]];
    let visited=0;
    while(pending.length){
      const [node,depth,scope]=pending.pop();
      if(depth>256 || ++visited>50000)throw new RangeError('Mutated DOM exceeds limits');
      const list=children(node),root=roots.get(node),content=dom.template(node);
      if(scope && dom.names.has(node))scopes.set(node,scope.id);
      if(content)pending.push([content,depth+1,null]);
      for(let i=list.length-1;i>=0;i--)pending.push([list[i],depth+1,scope]);
      if(root){
        overrides.set(node,{children:children(root),root});
        const inner=distribute(root);
        // For the sheets the root adopted, which are nodes of no tree.
        scopes.set(root,inner.id);
        pending.push([root,depth+1,inner]);
      }else if(scope){
        const assigned=scope.bySlot.get(node);
        if(assigned)overrides.set(node,{children:assigned});
        // A shadow stylesheet, base URL or form must never become a document
        // policy, global stylesheet, resource request or enclosing light form.
        // The HTML layout parser folds case, including createElementNS names.
        const tag=dom.lower(dom.names.get(node)?.localName??'');
        if(tag==='base' || tag==='link' || tag==='title' || tag==='meta' || tag==='script')
          overrides.set(node,{children:[],tag:'#comment'});
        else if(tag==='form')overrides.set(node,{children:list,tag:'div'});
        else if(tag==='input' || tag==='textarea' || tag==='select' || tag==='option')
          overrides.set(node,{children:[],tag:'#comment'});
        else if(tag==='button')overrides.set(node,{children:list,tag:'button'});
      }
    }
    return {get:overrides.get,scope:scopes.get};
  }
  return {ShadowRoot,projection,assignedSlot,changed,cloned,written,concealed,delegates:host=>{const root=roots.get(host);return root && settings.get(root).delegatesFocus?root:null;}};
})
