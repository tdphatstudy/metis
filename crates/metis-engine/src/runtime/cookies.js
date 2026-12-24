// `document.cookie`. The broker owns the jar and sends the cookies this document may see,
// without HttpOnly ones. A write shows here at once and goes to the broker with the next
// reply; what the broker made of it replaces this list before the next task.
(adapters=>{
  'use strict';
  const {initial,domString,location,Date}=adapters;
  const WRITES=128,BYTES=4096;
  const apply=Reflect.apply,push=Array.prototype.push,splice=Array.prototype.splice,join=Array.prototype.join;
  const indexOf=String.prototype.indexOf,slice=String.prototype.slice,trim=String.prototype.trim,lower=String.prototype.toLowerCase;
  const split=String.prototype.split,replace=String.prototype.replace,endsWith=String.prototype.endsWith,startsWith=String.prototype.startsWith;
  const test=RegExp.prototype.test,parse=Date.parse,now=Date.now,wellFormed=String.prototype.toWellFormed,number=Number;
  const controls=/[\u0000-\u0008\u000a-\u001f\u007f]/;
  let shown=[],writes=[];
  const cut=(text,from,to)=>apply(slice,text,to===undefined?[from]:[from,to]);
  const clean=text=>apply(trim,text,[]);
  function set(text){
    shown=[];
    if(text==='')return;
    const parts=apply(split,text,['; ']);
    for(let i=0;i<parts.length;i++){
      const at=apply(indexOf,parts[i],['=']);
      apply(push,shown,[{name:cut(parts[i],0,at),value:cut(parts[i],at+1)}]);
    }
  }
  function utf8Length(text){
    let bytes=0;
    for(let i=0;i<text.length;i++){const code=text.charCodeAt(i);bytes+=code<128?1:code<2048?2:code>=0xd800 && code<0xe000?2:3;}
    return bytes;
  }
  function write(value){
    const text=apply(wellFormed,domString(value),[]);
    if(writes.length>=WRITES || utf8Length(text)>BYTES || apply(test,controls,[text]))return;
    const parts=apply(split,text,[';']),equals=apply(indexOf,parts[0],['=']);
    if(equals<0)return;
    const name=clean(cut(parts[0],0,equals)),content=clean(cut(parts[0],equals+1));
    if(name==='')return;
    let path='',domain='',secure=false,none=false,age=null,expires=null;
    for(let i=1;i<parts.length;i++){
      const at=apply(indexOf,parts[i],['=']);
      const key=apply(lower,clean(at<0?parts[i]:cut(parts[i],0,at)),[]),setting=at<0?'':clean(cut(parts[i],at+1));
      if(key==='httponly')return;
      if(key==='path')path=setting;
      else if(key==='domain')domain=apply(lower,setting,[]);
      else if(key==='secure')secure=true;
      else if(key==='samesite')none=apply(lower,setting,[])==='none';
      else if(key==='max-age'){if(apply(test,/^-?[0-9]+$/,[setting]))age=number(setting);}
      else if(key==='expires'){const time=parse(apply(replace,setting,[/-/g,' ']));if(time===time)expires=time;}
    }
    const secureOrigin=location.protocol==='https:';
    if(secure && !secureOrigin || none && !secure)return;
    if(apply(startsWith,name,['__Secure-']) && !secure)return;
    if(apply(startsWith,name,['__Host-']) && (!secure || domain!=='' || path!=='/'))return;
    if(domain!==''){
      if(domain[0]==='.')domain=cut(domain,1);
      const host=location.hostname;
      if(host!==domain && !apply(endsWith,host,['.'+domain]))return;
    }
    apply(push,writes,[text]);
    // Without a path the cookie belongs to this document's directory, so it is visible.
    if(path!=='' && path[0]==='/'){
      const current=location.pathname;
      if(current!==path && !(apply(startsWith,current,[path]) && (path[path.length-1]==='/' || current[path.length]==='/')))return;
    }
    const gone=age!==null?age<=0:expires!==null && expires<=now();
    let found=-1;
    for(let i=0;i<shown.length;i++)if(shown[i].name===name){found=i;break;}
    if(gone){if(found>=0)apply(splice,shown,[found,1]);}
    else if(found>=0)shown[found]={name,value:content};
    else apply(push,shown,[{name,value:content}]);
  }
  set(initial);
  return {
    get(){
      const texts=[];
      for(let i=0;i<shown.length;i++)apply(push,texts,[shown[i].name+'='+shown[i].value]);
      return apply(join,texts,['; ']);
    },
    write,set,
    take(){const taken=writes;writes=[];return taken;},
  };
})
