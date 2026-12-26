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
  // The interface of every element, below the one it inherits from.
  const interfaces={
    SVGGraphicsElement:'SVGElement', SVGGeometryElement:'SVGGraphicsElement',
    SVGTextContentElement:'SVGGraphicsElement', SVGTextPositioningElement:'SVGTextContentElement',
    SVGGradientElement:'SVGElement', SVGAnimationElement:'SVGElement',
  };
  const families={
    SVGGraphicsElement:'svg g defs symbol use image switch foreignObject a',
    SVGGeometryElement:'path rect circle ellipse line polyline polygon',
    SVGTextContentElement:'textPath', SVGTextPositioningElement:'text tspan',
    SVGGradientElement:'linearGradient radialGradient',
    SVGAnimationElement:'animate animateMotion animateTransform set',
    SVGElement:'clipPath mask pattern marker stop filter title desc metadata style script view',
  };
  const types=create(null), byName=create(null);
  types.SVGElement=SVGElement;
  function add(name,parent) {
    const Parent=types[parent];
    const Type=class extends Parent {constructor(){throw new TypeError('Illegal constructor');}};
    define(Type,'name',{value:name,configurable:true});
    define(Type.prototype,Symbol.toStringTag,{value:name,configurable:true});
    return types[name]=Type;
  }
  for(const name of Object.keys(interfaces))add(name,interfaces[name]);
  for(const parent of Object.keys(families))for(const tag of families[parent].split(' ')){
    const name=tag==='svg'?'SVG':tag==='tspan'?'TSpan':tag[0].toUpperCase()+tag.slice(1);
    byName[tag]=add(`SVG${name}Element`,parent);
  }
  delete types.SVGElement;
  return {SVGAnimatedString,types,type:name=>byName[name]??SVGElement};
})
