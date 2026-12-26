((DOMException, styles, media, dom, allowInline) => {
  'use strict';
  const apply = Reflect.apply, get = WeakMap.prototype.get, set = WeakMap.prototype.set;
  const admitted = new WeakMap(), views = new WeakMap();
  const define = Object.defineProperty, number = Number.isFinite, NativeMap=Map, NativeWeakMap=WeakMap;
  const blocks=new Set('html body div p main article section nav aside header footer h1 h2 h3 h4 h5 h6 ul ol pre form fieldset figure figcaption blockquote details summary'.split(' '));
  const hidden=new Set(['script','style','head','template','link','meta','title']);
  const inherited=new Set(['visibility','direction','color','font-weight','white-space','line-height']);
  const pxString=n=>Math.round(n*1000000)/1000000+'px';
  const names = ['href','rel','integrity','nonce'];
  const sizes = {'xx-small':9,'x-small':10,'small':13,'medium':16,'large':18,'x-large':24,'xx-large':32,'xxx-large':48};
  const units = {px:1,pt:4/3,pc:16,in:96,cm:96/2.54,mm:96/25.4,q:96/101.6};
  const has = Object.hasOwn, MAX_DEPTH = 256;
  let ordered = [], version = -1, hasSheets = false;
  const known = [];
  function append(list,value) { define(list,list.length,{value,writable:true,configurable:true}); }
  function remember(node,rules,inline) {
    if (inline && !allowInline) apply(set,admitted,[node,dom.attr(node,'style')]);
    if (!rules?.length) return;
    const attrs = [];
    for (let i=0;i<names.length;i++) append(attrs,dom.attr(node,names[i]));
    const source = dom.tag(node)==='style' ? dom.text(node) : null;
    append(known,{node,sheet:{rules,attrs,source,compiled:null,mediaText:null,condition:null,at:-1,width:null,height:null,used:null}});
    hasSheets = true;
  }
  // In the order of the document. Few elements are stylesheets, so where each of them is costs
  // less to find out than going through the tree.
  function currentSheets() {
    if (!hasSheets) return ordered;
    const latest = dom.version();
    if (version===latest) return ordered;
    const list=[];
    for(let i=0;i<known.length;i++){
      const route=dom.route(known[i].node);
      if(route)append(list,{node:known[i].node,sheet:known[i].sheet,route});
    }
    list.sort((a,b)=>{
      const shared=Math.min(a.route.length,b.route.length);
      for(let i=0;i<shared;i++)if(a.route[i]!==b.route[i])return a.route[i]-b.route[i];
      return a.route.length-b.route.length;
    });
    version=latest;ordered=list;
    return ordered;
  }
  function sheetRules(record,width) {
    const {node,sheet}=record;
    const height=media.height();
    if(sheet.at>=0 && sheet.width===width && sheet.height===height && !dom.edited(node,sheet.at))return sheet.used;
    sheet.used=readSheet(node,sheet,width);sheet.width=width;sheet.height=height;sheet.at=dom.now();
    return sheet.used;
  }
  function readSheet(node,sheet,width) {
    for(let i=0;i<names.length;i++)if(dom.attr(node,names[i])!==sheet.attrs[i])return null;
    if(sheet.source===null ? dom.attr(node,'disabled')!==null : dom.text(node)!==sheet.source)return null;
    const query=dom.attr(node,'media');
    if(query!==null && query.length>4096)return null;
    if(query!==sheet.mediaText) {
      sheet.mediaText=query;
      sheet.condition=query ? media.condition(query) : null;
    }
    if(sheet.condition && !sheet.condition(width))return null;
    if(!sheet.compiled){
      const compiled=[];
      for(let i=0;i<sheet.rules.length;i++){
        const rule=sheet.rules[i],conditions=[];
        for(let j=0;j<rule.media.length;j++)append(conditions,media.condition(rule.media[j]));
        append(compiled,{rule,conditions,selector:null,values:null,match:null,state:null,scope:null});
      }
      sheet.compiled=compiled;
    }
    return sheet.compiled;
  }
  let generation=null;
  // What the selectors of all the rules in use look at beyond an element and its surroundings.
  // A sibling of an element that `:has()` or `:empty` tests, and `[style]`, are rare enough to
  // start over at every change.
  function reach(sheets){
    const facts={relational:false,wide:false};
    for(const rules of sheets)for(const {rule:{selector}} of rules){
      if(selector.includes(':has(')){facts.relational=true;if(/:has\((?:[^()]|\([^()]*\))*?(?:^|[(,])\s*[+~]/i.test(selector) || /:has\(\s*[+~]/i.test(selector))facts.wide=true;}
      if(/:empty[^,{]*[+~]/i.test(selector))facts.wide=true;
      if(selector.includes('[style'))facts.wide=true;
    }
    return facts;
  }
  // Compile only selectors whose rightmost key actually occurs on a queried
  // element. Preserve source order across buckets when breaking cascade ties.
  function current(){
    const tree=dom.version(),revision=dom.styleVersion(),width=media.width(),height=media.height();
    if(generation && generation.tree===tree && generation.revision===revision && generation.floor===dom.floor() &&
       generation.width===width && generation.height===height)return generation;
    const active=currentSheets(),sheets=[];
    for(let i=0;i<active.length;i++){
      const rules=sheetRules(active[i],width);
      if(rules)append(sheets,rules);
    }
    let index,facts,kept=false;
    if(generation && width===generation.width && height===generation.height &&
       sheets.length===generation.sheets.length && sheets.every((s,i)=>s===generation.sheets[i])){
      ({index,facts}=generation);kept=!facts.wide;
    }else{
      index=new NativeMap();facts=reach(sheets);
      let order=0;
      for(const rules of sheets){
        for(const item of rules){
          if(!item.conditions.every(test=>test(width)))continue;
          const key=item.rule.key;
          let bucket=index.get(key);
          if(!bucket)index.set(key,bucket=[]);
          append(bucket,{item,order:order++});
        }
      }
    }
    if(!kept)dom.restart();
    const at=dom.settle(facts.relational);
    generation={tree,revision,width,height,sheets,index,facts,at,floor:dom.floor(),
      cache:kept?generation.cache:new NativeWeakMap(),winners:kept?generation.winners:new NativeWeakMap()};
    return generation;
  }
  function cascade(element,scope,pseudo,state){
    const index=state.index;
    const winners=new NativeMap();
    function offer(record,rank,order){
      const {name,priority}=record,previous=winners.get(name),important=priority==='important';
      if(previous && (previous.important!==important ? previous.important :
          previous.rank!==rank ? previous.rank>rank : previous.order>order))return;
      winners.set(name,{value:record.value,rank,important,order});
    }
    function collect(key){
      const bucket=index.get(key);
      if(!bucket)return;
      for(let i=0;i<bucket.length;i++){
        const {item,order}=bucket[i],rule=item.rule;
        if(rule.pseudo!==pseudo || item.selector===false)continue;
        if(!item.selector){
          try{item.selector=dom.compile(rule.selector);}
          catch(_){item.selector=false;continue;}
        }
        // One matcher serves every element until the tree changes, with what it learned about ancestors.
        if(item.state!==state || item.scope!==scope){item.match=item.selector(scope);item.state=state;item.scope=scope;}
        if(!item.match(element))continue;
        if(!item.values)item.values=styles.declarations(rule.declarations);
        for(const record of item.values.values())offer(record,rule.specificity,order);
      }
    }
    if(index.size){
      collect('');
      collect('t'+dom.tag(element).toLowerCase());
      const id=dom.attr(element,'id'),classes=dom.attr(element,'class');
      if(id)collect('#'+id);
      if(classes)for(const name of new Set(classes.split(/[\t\n\f\r ]+/)))if(name)collect('.'+name);
    }
    const raw=pseudo?null:dom.attr(element,'style');
    if(raw!==null && (allowInline || apply(get,admitted,[element])===raw)){
      for(const record of styles.declarations(raw).values())offer(record,Number.MAX_SAFE_INTEGER,0);
    }
    return winners;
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
  function length(value,font,root,base,state){
    const match=/^\+?(\d+(?:\.\d*)?|\.\d+)(px|em|rem|ch|vw|vh|%)?$/.exec(value.toLowerCase());
    if(!match)return null;
    const unit=match[2],n=+match[1];
    if(!unit)return n===0?0:null;
    if(unit==='%' && base===null)return null;
    const size=n*(unit==='em'?font:unit==='rem'?root:unit==='%'?base/100:unit==='ch'?10:
      unit==='vw'?state.width/100:unit==='vh'?state.height/100:1);
    return number(size) && size<=1000000?size:null;
  }
  function compute(node,scope,parent,pseudo,state){
    const winners=cascade(node,scope,pseudo,state), tag=dom.tag(node);
    if(!pseudo)state.winners.set(node,winners);
    const baseFont=parent?.font??16,baseRoot=parent?.root??16;
    const font=resolveSize(winners.get('font-size')?.value??'inherit',baseFont,baseRoot,state.width)??baseFont;
    const root=parent?baseRoot:font,records=new NativeMap();
    function put(name,value){records.set(name,{name,value,priority:''});}
    function read(name,fallback){
      let value=winners.get(name)?.value;
      if(value?.includes('var('))value=substitute(node,value,state,0);
      if(value==='inherit' || (inherited.has(name) && (!value || value==='unset')))
        return parent?.records.get(name)?.value??fallback;
      return !value || value==='unset' || value==='initial' || value==='revert' || value==='revert-layer'?fallback:value;
    }
    put('font-size',pxString(font));
    const display=read('display',pseudo?'inline':hidden.has(tag) || dom.attr(node,'hidden')!==null?'none':
        blocks.has(tag)?'block':tag==='li'?'list-item':'inline').toLowerCase();
    put('display',display);
    put('visibility',read('visibility','visible'));
    const direction=pseudo?null:dom.attr(node,'dir')?.toLowerCase();
    put('direction',!winners.has('direction') && (direction==='rtl'||direction==='ltr')?
      direction:read('direction','ltr'));
    put('color',read('color','black'));
    put('background-color',read('background-color','transparent'));
    put('font-weight',read('font-weight','normal'));
    put('white-space',read('white-space','normal'));
    put('box-sizing',read('box-sizing','content-box'));
    put('position',read('position','static'));
    const opacity=read('opacity','1');
    put('opacity',String(Math.min(1,Math.max(0,opacity.endsWith('%')?parseFloat(opacity)/100:+opacity))));
    const line=read('line-height','normal');
    const lineHeight=/^\+?(?:\d+(?:\.\d*)?|\.\d+)$/.test(line)?font*Number(line):length(line,font,root,font,state);
    put('line-height',lineHeight===null?'normal':pxString(lineHeight));
    put('content',read('content',pseudo?'none':'normal'));
    const omitted=!!parent?.omitted || display==='none';
    function dimension(name,base,viewport){
      let size=null;
      for(const prefix of ['','max-','min-']){
        const prop=prefix+name,raw=read(prop,prefix==='max-'?'none':'auto');
        let used=length(raw,font,root,base,state);
        if(!prefix && raw==='auto' && viewport)used=base;
        if(!prefix)size=used;
        else if(size!==null && used!==null)size=prefix==='max-'?Math.min(size,used):Math.max(size,used);
        put(prop,used===null?raw:pxString(used));
      }
      return omitted?0:size;
    }
    const viewport=!pseudo && (node===scope || tag==='body' && dom.parent(node)===scope);
    const width=dimension('width',parent?.available??state.width,viewport);
    const height=dimension('height',parent?parent.height:state.height,viewport);
    return {records,font,root,width,height,available:width??parent?.available??state.width,omitted};
  }
  function resolved(node,pseudo=''){
    const state=current(),chain=[];
    let at=node,result=null,scope=null;
    while(dom.isElement(at)){
      result=apply(get,state.cache,[at]);
      if(result?.checked===state){scope=result.scope;break;}
      result=null;
      if(chain.length>=MAX_DEPTH)throw new DOMException('CSS ancestor depth exceeded','QuotaExceededError');
      append(chain,at);at=dom.parent(at);
    }
    if(!result){
      if(at!==dom.document())return null;
      scope=chain[chain.length-1];
    }
    state.scope=scope;
    for(let i=chain.length-1;i>=0;i--){
      const element=chain[i],from=result,above=i===chain.length-1?at:chain[i+1],earlier=apply(get,state.cache,[element]);
      if(earlier && earlier.from===from && earlier.scope===scope && dom.fresh(element,above,earlier.at))result=earlier;
      else{
        result=compute(element,scope,from,'',state);
        result.scope=scope;result.from=from;result.at=state.at;
        apply(set,state.cache,[element,result]);
      }
      result.checked=state;
    }
    if(!result || !pseudo)return result;
    if(!result.pseudos)result.pseudos=new NativeMap();
    if(!result.pseudos.has(pseudo))result.pseudos.set(pseudo,compute(node,scope,result,pseudo,state));
    return result.pseudos.get(pseudo);
  }
  function getComputedStyle(node,pseudo=null){
    if(!dom.isElement(node))throw new TypeError('getComputedStyle requires an Element');
    let name='';
    if(pseudo!==null && (name=dom.string(pseudo))!==''){
      const match=/^(?:::?(before|after|first-line|first-letter)|::(marker|placeholder))$/i.exec(name);
      if(!match)throw new DOMException('Unsupported pseudo-element','NotSupportedError');
      name=(match[1]??match[2]).toLowerCase();
    }
    let objects=apply(get,views,[node]);
    if(!objects){objects=new NativeMap();apply(set,views,[node,objects]);}
    let view=objects.get(name);
    if(!view){
      view=styles.computed(()=>resolved(node,name)?.records??new NativeMap(),key=>lookup(node,key,name));
      objects.set(name,view);
    }
    return view;
  }
  // The functions of a `transform` as the one matrix they amount to, which is all that a script
  // may read; null for what cannot be told here. Columns first, as `matrix3d()` lists them.
  function matrix(value,node,result,state){
    if(value.toLowerCase()==='none')return 'none';
    const pattern=/\s*([a-z0-9]+)\(([^()]*)\)\s*/iy,turns={deg:1,grad:0.9,rad:180/Math.PI,turn:360};
    let total=[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1],flat=true,box=null;
    const angle=text=>{
      const match=/^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(deg|grad|rad|turn)?$/i.exec(text);
      return !match || !match[2] && +match[1]?NaN:match[1]*(turns[(match[2]??'deg').toLowerCase()])*Math.PI/180;
    };
    const factor=text=>text===''?NaN:text.endsWith('%')?+text.slice(0,-1)/100:+text;
    const distance=(text,axis)=>{
      const sign=text[0]==='-'?-1:1,size=sign<0 || text[0]==='+'?text.slice(1):text;
      if(size.endsWith('%') && axis<2)box??=dom.box(node);
      return sign*(length(size,result.font,result.root,axis<2 && box?box[axis]:null,state)??NaN);
    };
    for(let at=0;at<value.length;at=pattern.lastIndex){
      pattern.lastIndex=at;
      const match=pattern.exec(value);
      if(!match)return null;
      const name=match[1].toLowerCase(),given=match[2].trim().split(/\s*,\s*/);
      const next=[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1],axis='xyz'.indexOf(name.at(-1));
      let most=1;
      if(name==='matrix' || name==='matrix3d'){
        const numbers=given.map(factor);most=name==='matrix'?6:16;
        if(numbers.length!==most)return null;
        const places=most===6?[0,1,4,5,12,13]:numbers.map((_,index)=>index);
        numbers.forEach((number,index)=>{next[places[index]]=number;});
        flat&&=most===6;
      }else if(/^translate(?:[xyz]|3d)?$/.test(name)){
        most=name==='translate'?2:name==='translate3d'?3:1;
        if(axis>=0)next[12+axis]=distance(given[0],axis);
        else given.forEach((text,index)=>{next[12+index]=distance(text,index);});
        flat&&=name!=='translate3d' && axis!==2;
      }else if(/^scale(?:[xyz]|3d)?$/.test(name)){
        most=name==='scale'?2:name==='scale3d'?3:1;
        if(axis>=0)next[axis*5]=factor(given[0]);
        else{given.forEach((text,index)=>{next[index*5]=factor(text);});if(given.length===1)next[5]=next[0];}
        flat&&=name!=='scale3d' && axis!==2;
      }else if(/^rotate[xyz]?$/.test(name)){
        const turn=angle(given[0]),sin=Math.sin(turn),cos=Math.cos(turn);
        // The two axes that turn into each other.
        const [from,to]=axis===0?[1,2]:axis===1?[2,0]:[0,1];
        next[from*5]=next[to*5]=cos;next[from*4+to]=sin;next[to*4+from]=-sin;
        flat&&=axis<0 || axis===2;
      }else if(/^skew[xy]?$/.test(name)){
        most=name==='skew'?2:1;
        if(axis!==1)next[4]=Math.tan(angle(given[0]));
        if(axis===1 || given.length>1)next[1]=Math.tan(angle(given[axis===1?0:1]));
      }else if(name==='perspective'){
        if(given[0]!=='none')next[11]=-1/Math.max(1,distance(given[0],2));
        flat=false;
      }else return null;
      if(given.length>most)return null;
      total=total.map((_,index)=>{
        let sum=0;
        for(let i=0;i<4;i++)sum+=total[index%4+i*4]*next[(index>>2)*4+i];
        return sum;
      });
    }
    if(!total.every(number))return null;
    const shown=total.map(value=>String(+value.toFixed(6)+0));
    return flat?'matrix('+[0,1,4,5,12,13].map(index=>shown[index]).join(', ')+')':'matrix3d('+shown.join(', ')+')';
  }
  // Properties that nothing here computes ahead: what the cascade says, else the initial value.
  function winnersOf(node,pseudo,state){
    if(pseudo)return cascade(node,state.scope,pseudo,state);
    let winners=state.winners.get(node);
    if(!winners){winners=cascade(node,state.scope,'',state);state.winners.set(node,winners);}
    return winners;
  }
  function variable(node,name,state,depth){
    for(let at=node,steps=0;dom.isElement(at) && steps<MAX_DEPTH;at=dom.parent(at),steps++){
      const value=winnersOf(at,'',state).get(name)?.value;
      if(value===undefined || value==='inherit' || value==='unset')continue;
      return value==='initial'?'':substitute(at,value,state,depth+1);
    }
    return '';
  }
  function lookup(node,name,pseudo=''){
    const result=resolved(node,pseudo);
    // Nothing moves in a terminal, so a script never has a transition to wait for.
    const initial=initials.get(name)??'';
    if(!result || /^(?:-webkit-)?(?:transition|animation)/.test(name))return initial;
    const state=current();
    if(name.startsWith('--')){const value=variable(node,name,state,0);return value==='unset'?'':value;}
    for(let at=node,steps=0;dom.isElement(at) && steps<MAX_DEPTH;at=dom.parent(at),steps++){
      let value=winnersOf(at,pseudo,state).get(name)?.value;pseudo='';
      if(value!==undefined)value=substitute(at,value,state,0);
      if(value==='initial' || value==='revert')return initial;
      if(value===undefined || value==='unset' || value==='inherit'){
        if(value==='inherit' || passedOn.has(name))continue;
        return initial;
      }
      if(name==='transform')return matrix(value,node,result,state)??value;
      const size=length(value,result.font,result.root,null,state);
      return size===null || !/[a-z]$/i.test(value)?value:pxString(size);
    }
    return initial;
  }
  // var() with its fallback, as far as the limits on one value go.
  function substitute(node,value,state,depth){
    for(let from=0,count=0;count<32;count++){
      const start=value.indexOf('var(',from);
      if(start<0)return value;
      let end=start+4,open=1,comma=-1;
      for(;end<value.length && open;end++){
        const c=value[end];
        if(c==='(')open++;else if(c===')')open--;else if(c===',' && open===1 && comma<0)comma=end;
      }
      const name=value.slice(start+4,comma<0?end-1:comma).trim();
      let part=depth<8 && name.startsWith('--')?variable(node,name,state,depth):'';
      if((!part || part==='unset') && comma>=0 && depth<8)part=substitute(node,value.slice(comma+1,end-1).trim(),state,depth+1);
      if(!part || part==='unset')return 'unset';
      value=value.slice(0,start)+part+value.slice(end);from=start+part.length;
      if(value.length>4096)return 'unset';
    }
    return value;
  }
  const passedOn=new Set('cursor text-align text-align-last text-transform text-indent text-shadow text-wrap letter-spacing word-spacing word-break word-wrap overflow-wrap hyphens tab-size writing-mode quotes font-family font-style font-variant font-stretch list-style list-style-type list-style-position list-style-image border-collapse border-spacing caption-side pointer-events fill stroke stroke-width caret-color accent-color color-scheme orphans widows user-select -webkit-text-fill-color'.split(' '));
  const initials=new NativeMap(('margin-top:0px;margin-right:0px;margin-bottom:0px;margin-left:0px;padding-top:0px;padding-right:0px;padding-bottom:0px;padding-left:0px;border-top-width:0px;border-right-width:0px;border-bottom-width:0px;border-left-width:0px;border-top-style:none;border-right-style:none;border-bottom-style:none;border-left-style:none;border-top-color:currentcolor;border-right-color:currentcolor;border-bottom-color:currentcolor;border-left-color:currentcolor;border-radius:0px;'
    +'top:auto;right:auto;bottom:auto;left:auto;z-index:auto;float:none;clear:none;order:0;cursor:auto;transform:none;transform-origin:0px 0px;translate:none;scale:none;rotate:none;perspective:none;filter:none;backdrop-filter:none;mix-blend-mode:normal;will-change:auto;contain:none;content-visibility:visible;clip:auto;clip-path:none;resize:none;zoom:1;appearance:none;overflow-x:visible;overflow-y:visible;overflow-wrap:normal;scroll-behavior:auto;scroll-snap-type:none;touch-action:auto;pointer-events:auto;user-select:auto;'
    +'flex-direction:row;flex-grow:0;flex-shrink:1;flex-basis:auto;flex-wrap:nowrap;align-items:normal;align-content:normal;align-self:auto;justify-content:normal;justify-items:normal;justify-self:auto;row-gap:normal;column-gap:normal;grid-template-columns:none;grid-template-rows:none;grid-template-areas:none;grid-auto-flow:row;grid-auto-rows:auto;grid-auto-columns:auto;grid-row-start:auto;grid-row-end:auto;grid-column-start:auto;grid-column-end:auto;column-count:auto;'
    +'text-align:start;text-transform:none;text-decoration:none;text-decoration-line:none;text-indent:0px;text-overflow:clip;text-shadow:none;letter-spacing:normal;word-spacing:0px;word-break:normal;hyphens:manual;tab-size:8;vertical-align:baseline;writing-mode:horizontal-tb;font-family:monospace;font-style:normal;font-variant:normal;font-stretch:100%;list-style-type:disc;list-style-position:outside;list-style-image:none;'
    +'background-image:none;background-position:0% 0%;background-size:auto;background-repeat:repeat;background-attachment:scroll;box-shadow:none;outline-width:0px;outline-style:none;outline-color:currentcolor;border-collapse:separate;border-spacing:0px;object-fit:fill;object-position:50% 50%;aspect-ratio:auto;color-scheme:normal;accent-color:auto;'
    +'transition:none;transition-property:none;transition-duration:0s;transition-delay:0s;transition-timing-function:ease;animation:none;animation-name:none;animation-duration:0s;animation-delay:0s;animation-iteration-count:1;animation-direction:normal;animation-fill-mode:none;animation-play-state:running;animation-timing-function:ease;-webkit-line-clamp:none').split(';').map(entry=>entry.split(':')));
  function measure(node){
    const result=resolved(node);
    return {width:result?.width??0,height:result?.height??0,omitted:!result || result.omitted};
  }
  return {remember,getComputedStyle,measure};
})
