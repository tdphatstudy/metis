// Reflect SVG attributes into live objects without exposing a drawing context.
((SVGElement, Element, dom) => {
  'use strict';
  const SVG='http://www.w3.org/2000/svg';
  const define=Object.defineProperty, create=Object.create, apply=Reflect.apply;
  const setAttribute=Element.prototype.setAttribute;
  const strings=new dom.WeakMap(), classes=new dom.WeakMap(), links=new dom.WeakMap();
  const uriElements=new Set(['a','use','image','textPath','pattern','linearGradient','radialGradient','feImage']);
  function svg(node) {
    const name=dom.name(node);
    if(name.namespaceURI!==SVG)throw new TypeError('Expected an SVG element');
    return name.localName;
  }
  function record(view) {
    const data=strings.get(view);
    if(!data)throw new TypeError('Illegal SVGAnimatedString receiver');
    return data;
  }
  function read(view) {
    const {element,name}=record(view);
    return element.attrs[name]??(name==='href'?element.attrs['xlink:href']:null)??'';
  }
  class SVGAnimatedString {
    constructor(){throw new TypeError('Illegal constructor');}
    get baseVal(){return read(this);}
    set baseVal(value){
      const {element,name}=record(this);
      apply(setAttribute,element,[name,value]);
    }
    get animVal(){return read(this);}
  }
  define(SVGAnimatedString.prototype,Symbol.toStringTag,{value:'SVGAnimatedString',configurable:true});
  function view(map,element,name) {
    let object=map.get(element);
    if(!object) {
      object=create(SVGAnimatedString.prototype);
      strings.set(object,{element,name});
      map.set(element,object);
    }
    return object;
  }
  function attribute(name,get) {
    define(SVGElement.prototype,name,{get,enumerable:true,configurable:true});
  }
  attribute('className',function(){svg(this);return view(classes,this,'class');});
  attribute('href',function(){return uriElements.has(svg(this))?view(links,this,'href'):undefined;});
  attribute('ownerSVGElement',function(){
    svg(this);
    for(let node=dom.parent(this);node;node=dom.parent(node)){
      const name=dom.element(node);
      if(name?.namespaceURI===SVG && name.localName==='svg')return node;
    }
    return null;
  });
  return SVGAnimatedString;
})
