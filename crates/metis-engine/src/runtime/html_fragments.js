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
  const receivers=new WeakSet(),valid=WeakSet.prototype.has,register=WeakSet.prototype.add;
  class DOMParser {
    constructor(){apply(register,receivers,[this]);}
    parseFromString(source,type){
      if(!apply(valid,receivers,[this]) || arguments.length<2)
        throw new TypeError('DOMParser requires a source and a MIME type');
      source=dom.string(source);type=dom.string(type);
      if(type!=='text/html'){
        if(['text/xml','application/xml','application/xhtml+xml','image/svg+xml'].includes(type))
          throw new DOMException('XML documents are unsupported','NotSupportedError');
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
