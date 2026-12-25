// CSSOM access to <style> elements and sheets made by `new CSSStyleSheet()`: CSS-in-JS libraries
// and web components insert their rules here instead of writing text. Inserted rules replace the element's text in the
// snapshot, so the renderer applies them under the same CSP check and limits.
// Linked stylesheets are not exposed: their text must stay unreadable to scripts.
((DOMException, dom) => {
  'use strict';
  const MAX_RULES=20000,MAX_LENGTH=1000000;
  const sheets=new WeakMap(),token={},MAX_ADOPTED=256;
  const defineProperty=Object.defineProperty,PromiseClass=Promise;
  // Splits source at top-level rules, skipping strings, comments and nested blocks.
  function split(source){
    const rules=[];let start=0,depth=0;
    const push=end=>{const rule=source.slice(start,end).trim();if(rule && rule!==';')rules.push(rule);start=end;};
    for(let i=0;i<source.length;i++){
      const c=source[i];
      if(c==='\\')i++;
      else if(c==='/' && source[i+1]==='*'){
        const end=source.indexOf('*/',i+2),blank=start===i;
        i=end<0?source.length:end+1;
        if(blank)start=i+1;
      }else if(c==='"' || c==="'"){
        for(i++;i<source.length && source[i]!==c;i++)if(source[i]==='\\')i++;
      }else if(c==='{' || c==='(' || c==='[')depth++;
      else if(c==='}' || c===')' || c===']'){
        if(depth)depth--;
        if(!depth && c==='}')push(i+1);
      }else if(c===';' && !depth)push(i+1);
    }
    return {rules,rest:source.slice(Math.min(start,source.length)).trim(),depth};
  }
  class CSSRule{
    #text;#sheet;
    constructor(key,text,sheet){
      if(key!==token)throw new TypeError('Illegal constructor');
      this.#text=text;this.#sheet=sheet;
    }
    get cssText(){return this.#text;}
    get parentStyleSheet(){return this.#sheet;}
    get selectorText(){return this.#text[0]==='@'?undefined:this.#text.slice(0,this.#text.indexOf('{')).trim();}
  }
  class CSSStyleSheet{
    #owner=null;#source;#rules=[];#length=0;#changed=false;#disabled=false;#media='';
    constructor(key,owner){
      if(key===token){this.#owner=owner;this.#load();return;}
      const media=key?.media;
      this.#media=media==null?'':dom.string(typeof media==='object'?media.mediaText??'':media).trim();
      if(this.#media.length>4096)throw new DOMException('Media query size limit','QuotaExceededError');
      this.#disabled=!!key?.disabled;
    }
    #load(){
      this.#source=dom.text(this.#owner);
      this.#rules=split(this.#source).rules.map(text=>new CSSRule(token,text,this));
      this.#length=this.#source.length;this.#changed=false;
    }
    // Changing the element's text discards inserted rules, as it creates a new sheet.
    #current(){if(this.#owner && dom.text(this.#owner)!==this.#source)this.#load();return this.#rules;}
    // Only a constructed sheet can be given new text. Imports in it are ignored, as in a browser.
    replaceSync(text){
      if(this.#owner)throw new DOMException('Only constructed stylesheets can be replaced','NotAllowedError');
      if(!arguments.length)throw new TypeError('replaceSync requires a text');
      text=dom.string(text);
      if(text.length>MAX_LENGTH)throw new DOMException('Stylesheet size limit','QuotaExceededError');
      const {rules,rest,depth}=split(text);
      if(depth && rest)rules.push(rest+'}'.repeat(depth));
      if(rules.length>MAX_RULES)throw new DOMException('Stylesheet size limit','QuotaExceededError');
      this.#rules=rules.filter(rule=>!/^@import\b/i.test(rule)).map(rule=>new CSSRule(token,rule,this));
      this.#length=text.length;dom.changed();
    }
    replace(text){return new PromiseClass(resolve=>{this.replaceSync(text);resolve(this);});}
    get disabled(){return this.#disabled;}
    set disabled(value){this.#disabled=!!value;dom.changed();}
    get media(){return {mediaText:this.#media,length:this.#media?this.#media.split(',').length:0};}
    get type(){return 'text/css';}
    get href(){return null;}
    get ownerNode(){return this.#owner;}
    get cssRules(){
      const list=this.#current().slice();
      Object.defineProperty(list,'item',{value:index=>list[index]??null});
      return Object.freeze(list);
    }
    get rules(){return this.cssRules;}
    insertRule(rule,index=0){
      if(!arguments.length)throw new TypeError('insertRule requires a rule');
      rule=dom.string(rule).trim();index=Number(index)>>>0;
      const rules=this.#current(),parsed=split(rule);
      // As in CSS parsing, the end of the text closes an open block.
      if(parsed.rules.length+(parsed.depth && parsed.rest?1:0)!==1 || !parsed.depth && parsed.rest || rule[0]==='{')
        throw new DOMException('Expected exactly one CSS rule','SyntaxError');
      if(index>rules.length)throw new DOMException('Rule index is out of range','IndexSizeError');
      if(rules.length>=MAX_RULES || this.#length+rule.length>MAX_LENGTH)throw new DOMException('Stylesheet size limit','QuotaExceededError');
      rules.splice(index,0,new CSSRule(token,rule+(parsed.depth?'}'.repeat(parsed.depth):''),this));
      this.#length+=rule.length;this.#changed=true;dom.changed();
      return index;
    }
    deleteRule(index){
      const rules=this.#current();index=Number(index)>>>0;
      if(index>=rules.length)throw new DOMException('Rule index is out of range','IndexSizeError');
      this.#length-=rules.splice(index,1)[0].cssText.length;this.#changed=true;dom.changed();
    }
    addRule(selector,style,index=this.#current().length){this.insertRule(`${selector}{${style}}`,index);return -1;}
    removeRule(index=0){this.deleteRule(index);}
    static override(sheet){
      if(sheet.#disabled)return '';
      const rules=sheet.#current();
      return sheet.#changed?rules.map(rule=>rule.cssText).join('\n'):null;
    }
    static adoptable(value){
      if(typeof value!=='object' || value===null || !(#owner in value))throw new TypeError('Not a CSSStyleSheet');
      if(value.#owner)throw new DOMException('Only constructed stylesheets can be adopted','NotAllowedError');
      return value;
    }
    static isEmpty(sheet){return sheet.#disabled || !sheet.#rules.length;}
    static text(sheet){
      if(isEmpty(sheet))return '';
      const text=sheet.#rules.map(rule=>rule.cssText).join('\n');
      return sheet.#media?`@media ${sheet.#media}{${text}}`:text;
    }
  }
  const {override,adoptable,isEmpty,text:sheetText}=CSSStyleSheet;
  delete CSSStyleSheet.override;delete CSSStyleSheet.adoptable;delete CSSStyleSheet.isEmpty;delete CSSStyleSheet.text;
  // The sheets of a document or shadow root. Scripts replace the list or push onto it.
  const adopted=new WeakMap();let adopting=false;
  function adoptedList(root){
    let entry=adopted.get(root);
    if(!entry){
      const list=[];
      const view=new Proxy(list,{
        set(target,key,value){
          if(key!=='length'){
            if(target.length>=MAX_ADOPTED)throw new DOMException('Too many adopted stylesheets','QuotaExceededError');
            adoptable(value);adopting=true;
          }
          target[key]=value;dom.changed();return true;
        },
        defineProperty(){return false;},
        deleteProperty(target,key){const done=Reflect.deleteProperty(target,key);dom.changed();return done;},
      });
      adopted.set(root,entry={list,view});
    }
    return entry;
  }
  function setAdopted(root,values){
    const next=[...values].map(adoptable),{view}=adoptedList(root);
    if(next.length>MAX_ADOPTED)throw new DOMException('Too many adopted stylesheets','QuotaExceededError');
    view.length=0;
    for(let i=0;i<next.length;i++)view[i]=next[i];
  }
  // Each sheet once, in cascade order: of several mentions the last one counts.
  function adoptedSheets(root){
    const list=adopting?adopted.get(root)?.list:null,result=[];
    if(list)for(let i=0;i<list.length;i++)if(list[i] && list.lastIndexOf(list[i])===i && !isEmpty(list[i]))result.push(list[i]);
    return result;
  }
  function defineAdopted(prototype,check){
    defineProperty(prototype,'adoptedStyleSheets',{enumerable:true,configurable:true,
      get(){check(this);return adoptedList(this).view;},
      set(values){check(this);setAdopted(this,values);},
    });
  }
  function sheet(element){
    if(!dom.connected(element))return null;
    let value=sheets.get(element);
    if(!value)sheets.set(element,value=new CSSStyleSheet(token,element));
    return value;
  }
  return {CSSStyleSheet,CSSRule,sheet,defineAdopted,adoptedSheets,sheetText,override:element=>{const value=sheets.get(element);return value?override(value):null;}};
})
