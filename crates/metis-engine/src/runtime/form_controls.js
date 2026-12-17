// Form controls and live collections, built over the same tree as FormData.
((types, dom) => {
  'use strict';
  const {isHTML, collect, parent, formOf, selectedOptions, string, fail, noSelection} = dom;
  const define = Object.defineProperty, create = Object.create, apply = Reflect.apply;
  const attribute = (proto, name, get, set) => define(proto, name, {get, set, configurable:true, enumerable:true});
  const method = (proto, name, value) => define(proto, name, {value, writable:true, configurable:true, enumerable:true});
  const select = types.HTMLSelectElement.prototype, option = types.HTMLOptionElement.prototype;
  const form = types.HTMLFormElement.prototype;
  const options = new dom.WeakMap(), selected = new dom.WeakMap(), controls = new dom.WeakMap();
  const lists = new dom.WeakMap();
  function requireTag(node, tag) {
    if (!isHTML(node,tag)) throw new TypeError('Illegal '+tag+' receiver');
  }
  function owner(node) {
    let at=parent(node);
    if(isHTML(at,'optgroup')) at=parent(at);
    return isHTML(at,'select') ? at : null;
  }
  function choices(node) {
    requireTag(node,'select');
    return collect(node, child => isHTML(child,'option') && owner(child)===node);
  }
  function getList(self) {
    const record=lists.get(self);
    if(!record) throw new TypeError('Illegal collection receiver');
    return record;
  }
  function named(entries,name) {
    if(name!=='') for(const el of entries)
      if(el.attrs.id===name || el.attrs.name===name) return el;
    return null;
  }
  class HTMLCollection {
    constructor() { throw new TypeError('Illegal constructor'); }
    get length() { return getList(this).entries().length; }
    item(index) {
      if(!arguments.length) throw new TypeError('An index is required');
      return getList(this).entries()[+index>>>0] ?? null;
    }
    namedItem(name) {
      if(!arguments.length) throw new TypeError('A name is required');
      return named(getList(this).entries(),string(name));
    }
    *[Symbol.iterator]() { yield* getList(this).entries(); }
  }
  class HTMLFormControlsCollection extends HTMLCollection {}
  class HTMLOptionsCollection extends HTMLCollection {
    get length() { return super.length; }
    set length(value) { setLength(getList(this).node,value); }
    get selectedIndex() { return getIndex(getList(this).node); }
    set selectedIndex(value) { setIndex(getList(this).node,value); }
    add(element,before=null) { add(getList(this).node,element,before); }
    remove(index) {
      if(!arguments.length) throw new TypeError('An index is required');
      remove(getList(this).node,index);
    }
  }
  const hasInstance=Function.prototype[Symbol.hasInstance], array=Array.isArray;
  define(HTMLCollection,Symbol.hasInstance,{value:function(value){
    return (this===HTMLCollection && array(value)) || apply(hasInstance,this,[value]);
  }});
  for(const type of [HTMLCollection, HTMLFormControlsCollection, HTMLOptionsCollection])
    define(type.prototype,Symbol.toStringTag,{value:type.name,configurable:true});
  const NativeProxy=Proxy, reflectGet=Reflect.get, reflectHas=Reflect.has;
  const numeric=key=>typeof key==='string' && /^(0|[1-9][0-9]*)$/.test(key);
  function live(map,node,type,entries) {
    let collection=map.get(node);
    if(collection) return collection;
    collection=new NativeProxy(create(type.prototype),{
      get(target,key,receiver) {
        if(numeric(key)) return entries()[Number(key)];
        if(typeof key==='string' && !reflectHas(target,key)) return named(entries(),key) ?? undefined;
        return reflectGet(target,key,receiver);
      },
      has(target,key) {
        if(numeric(key)) return Number(key)<entries().length;
        return reflectHas(target,key) || (typeof key==='string' && named(entries(),key)!==null);
      },
    });
    lists.set(collection,{node, entries});
    map.set(node,collection);
    return collection;
  }

  function add(node,element,before) {
    requireTag(node,'select');
    if(!isHTML(element,'option','optgroup')) throw new TypeError('Expected option or optgroup');
    if(before!=null && !dom.isElement(before)) before=choices(node)[+before|0] ?? null;
    if(before!=null) {
      if(owner(before)!==node) fail('NotFoundError');
      if(element===before) return;
    }
    dom.insert(before ? parent(before) : node,element,before??null);
  }
  function remove(node,index) {
    const child=choices(node)[+index|0];
    if(child) dom.detach(child);
  }
  function getIndex(node) {
    const entries=choices(node);
    return entries.indexOf(selectedOptions(node)[0]);
  }
  function setIndex(node,value) {
    const index=+value|0, entries=choices(node);
    for(let i=0;i<entries.length;i++) {
      dom.setChoice(entries[i],i===index);
    }
    noSelection.set(node,index<0||index>=entries.length);
  }
  function setLength(node,value) {
    const n=+value>>>0, entries=choices(node);
    if(n>10000) fail('IndexSizeError');
    for(let i=entries.length-1;i>=n;i--) dom.detach(entries[i]);
    for(let i=entries.length;i<n;i++) dom.insert(node,dom.makeOption(),null);
  }
  attribute(select,'options',function(){
    requireTag(this,'select');
    return live(options,this,HTMLOptionsCollection,()=>choices(this));
  });
  attribute(select,'selectedOptions',function(){
    requireTag(this,'select');
    return live(selected,this,HTMLCollection,()=>selectedOptions(this));
  });
  attribute(select,'selectedIndex',function(){return getIndex(this);},function(n){setIndex(this,n);});
  attribute(select,'length',function(){return choices(this).length;},function(n){setLength(this,n);});
  attribute(select,'type',function(){
    requireTag(this,'select');
    return this.multiple?'select-multiple':'select-one';
  });
  method(select,'item',function(index){return this.options.item(index);});
  method(select,'namedItem',function(name){return this.options.namedItem(name);});
  method(select,'add',function(element,before=null){add(this,element,before);});
  method(select,'remove',function(index){
    requireTag(this,'select');
    if(arguments.length) remove(this,index);
    else dom.detach(this);
  });
  attribute(option,'index',function(){
    requireTag(this,'option');
    const node=owner(this);
    return node ? choices(node).indexOf(this) : 0;
  });
  attribute(option,'text',function(){
    requireTag(this,'option');
    return this.textContent.replace(/[\t\n\f\r ]+/g,' ').replace(/^ | $/g,'');
  },function(value){
    requireTag(this,'option');
    this.textContent=string(value);
  });
  attribute(option,'label',function(){
    requireTag(this,'option');
    return this.attrs.label??this.text;
  },function(value){
    requireTag(this,'option');
    this.setAttribute('label',string(value));
  });
  function Option(text='',value,defaultSelected=false,chosen=false) {
    if(!new.target) throw new TypeError('Option requires new');
    const node=dom.makeOption();
    node.text=string(text);
    if(value!==undefined) node.value=string(value);
    if(defaultSelected) node.defaultSelected=true;
    dom.setChoice(node,!!chosen);
    return node;
  }
  Option.prototype=option;
  for(const [tag,type] of [['input',types.HTMLInputElement],['select',types.HTMLSelectElement],
                          ['textarea',types.HTMLTextAreaElement],['button',types.HTMLButtonElement],
                          ['fieldset',types.HTMLFieldSetElement],['output',types.HTMLOutputElement]]) {
    attribute(type.prototype,'form',function(){
      requireTag(this,tag);
      return formOf(this);
    });
  }
  attribute(option,'form',function(){
    requireTag(this,'option');
    const node=owner(this);
    return node ? formOf(node) : null;
  });
  attribute(form,'elements',function(){
    requireTag(this,'form');
    return live(controls,this,HTMLFormControlsCollection,()=>collect(dom.root(this),node=>
      isHTML(node,'input','textarea','button','select','fieldset','output','object') &&
      !(isHTML(node,'input') && dom.inputType(node)==='image') && formOf(node)===this));
  });
  attribute(form,'length',function(){requireTag(this,'form');return this.elements.length;});

  return {Option,HTMLCollection,HTMLFormControlsCollection,HTMLOptionsCollection};
})
