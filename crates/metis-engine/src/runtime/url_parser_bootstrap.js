  function load(name) {
    if (Object.hasOwn(cache,name)) return cache[name];
    const module={exports:{}};
    const directory=name.slice(0,name.lastIndexOf('/')+1);
    modules[name](module, target => {
      if (target==='punycode/') return load('punycode/punycode.js');
      if (target==='tr46') return load('tr46/index.js');
      const path=directory+target.slice(2);
      return load(Object.hasOwn(modules,path) || Object.hasOwn(cache,path) ? path : path+'.js');
    });
    cache[name]=module.exports;
    return module.exports;
  }
  return load('whatwg-url/lib/url-state-machine.js');
})
