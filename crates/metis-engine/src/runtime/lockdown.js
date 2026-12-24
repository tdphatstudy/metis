(() => {
  const message = 'String compilation blocked by Content Security Policy';
  const constructors = [Function, Object.getPrototypeOf(async function(){}).constructor,
    Object.getPrototypeOf(function*(){}).constructor, Object.getPrototypeOf(async function*(){}).constructor];
  // `Function.prototype.toString.call(value)` and `value instanceof Function` compile nothing.
  const blocked = constructors.map(({name,prototype}) => {
    const replacement = function() { throw new EvalError(message); };
    Object.defineProperty(replacement,'name',{value:name});
    Object.defineProperty(replacement,'prototype',{value:prototype,writable:false});
    Object.defineProperty(prototype,'constructor',{value:replacement,writable:false,configurable:false});
    return replacement;
  });
  const evaluate = {eval() { throw new EvalError(message); }}.eval;
  Object.defineProperty(globalThis,'eval',{value:evaluate,writable:false,configurable:false});
  Object.defineProperty(globalThis,'Function',{value:blocked[0],writable:false,configurable:false});
})()
