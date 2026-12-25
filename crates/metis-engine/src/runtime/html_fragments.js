((parser, DOMException, dom) => {
  'use strict';
  const {parse:parseDocument,parseFragment,serialize}=parser;
  // Keep the adapter table private. Page scripts have no parser callbacks into
  // the broker; all parsing, AST allocation and DOM construction stay in this VM.
  const adapter=Object.assign(Object.create(null),parser.adapter);
  const HTML='http://www.w3.org/1999/xhtml';
  const create=Object.create,keys=Object.keys,apply=Reflect.apply;
  const string=String;
  const MAX_TEXT=1048576,MAX_NODES=50000,MAX_DEPTH=256;
  function quota(){throw new DOMException('HTML fragment exceeds parsing limits','QuotaExceededError');}
  function check(element){dom.name(element);if(!dom.isHTML(element))throw new DOMException('XML fragment parsing/serialization is unsupported','NotSupportedError');}
  function attributeList(element){
    const source=dom.attrs(element),result=[];
    for(const name of keys(source)){
      const attribute={name,value:source[name]};
      const colon=name.indexOf(':');
      if(colon>0){
        const prefix=name.slice(0,colon),namespace=prefix==='xml'?'http://www.w3.org/XML/1998/namespace':prefix==='xmlns'?'http://www.w3.org/2000/xmlns/':prefix==='xlink'?'http://www.w3.org/1999/xlink':null;
        if(namespace){attribute.name=name.slice(colon+1);attribute.prefix=prefix;attribute.namespace=namespace;}
      }else if(name==='xmlns')attribute.namespace='http://www.w3.org/2000/xmlns/';
      result.push(attribute);
    }
    return result;
  }
  function astElement(element){
    const name=dom.name(element);
    return adapter.createElement(name.localName,name.namespaceURI,attributeList(element));
  }
  function context(element){
    const result=astElement(element);let cursor=result,parent=dom.parent(element),depth=0;
    while(parent && dom.type(parent)===1){
      if(++depth>MAX_DEPTH)quota();
      const ancestor=astElement(parent);cursor.parentNode=ancestor;cursor=ancestor;parent=dom.parent(parent);
    }
    return result;
  }
  function boundedAdapter(){
    const result=Object.assign(create(null),adapter);let allocations=0;
    for(const name of ['createDocument','createDocumentFragment','createElement','createCommentNode','createTextNode']){
      const method=adapter[name];result[name]=(...args)=>{if(++allocations>MAX_NODES)quota();return apply(method,adapter,args);};
    }
    // Upstream's text helpers call the default table directly, so override them
    // too: text nodes must count even when interleaved with formatting elements.
    result.insertText=(parent,text)=>{
      const previous=parent.childNodes[parent.childNodes.length-1];
      if(previous && adapter.isTextNode(previous))previous.value+=text;
      else adapter.appendChild(parent,result.createTextNode(text));
    };
    result.insertTextBefore=(parent,text,reference)=>{
      const previous=parent.childNodes[parent.childNodes.indexOf(reference)-1];
      if(previous && adapter.isTextNode(previous))previous.value+=text;
      else adapter.insertBefore(parent,result.createTextNode(text),reference);
    };
    return result;
  }
  function validate(tree){
    const pending=[[tree,0]];let nodes=0;
    while(pending.length){
      const [node,depth]=pending.pop();if(depth>MAX_DEPTH || ++nodes>MAX_NODES || nodes+dom.allocated()+2>MAX_NODES)quota();
      if(node.tagName && !/^[A-Za-z][A-Za-z0-9-]*$/.test(node.tagName))throw new DOMException('Element name is outside the supported snapshot subset','NotSupportedError');
      if(node.content)pending.push([node.content,depth+1]);
      for(const child of node.childNodes || [])pending.push([child,depth+1]);
    }
  }
  function materialize(tree,owner,result){
    const pending=[[tree,result,owner]];
    while(pending.length){
      const [source,parent,document]=pending.pop();
      for(const child of source.childNodes || []){
        let data;
        if(child.nodeName==='#text')data={tag:'#text',text:child.value};
        else if(child.nodeName==='#comment')data={tag:'#comment',text:child.data};
        else if(child.nodeName==='#documentType')
          data={tag:'#doctype',text:child.name,attrs:{publicId:child.publicId,systemId:child.systemId}};
        else {
          const attrs=create(null),attribute_namespaces=create(null);
          for(const attribute of child.attrs){
            const key=attribute.prefix?attribute.prefix+':'+attribute.name:attribute.name;
            attrs[key]=attribute.value;
            if(attribute.namespace)attribute_namespaces[key]=[attribute.namespace,attribute.name];
          }
          // Fragment-inserted scripts are inert. Inline event attributes stay
          // text-only too, until their CSP admission can be implemented without
          // exposing compilation or policy callbacks to untrusted JavaScript.
          data={tag:child.tagName,namespace:child.namespaceURI,attrs,attribute_namespaces,skipHandlers:true};
        }
        const node=dom.make(data,document);dom.append(parent,node);
        if(child.content){const content=dom.content(node);pending.push([child.content,content,dom.owner(content)]);}
        if(child.childNodes?.length)pending.push([child,node,document]);
      }
    }
    return result;
  }
  function parse(element,value,owner){
    check(element);
    return parseIn(context(element),value,owner);
  }
  function parseAt(parent,value,adjacent=false){
    if(dom.type(parent)===1){
      check(parent);
      const name=dom.name(parent);
      if(!adjacent || name.namespaceURI!==HTML || name.localName!=='html')
        return parse(parent,value,dom.owner(parent));
    }
    return parseIn(adapter.createElement('body',HTML,[]),value,dom.owner(parent));
  }
  function parseIn(contextNode,value,owner){
    if(value.length>MAX_TEXT)quota();
    const tree=parseFragment(contextNode,value,{treeAdapter:boundedAdapter(),scriptingEnabled:true});
    validate(tree);
    return materialize(tree,owner,dom.createFragment(owner));
  }
  function set(element,value,target=dom.content(element)||element){
    if(value===null)value='';else {if(typeof value==='symbol')throw new TypeError('Cannot convert Symbol to DOMString');value=string(value);}
    const fragment=parse(element,value,dom.owner(target));
    // Build and validate before replacing to preserve the old children on failure.
    dom.replace(target,fragment);
  }
  function get(element,sourceRoot=element,outer=false){
    check(element);
    const root=astElement(element),pending=[[sourceRoot,root,0]];let count=1,units=0;
    while(pending.length){
      const [source,target,depth]=pending.pop();if(depth>MAX_DEPTH)quota();
      let destination=target;const content=dom.content(source);
      if(content){if(++count>MAX_NODES)quota();destination=adapter.createDocumentFragment();adapter.setTemplateContent(target,destination);}
      for(const child of dom.children(content||source)){
        if(depth+1>MAX_DEPTH)quota();
        const type=dom.type(child);let node;
        if(type===1){
          node=astElement(child);const name=dom.name(child);
          if(name.prefix!==null && dom.content(child))throw new DOMException('Prefixed template serialization is unsupported','NotSupportedError');
          if(name.prefix!==null)node.tagName=name.prefix+':'+name.localName;
          for(const attribute of node.attrs)units+=attribute.name.length+attribute.value.length+4;
          pending.push([child,node,depth+1]);
        }else if(type===3 || type===4){const text=dom.text(child);units+=text.length;node=adapter.createTextNode(text);}
        else if(type===8){const text=dom.text(child);units+=text.length;node=adapter.createCommentNode(text);}
        else continue;
        if(units>MAX_TEXT || ++count>MAX_NODES)quota();adapter.appendChild(destination,node);
      }
    }
    let container=root;
    if(outer){
      container=adapter.createDocumentFragment();
      const name=dom.name(element);
      if(name.prefix!==null)root.tagName=name.prefix+':'+name.localName;
      for(const attribute of root.attrs)units+=attribute.name.length+attribute.value.length+4;
      if(units>MAX_TEXT)quota();
      adapter.appendChild(container,root);
    }
    const output=serialize(container,{treeAdapter:adapter,scriptingEnabled:true});if(output.length>MAX_TEXT*2)quota();return output;
  }
  // A small XML reader: namespaces, comments, CDATA and the built-in entities. A DOCTYPE is passed
  // over, so a document cannot define entities that grow or name other files.
  const XML='http://www.w3.org/XML/1998/namespace',XMLNS='http://www.w3.org/2000/xmlns/';
  const entities={__proto__:null,lt:'<',gt:'>',amp:'&',quot:'"',apos:"'"};
  function parseXML(source,type){
    if(source.length>MAX_TEXT)quota();
    const owner=dom.xmlDocument(type);
    try{readXML(source,owner);return owner;}
    catch(error){
      if(error instanceof DOMException)throw error;
      const failed=dom.xmlDocument(type),PARSER='http://www.mozilla.org/newlayout/xml/parsererror.xml';
      const root=dom.make({tag:'parsererror',namespace:PARSER,attrs:create(null),skipHandlers:true},failed);
      dom.append(failed,root);
      dom.append(root,dom.make({tag:'#text',text:'XML Parsing Error: '+error.message},failed));
      return failed;
    }
  }
  function readXML(source,owner){
    let at=0,nodes=0,root=false;
    const bad=message=>{throw new SyntaxError(message+' at line '+(source.slice(0,at).split('\n').length));};
    const until=(end,what)=>{const stop=source.indexOf(end,at);if(stop<0)bad('Unfinished '+what);const text=source.slice(at,stop);at=stop+end.length;return text;};
    const decode=text=>{
      if(!text.includes('&'))return text;
      return text.replace(/&([^;&]{0,40});?/g,(all,name)=>{
        if(!all.endsWith(';'))bad('Stray &');
        const code=/^#(?:x([0-9a-f]{1,6})|([0-9]{1,7}))$/i.exec(name);
        if(code){const value=code[1]?parseInt(code[1],16):+code[2];if(!value || value>0x10ffff || value>=0xd800 && value<=0xdfff)bad('Invalid character');return String.fromCodePoint(value);}
        if(entities[name]===undefined)bad('Unknown entity '+name);
        return entities[name];
      });
    };
    const name=/[A-Za-z_][\w.-]*(?::[A-Za-z_][\w.-]*)?/y,space=/[ \t\r\n]*/y;
    const read=pattern=>{pattern.lastIndex=at;const found=pattern.exec(source);if(!found)bad('Unexpected character');at=pattern.lastIndex;return found[0];};
    const split=(qualified,scope,element)=>{
      const colon=qualified.indexOf(':');
      if(colon<0)return [null,qualified,element?scope['']??null:null];
      const prefix=qualified.slice(0,colon);
      if(prefix==='xml')return [prefix,qualified.slice(4),XML];
      if(!scope[prefix])bad('Unknown prefix '+prefix);
      return [prefix,qualified.slice(colon+1),scope[prefix]];
    };
    const open=[{node:owner,scope:create(null)}];
    const add=data=>{if(++nodes+dom.allocated()+2>MAX_NODES)quota();const node=dom.make(data,owner);dom.append(open[open.length-1].node,node);return node;};
    if(source.charCodeAt(0)===0xfeff)at=1;
    if(/^<\?xml[ \t\r\n]/.test(source.slice(at,at+6)))until('?>','declaration');
    while(at<source.length){
      const {scope}=open[open.length-1],inside=open.length>1;
      if(source[at]!=='<'){
        const stop=source.indexOf('<',at),text=source.slice(at,stop<0?source.length:stop);
        if(inside)add({tag:'#text',text:decode(text.replace(/\r\n?/g,'\n'))});
        else if(text.trim())bad('Text outside the root element');
        at+=text.length;continue;
      }
      if(source.startsWith('<!--',at)){at+=4;add({tag:'#comment',text:until('-->','comment')});continue;}
      if(source.startsWith('<![CDATA[',at)){if(!inside)bad('CDATA outside the root element');at+=9;add({tag:'#cdata-section',text:until(']]>','CDATA')});continue;}
      if(source.startsWith('<?',at)){at+=2;until('?>','instruction');continue;}
      if(source.startsWith('<!DOCTYPE',at)){
        if(root)bad('Misplaced DOCTYPE');
        at+=9;let depth=0,quote='';
        for(;;at++){
          const c=source[at];if(c===undefined)bad('Unfinished DOCTYPE');
          if(quote){if(c===quote)quote='';}else if(c==='"' || c==="'")quote=c;
          else if(c==='[')depth++;else if(c===']')depth--;else if(c==='>' && depth<=0)break;
        }
        at++;continue;
      }
      if(source.startsWith('</',at)){
        at+=2;const closing=read(name);read(space);
        if(!inside || open.pop().name!==closing)bad('Mismatched tag '+closing);
        if(source[at++]!=='>')bad('Unfinished tag');
        continue;
      }
      at++;const qualified=read(name);
      if(!inside && root)bad('Extra content after the root element');
      const written=[],known=create(null);let inner=scope,empty=false;
      for(;;){
        const before=at;read(space);
        if(source[at]==='>'){at++;break;}
        if(source.startsWith('/>',at)){at+=2;empty=true;break;}
        if(at===before)bad('Missing space');
        const key=read(name);read(space);if(source[at++]!=='=')bad('Attribute without a value');
        read(space);const quote=source[at++];if(quote!=='"' && quote!=="'")bad('Unquoted attribute');
        const raw=until(quote,'attribute');if(raw.includes('<'))bad('Unescaped <');
        if(known[key])bad('Repeated attribute '+key);
        known[key]=true;if(written.length>=1000)quota();
        const value=decode(raw.replace(/[\t\r\n]/g,' '));written[written.length]=[key,value];
        if(key==='xmlns' || key.startsWith('xmlns:')){
          if(inner===scope)inner=Object.assign(create(null),scope);
          inner[key==='xmlns'?'':key.slice(6)]=value||null;
        }
      }
      const [prefix,local,namespace]=split(qualified,inner,true),attrs=create(null),attribute_namespaces=create(null);
      if(!/^[A-Za-z][A-Za-z0-9-]*$/.test(local) || prefix && !/^[A-Za-z][A-Za-z0-9-]*$/.test(prefix))throw new DOMException('Element name is outside the supported snapshot subset','NotSupportedError');
      for(const [key,value] of written){
        attrs[key]=value;
        if(key==='xmlns' || key.startsWith('xmlns:'))attribute_namespaces[key]=[XMLNS,key==='xmlns'?key:key.slice(6)];
        else if(key.includes(':')){const part=split(key,inner,false);attribute_namespaces[key]=[part[2],part[1]];}
      }
      const node=add({tag:local,namespace,prefix,attrs,attribute_namespaces,skipHandlers:true});
      root=true;
      if(!empty){if(open.length>=MAX_DEPTH)quota();open.push({node,scope:inner,name:qualified});}
    }
    if(open.length>1)bad('Unclosed '+open[open.length-1].name);
    if(!root)bad('No root element');
  }
  const receivers=new WeakSet(),valid=WeakSet.prototype.has,register=WeakSet.prototype.add;
  class DOMParser {
    constructor(){apply(register,receivers,[this]);}
    parseFromString(source,type){
      if(!apply(valid,receivers,[this]) || arguments.length<2)
        throw new TypeError('DOMParser requires a source and a MIME type');
      source=dom.string(source);type=dom.string(type);
      if(type!=='text/html'){
        if(['text/xml','application/xml','application/xhtml+xml','image/svg+xml'].includes(type))
          return parseXML(source,type);
        throw new TypeError('Invalid document MIME type');
      }
      if(source.length>MAX_TEXT)quota();
      const tree=parseDocument(source,{treeAdapter:boundedAdapter(),scriptingEnabled:false});
      validate(tree);
      const owner=dom.inertDocument();
      return materialize(tree,owner,owner);
    }
  }
  Object.defineProperty(DOMParser.prototype,Symbol.toStringTag,{value:'DOMParser',configurable:true});
  return {get,set,parse,parseAt,DOMParser};
})
