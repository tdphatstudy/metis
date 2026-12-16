// CSSOM access to <style> elements: CSS-in-JS libraries insert their rules here
// instead of writing text. Inserted rules replace the element's text in the
// snapshot, so the renderer applies them under the same CSP check and limits.
// Linked stylesheets are not exposed: their text must stay unreadable to scripts.
((DOMException, dom) => {
  'use strict';
  const MAX_RULES=20000,MAX_LENGTH=1000000;
  const sheets=new WeakMap(),token={};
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
    #owner;#source;#rules=[];#length=0;#changed=false;
    constructor(key,owner){
      if(key!==token)throw new TypeError('Constructed stylesheets are unsupported');
      this.#owner=owner;this.#load();
    }
    #load(){
      this.#source=dom.text(this.#owner);
      this.#rules=split(this.#source).rules.map(text=>new CSSRule(token,text,this));
      this.#length=this.#source.length;this.#changed=false;
    }
    // Changing the element's text discards inserted rules, as it creates a new sheet.
    #current(){if(dom.text(this.#owner)!==this.#source)this.#load();return this.#rules;}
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
    static override(sheet){const rules=sheet.#current();return sheet.#changed?rules.map(rule=>rule.cssText).join('\n'):null;}
  }
  const override=CSSStyleSheet.override;delete CSSStyleSheet.override;
  function sheet(element){
    if(!dom.connected(element))return null;
    let value=sheets.get(element);
    if(!value)sheets.set(element,value=new CSSStyleSheet(token,element));
    return value;
  }
  return {CSSStyleSheet,CSSRule,sheet,override:element=>{const value=sheets.get(element);return value?override(value):null;}};
})
