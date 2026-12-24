((URLInterface, urlCore, locationFactory, DOMException, Event, locationParts, admittedBase, document, adapters) => {
  'use strict';
  const {elementsByTag,elementGetAttribute,elementSetAttribute,nodeDocument,documentData,domString,isHTML,mayHaveBase}=adapters;
  const apply=Reflect.apply, urlProperties=Object.getOwnPropertyDescriptors(URLInterface.prototype);
  function firstBase(owner) {
    // Scripts read `link.href` thousands of times. Without a base element there is nothing to find.
    if(!mayHaveBase())return null;
    for(const node of elementsByTag(owner,'base')){
      if(!isHTML(node,'base'))continue;
      const href=apply(elementGetAttribute,node,['href']);
      if(href!==null)return {node,href};
    }
    return null;
  }
  // The first static base is resolved once at parse time. Preserve both a
  // successful resolution and a rejection. Later mutations are candidates
  // only, and the broker checks them against the current document policy.
  const initial=firstBase(document);
  function original(entry) {
    return initial && entry?.node===initial.node && entry.href===initial.href;
  }
  function approvedBase(entry) {
    return original(entry) && admittedBase && entry.href===admittedBase[0] ? admittedBase[1] : null;
  }
  function baseCandidate(entry=firstBase(document)) {
    return original(entry) ? approvedBase(entry) : entry?.href ?? null;
  }
  // Layout consumes a separate projection. It must not resolve an unchanged
  // relative base against a later route or mutate the page's raw attribute.
  function layoutBase(node) {
    return approvedBase({node,href:node.attrs.href});
  }
  const locations=locationFactory(DOMException,Event,locationParts,baseCandidate,(href,key,value)=>{
    const url=new URLInterface(href);
    apply(urlProperties[key].set,url,[key==='hash' && value===''?'#':value]);
    return apply(urlProperties.href.get,url,[]);
  });
  function baseAddress(owner){
    const state=documentData(owner);
    if(owner!==document){
      const href=state.html?firstBase(owner)?.href ?? null:null;
      if(href!==null && href.length<=8192){
        try{return new URLInterface(href,state.url).href;}catch(_){}
      }
      return state.url;
    }
    return approvedBase(firstBase(document)) ?? locations.location.href;
  }
  function resolveReflectedURL(node,value,useDocumentURL){
    if(value.length>32768)return value;
    const owner=nodeDocument(node);
    const base=useDocumentURL
      ? (owner===document ? locations.location.href : documentData(owner).url)
      : baseAddress(owner);
    return urlCore.resolve(value,base)?.href ?? value;
  }
  function requestURL(value) {
    if(value.length>8192 || /^data:/i.test(value))
      return {url:value,target:value,base:null,document_url:null};
    const entry=firstBase(document), route=locations.location.href;
    const url=new URLInterface(value,approvedBase(entry) ?? route);
    if(apply(urlProperties.username.get,url,[]) || apply(urlProperties.password.get,url,[]))
      throw new TypeError('Request credentials are not supported');
    const href=apply(urlProperties.href.get,url,[]);
    const base=baseCandidate(entry);
    // A relative target must travel with its candidate so a new policy
    // can still reject that base. Cloning a Request retains this record.
    return base===null ? {url:href,target:href,base:null,document_url:null}
      : {url:href,target:value,base,document_url:route};
  }
  function linkURL(node){
    const href=apply(elementGetAttribute,node,['href']);
    if(href===null)return null;
    try{return new URLInterface(href,baseAddress(nodeDocument(node)));}
    catch(_){return null;}
  }
  function readLinkPart(node,part){
    const url=linkURL(node);
    return url===null ? (part==='protocol'?':':'') : apply(urlProperties[part].get,url,[]);
  }
  function writeLinkPart(node,part,value){
    value=domString(value);
    const url=linkURL(node);
    if(url===null)return;
    apply(urlProperties[part].set,url,[value]);
    apply(elementSetAttribute,node,['href',apply(urlProperties.href.get,url,[])]);
  }
  function resolveHistory(value,previous){
    const base=approvedBase(firstBase(document)) ?? previous;
    try{
      const url=new URLInterface(value,base);
      const part=name=>apply(urlProperties[name].get,url,[]);
      if(part('origin')!==locations.location.origin || !['http:','https:'].includes(part('protocol'))
          || part('username') || part('password'))return null;
      return {href:part('href'),origin:part('origin'),protocol:part('protocol'),
        host:part('host'),hostname:part('hostname'),port:part('port'),
        pathname:part('pathname'),search:part('search'),hash:part('hash')};
    }catch{return null;}
  }
  return {locations,baseAddress,baseCandidate,layoutBase,requestURL,resolveReflectedURL,readLinkPart,writeLinkPart,resolveHistory};
})
