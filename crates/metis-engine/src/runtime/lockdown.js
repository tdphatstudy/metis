(() => {
  const blocked = () => { throw new EvalError('String compilation blocked by Content Security Policy'); };
  const constructors = [Function, Object.getPrototypeOf(async function(){}).constructor,
    Object.getPrototypeOf(function*(){}).constructor, Object.getPrototypeOf(async function*(){}).constructor];
  for (const constructor of constructors) Object.defineProperty(constructor.prototype,'constructor',{value:blocked,writable:false,configurable:false});
  Object.defineProperty(globalThis,'eval',{value:blocked,writable:false,configurable:false});
  Object.defineProperty(globalThis,'Function',{value:blocked,writable:false,configurable:false});
})()
