((DOMException, styles, media, dom, allowInline) => {
  'use strict';
  const apply = Reflect.apply, get = WeakMap.prototype.get, set = WeakMap.prototype.set;
  const sheets = new WeakMap(), admitted = new WeakMap(), views = new WeakMap();
  const define = Object.defineProperty, number = Number.isFinite;
  const names = ['href','rel','integrity','nonce'];
  const sizes = {'xx-small':9,'x-small':10,'small':13,'medium':16,'large':18,'x-large':24,'xx-large':32,'xxx-large':48};
  const units = {px:1,pt:4/3,pc:16,in:96,cm:96/2.54,mm:96/25.4,q:96/101.6};
  const has = Object.hasOwn, MAX_DEPTH = 256;
  let ordered = [], version = -1, hasSheets = false;
  function append(list,value) { define(list,list.length,{value,writable:true,configurable:true}); }
  function remember(node,rules,inline) {
    if (inline && !allowInline) apply(set,admitted,[node,dom.attr(node,'style')]);
    if (!rules?.length) return;
    const attrs = [];
    for (let i=0;i<names.length;i++) append(attrs,dom.attr(node,names[i]));
    const source = dom.tag(node)==='style' ? dom.text(node) : null;
    apply(set,sheets,[node,{rules,attrs,source,compiled:null,mediaText:null,condition:null}]);
    hasSheets = true;
  }
  function currentSheets() {
    if (!hasSheets) return ordered;
    const latest = dom.version();
    if (version===latest) return ordered;
    const list = [], stack=[dom.document()];
    let visited=0;
    while(stack.length) {
      if(++visited>50000 || stack.length>50000)throw new DOMException('CSS tree limit exceeded','QuotaExceededError');
      const node=stack[stack.length-1];stack.length--;
      const sheet=apply(get,sheets,[node]);
      if(sheet)append(list,{node,sheet});
      const children=dom.children(node);
      for(let i=children.length-1;i>=0;i--)append(stack,children[i]);
    }
    version=latest;ordered=list;
    return ordered;
  }
  function sheetRules(record,width) {
    const {node,sheet}=record;
    for(let i=0;i<names.length;i++)if(dom.attr(node,names[i])!==sheet.attrs[i])return null;
    if(sheet.source===null ? dom.attr(node,'disabled')!==null : dom.text(node)!==sheet.source)return null;
    const query=dom.attr(node,'media');
    if(query!==null && query.length>4096)return null;
    if(query!==sheet.mediaText) {
      sheet.mediaText=query;
      sheet.condition=query ? media.condition(query) : null;
    }
    if(sheet.condition && !sheet.condition(width))return null;
    if(sheet.compiled)return sheet.compiled;
    const compiled=[];
    for(let i=0;i<sheet.rules.length;i++) {
      const rule=sheet.rules[i];
      try {
        const selector=dom.compile(rule.selector), conditions=[];
        for(let j=0;j<rule.media.length;j++)append(conditions,media.condition(rule.media[j]));
        append(compiled,{rule,selector,conditions});
      } catch(_) { /* The DOM selector subset may reject a renderer selector. */ }
    }
    sheet.compiled=compiled;
    return compiled;
  }
  function resolveSize(value,parent,root,width) {
    value=value.trim().toLowerCase();
    if(has(sizes,value))return sizes[value];
    if(value==='inherit' || value==='unset')return parent;
    if(value==='initial' || value==='revert' || value==='revert-layer')return 16;
    if(value==='larger')return parent*1.2;
    if(value==='smaller')return parent/1.2;
    const token=/^([+]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(px|pt|pc|in|cm|mm|q|em|rem|vw|%)?$/.exec(value);
    if(!token)return null;
    const size=+token[1],unit=token[2];
    if(!number(size) || (!unit && size!==0))return null;
    if(!unit)return 0;
    const px=size*(unit==='em'?parent:unit==='rem'?root:unit==='%'?parent/100:unit==='vw'?width/100:units[unit]);
    return number(px) && px<=1000000 ? px:null;
  }
  function computedFontSize(node) {
    const chain=[];
    for(let current=node;current && dom.isElement(current);current=dom.parent(current)) {
      if(chain.length>=MAX_DEPTH)throw new DOMException('CSS ancestor depth exceeded','QuotaExceededError');
      append(chain,current);
    }
    if(!chain.length || dom.parent(chain[chain.length-1])!==dom.document())return '';
    const active=currentSheets(), candidate=[], width=media.width();
    for(let i=0;i<active.length;i++){
      const rules=sheetRules(active[i],width);
      if(!rules)continue;
      for(let j=0;j<rules.length;j++){
        const item=rules[j];let matches=true;
        for(let k=0;k<item.conditions.length;k++)if(!item.conditions[k](width)){matches=false;break;}
        if(matches)append(candidate,item);
      }
    }
    let parent=16,root=16;
    const scope=chain[chain.length-1];
    for(let index=chain.length-1;index>=0;index--){
      const element=chain[index]; let px=parent, specificity=-1, priority=false;
      for(let i=0;i<candidate.length;i++){
        const item=candidate[i],{rule}=item;
        if((priority && !rule.important) || (priority===rule.important && rule.specificity<specificity))continue;
        if(!item.selector(scope)(element))continue;
        const value=resolveSize(rule.value,parent,root,width);
        if(value===null)continue;
        px=value;specificity=rule.specificity;priority=rule.important;
      }
      const raw=dom.attr(element,'style');
      if(raw!==null && (allowInline || apply(get,admitted,[element])===raw)){
        const inline=styles.fontDeclaration(raw);
        if(inline && (!priority || inline.priority==='important')){
          const value=resolveSize(inline.value,parent,root,width);
          if(value!==null)px=value;
        }
      }
      if(index===chain.length-1)root=px;
      parent=px;
    }
    return Math.round(parent*1000000)/1000000+'px';
  }
  function getComputedStyle(node,pseudo=null){
    if(!dom.isElement(node))throw new TypeError('getComputedStyle requires an Element');
    if(pseudo!==null && dom.string(pseudo)!=='')throw new DOMException('Pseudo-element styles are unsupported','NotSupportedError');
    let view=apply(get,views,[node]);
    if(!view){
      let tree=-1, revision=-1, width=-1, height=-1, result='';
      view=styles.computed(()=>{
        const latestTree=dom.version(), latestRevision=dom.styleVersion(), latestWidth=media.width();
        if(tree!==latestTree || revision!==latestRevision || width!==latestWidth || height!==media.height()){
          result=computedFontSize(node);
          tree=latestTree;revision=latestRevision;width=latestWidth;height=media.height();
        }
        return result;
      });
      apply(set,views,[node,view]);
    }
    return view;
  }
  return {remember,getComputedStyle};
})
