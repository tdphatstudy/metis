(() => {
  const message = 'String compilation blocked by Content Security Policy';
  const constructors = [Function, Object.getPrototypeOf(async function(){}).constructor,
    Object.getPrototypeOf(function*(){}).constructor, Object.getPrototypeOf(async function*(){}).constructor];
  // `Function.prototype.toString.call(value)` and `value instanceof Function` compile nothing.
  const blocked = constructors.map(({name,prototype}) => {
    const replacement = function() { throw new EvalError(message); };
    Object.defineProperty(replacement,'name',{value:name});
    Object.defineProperty(replacement,'prototype',{value:prototype,writable:false});
    // Writable where the standard says so, or `someFunction.constructor = x` fails in strict code.
    // The compiler itself stays out of reach: nothing else refers to it.
    Object.defineProperty(prototype,'constructor',{value:replacement,writable:name==='Function',configurable:false});
    return replacement;
  });
  const evaluate = {eval() { throw new EvalError(message); }}.eval;
  Object.defineProperty(globalThis,'eval',{value:evaluate,writable:false,configurable:false});
  Object.defineProperty(globalThis,'Function',{value:blocked[0],writable:false,configurable:false});
})()
