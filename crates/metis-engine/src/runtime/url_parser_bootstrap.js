  const {hasOwn}=Object, {apply}=Reflect, parseData=JSON.parse;
  function load(name) {
    if (hasOwn(cache,name)) return cache[name];
    const module={exports:{}};
    const directory=name.slice(0,name.lastIndexOf('/')+1);
    modules[name](module, target => {
      if (target==='punycode/') return load('punycode/punycode.js');
      if (target==='tr46') return load('tr46/index.js');
      const path=directory+target.slice(2);
      return load(hasOwn(modules,path) || hasOwn(cache,path) ? path : path+'.js');
    });
    cache[name]=module.exports;
    return module.exports;
  }
  // Nearly every domain is plain ASCII, which only changes case (the URL standard, “domain to
  // ASCII”). The table for all others is thousands of entries, read when one of them comes.
  const plain=/^[\0-\x7f]*$/, encoded=/(?:^|\.)xn--/i, test=RegExp.prototype.test, lower=String.prototype.toLowerCase;
  let international;
  cache['tr46/index.js']={toASCII(domain,options){
    if(!options.verifyDNSLength && !options.useSTD3ASCIIRules &&
       apply(test,plain,[domain]) && !apply(test,encoded,[domain]))return apply(lower,domain,[]);
    if(!international){
      const own=cache['tr46/index.js'];
      delete cache['tr46/index.js'];
      cache['tr46/lib/mappingTable.json']=parseData(mappingTable);mappingTable=null;
      international=load('tr46/index.js');
      cache['tr46/index.js']=own;
    }
    return international.toASCII(domain,options);
  }};
  const core=load('whatwg-url/lib/url-state-machine.js');
  const wellFormed=String.prototype.toWellFormed;
  const known=new Map(), MAX_KNOWN=1024, MAX_KEY=2048;
  // Pages resolve the same few addresses over and over (every read of `link.href`), and the
  // state machine takes one JavaScript step per character. Results are shared: never change them.
  function resolve(value,base) {
    // Without a base the key starts with a space, otherwise with a digit.
    const key=base===undefined ? ' '+value : base.length+' '+base+value;
    const own=key.length<=MAX_KEY;
    if(own){
      const found=known.get(key);
      if(found!==undefined)return found;
    }
    let result=null;
    const baseURL=base===undefined ? null : resolve(base)?.url ?? null;
    if(base===undefined || baseURL!==null){
      const url=core.basicURLParse(apply(wellFormed,value,[]),{baseURL});
      if(url!==null)result={url,href:core.serializeURL(url)};
    }
    if(own){
      if(known.size>=MAX_KNOWN)known.delete(known.keys().next().value);
      known.set(key,result);
    }
    return result;
  }
  return {...core,resolve};
})
