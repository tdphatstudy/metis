use super::*;

fn verify(fixture: &str, script: &str) {
    let source=format!("<!doctype html>{fixture}<p id='traversal-result'>pending</p><script>const check=(value,message)=>{{if(!value)throw new Error(message);}};const reject=(action,name)=>{{try{{action();}}catch(error){{check(error.name===name,'Expected '+name+' got '+error.name);return;}}throw new Error('Missing '+name);}};{script}document.getElementById('traversal-result').textContent='Traversal behavior verified';</script>");
    let (html, warnings) = execute(source.as_bytes()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(crate::engine::render(&html, 100)
        .unwrap()
        .text()
        .contains("Traversal behavior verified"));
}

#[test]
fn walker_moves_in_both_directions_and_keeps_boundaries_and_current_node() {
    verify("<div id='host'><section id='a'><b id='b'>B</b><i id='c'>C</i></section><p id='d'>D</p></div>",r#"
        const host=document.getElementById('host'),a=document.getElementById('a'),b=document.getElementById('b'),c=document.getElementById('c'),d=document.getElementById('d');
        const walker=document.createTreeWalker(host,NodeFilter.SHOW_ELEMENT);
        check(walker instanceof TreeWalker && walker.root===host && walker.currentNode===host && walker.filter===null && walker.whatToShow===1,'initial walker metadata');
        check(walker.parentNode()===null && walker.previousNode()===null && walker.previousSibling()===null && walker.nextSibling()===null,'root boundaries');
        check(walker.firstChild()===a && walker.lastChild()===c && walker.previousSibling()===b && walker.parentNode()===a && walker.nextSibling()===d,'child sibling and parent moves');
        check(walker.previousNode()===c && walker.nextNode()===d && walker.nextNode()===null && walker.currentNode===d,'preorder and stable cursor at end');
        walker.currentNode=host;check(walker.lastChild()===d && walker.parentNode()===host,'explicit reset and accepted root parent');
        walker.currentNode=host;const forward=[];let node;while(node=walker.nextNode())forward.push(node.id);
        check(forward.join(',')==='a,b,c,d','preorder sequence');
        const reverse=[];while(node=walker.previousNode())reverse.push(node.id);
        check(reverse.join(',')==='c,b,a,host' && walker.currentNode===host,'reverse preorder includes root');
        check(Object.prototype.toString.call(walker)==='[object TreeWalker]','walker tag');
    "#);
}

#[test]
fn skip_exposes_descendants_and_reject_prunes_entire_branches() {
    verify("<div id='host'><section id='skip'><b id='visible'></b></section><section id='reject'><i id='hidden'></i></section><p id='end'></p></div>",r#"
        const host=document.getElementById('host'),visible=document.getElementById('visible'),end=document.getElementById('end');let hiddenCalls=0;
        const filter={acceptNode(node){check(this===filter,'object callback receiver');if(node.id==='hidden')hiddenCalls++;return node.id==='skip'?NodeFilter.FILTER_SKIP:node.id==='reject'?NodeFilter.FILTER_REJECT:NodeFilter.FILTER_ACCEPT;}};
        const walker=document.createTreeWalker(host,NodeFilter.SHOW_ELEMENT,filter);
        check(walker.filter===filter && walker.firstChild()===visible && walker.nextSibling()===end && walker.previousSibling()===visible,'filtered logical sibling moves');
        check(walker.parentNode()===host,'filtered parent skips wrapper');
        check(walker.nextNode()===visible && walker.nextNode()===end && walker.nextNode()===null,'forward pruning');
        check(walker.previousNode()===visible && walker.previousNode()===host,'reverse pruning');
        check(hiddenCalls===0,'rejected descendants never reach callback');
        walker.currentNode=host;check(walker.lastChild()===end,'last child follows reverse direction');
    "#);
}

#[test]
fn node_masks_constants_and_webidl_numeric_conversions_work() {
    verify(
        "<div id='host'>A<!--comment--><b id='element'>B</b></div>",
        r#"
        const host=document.getElementById('host');
        check(typeof NodeFilter==='function' && NodeFilter.SHOW_ALL===4294967295 && NodeFilter.SHOW_TEXT===4 && NodeFilter.SHOW_COMMENT===128 && NodeFilter.SHOW_DOCUMENT_TYPE===512 && NodeFilter.SHOW_DOCUMENT_FRAGMENT===1024,'filter constants');
        const descriptor=Object.getOwnPropertyDescriptor(NodeFilter,'SHOW_ALL');check(descriptor.enumerable && !descriptor.writable && !descriptor.configurable,'readonly constants');
        reject(()=>new NodeFilter(),'TypeError');reject(()=>NodeFilter(),'TypeError');reject(()=>new TreeWalker(),'TypeError');
        let calls=0;const callback=function(node){'use strict';check(this===undefined,'callable callback receiver');calls++;return 65537;};
        Object.defineProperty(callback,'acceptNode',{get(){throw new Error('Callable filter must not read acceptNode');}});
        const walker=document.createTreeWalker(host,NodeFilter.SHOW_TEXT|NodeFilter.SHOW_COMMENT,callback),types=[];let node;
        while(node=walker.nextNode())types.push(node.nodeType);
        check(types.join(',')==='3,8,3' && calls===3,'mask skips callbacks for excluded types and converts unsigned-short result');
        check(document.createTreeWalker(host,-1).whatToShow===4294967295 && document.createTreeWalker(host,4294967297).whatToShow===1,'unsigned-long mask conversion');
        for(const value of [null,NaN,Infinity,4294967296]){const empty=document.createTreeWalker(host,value);check(empty.whatToShow===0 && empty.nextNode()===null,'zero mask');}
        reject(()=>document.createTreeWalker(host,1n),'TypeError');reject(()=>document.createTreeWalker(host,Symbol()),'TypeError');
        const documentWalker=document.createTreeWalker(document,NodeFilter.SHOW_DOCUMENT_TYPE);check(documentWalker.nextNode()===document.doctype && documentWalker.nextNode()===null,'doctype mask');
        const fragment=document.createDocumentFragment();fragment.append(document.createComment('fragment'));check(document.createTreeWalker(fragment,NodeFilter.SHOW_COMMENT).firstChild() instanceof Comment,'fragment root');
    "#,
    );
}

#[test]
fn callbacks_are_live_reentrant_calls_fail_and_errors_leave_walker_usable() {
    verify(
        "<div id='host'><b id='a'></b><i id='b'></i></div>",
        r#"
        const host=document.getElementById('host'),a=document.getElementById('a');let nested=0;
        const filter={acceptNode(node){reject(()=>walker.nextNode(),'InvalidStateError');nested++;return {valueOf(){reject(()=>walker.firstChild(),'InvalidStateError');return 1;}};}};
        const walker=document.createTreeWalker(host,NodeFilter.SHOW_ELEMENT,filter);
        check(walker.nextNode()===a && nested===1,'active guard includes callback conversion');
        walker.currentNode=host;filter.acceptNode=()=>{throw new RangeError('filter failure');};reject(()=>walker.nextNode(),'RangeError');check(walker.currentNode===host,'throw does not move cursor');
        Object.defineProperty(filter,'acceptNode',{configurable:true,get(){reject(()=>walker.nextNode(),'InvalidStateError');throw new SyntaxError('getter failure');}});
        reject(()=>walker.nextNode(),'SyntaxError');check(walker.currentNode===host,'throwing operation getter resets active flag');
        Object.defineProperty(filter,'acceptNode',{configurable:true,writable:true,value(){return 1;}});check(walker.nextNode()===a,'walker recovers after errors');
        filter.acceptNode=()=>1n;walker.currentNode=host;reject(()=>walker.nextNode(),'TypeError');
        filter.acceptNode=()=>1;check(walker.nextNode()===a,'conversion failure resets active flag');
    "#,
    );
}

#[test]
fn tree_edits_in_callbacks_and_text_insertions_do_not_leave_stale_positions() {
    verify(
        "<div id='host'><b id='a'></b><i id='removed'></i><p id='c'></p></div>",
        r#"
        const host=document.getElementById('host'),a=document.getElementById('a'),removed=document.getElementById('removed'),c=document.getElementById('c'),inserted=document.createElement('em');inserted.id='inserted';let edited=false;
        const walker=document.createTreeWalker(host,NodeFilter.SHOW_ELEMENT,node=>{if(node===a && !edited){edited=true;removed.remove();host.insertBefore(inserted,c);}return 1;});
        check(walker.nextNode()===a && walker.nextNode()===inserted && walker.nextNode()===c && walker.nextNode()===null,'callback changes use current tree');
        const all=document.createTreeWalker(host);all.currentNode=a;check(all.nextNode()===inserted,'prime sibling index');
        all.currentNode=a;const text=document.createTextNode('new text');host.insertBefore(text,inserted);
        check(all.nextNode()===text && all.nextSibling()===inserted,'text-only insertion invalidates position cache');
        a.remove();walker.currentNode=a;check(walker.nextSibling()===null && walker.currentNode===a,'removed cursor is retained, not automatically moved');
        const child=document.createElement('strong');a.append(child);check(walker.firstChild()===child,'walker can traverse its detached current subtree');
        host.prepend(a);walker.currentNode=a;check(walker.nextNode()===child,'reinsertion stays live');
    "#,
    );
}

#[test]
fn root_and_current_can_belong_to_other_documents_and_setter_checks_node_brands() {
    verify(
        "<div id='host'></div>",
        r#"
        const host=document.getElementById('host'),inert=document.implementation.createHTMLDocument('other'),external=inert.createElement('section'),child=inert.createElement('b');external.append(child);inert.body.append(external);
        const walker=document.createTreeWalker(host,NodeFilter.SHOW_ELEMENT);
        walker.currentNode=external;check(walker.currentNode===external && walker.firstChild()===child && walker.parentNode()===external,'current node may lie outside original root');
        check(walker.root===host && child.ownerDocument===inert,'outside current does not replace root or adopt nodes');
        for(const invalid of [null,undefined,{},Object.create(Node.prototype)])reject(()=>{walker.currentNode=invalid;},'TypeError');
        check(walker.currentNode===external,'invalid setter preserves current');
        const other=Document.prototype.createTreeWalker.call(inert,host);check(other.root===host && other.currentNode===host,'factory receiver does not restrict root owner');
        reject(()=>{'use strict';walker.root=external;},'TypeError');reject(()=>{'use strict';walker.filter=null;},'TypeError');reject(()=>{'use strict';walker.whatToShow=0;},'TypeError');
        const receiver=Object.create(TreeWalker.prototype);
        for(const name of ['parentNode','firstChild','lastChild','previousSibling','nextSibling','previousNode','nextNode'])reject(()=>TreeWalker.prototype[name].call(receiver),'TypeError');
        reject(()=>Object.getOwnPropertyDescriptor(TreeWalker.prototype,'currentNode').get.call(receiver),'TypeError');
        reject(()=>Document.prototype.createTreeWalker.call({},host),'TypeError');reject(()=>document.createTreeWalker(),'TypeError');reject(()=>document.createTreeWalker({},1),'TypeError');
        for(const filter of [0,'filter',Symbol(),1n])reject(()=>document.createTreeWalker(host,1,filter),'TypeError');
        const bad=document.createTreeWalker(external,1,{});reject(()=>bad.nextNode(),'TypeError');
        check(typeof __metisTraversalFactory==='undefined','private factory not exposed');
    "#,
    );
}

#[test]
fn unusual_filter_values_follow_each_traversal_algorithm_without_boolean_coercion() {
    verify("<div id='host'><section id='unknown'><b id='inside'></b></section><p id='after'></p></div>",r#"
        const host=document.getElementById('host'),inside=document.getElementById('inside'),after=document.getElementById('after');
        const filter=node=>node.id==='unknown'?0:1;
        const walker=document.createTreeWalker(host,1,filter);
        check(walker.firstChild()===after,'firstChild descends only through explicit SKIP');
        walker.currentNode=host;check(walker.nextNode()===inside,'nextNode descends through values other than REJECT');
        walker.currentNode=after;check(walker.previousSibling()===inside,'sibling traversal follows non-REJECT branch');
    "#);
}

#[test]
fn private_walker_state_survives_intrinsic_and_constructor_replacements() {
    verify(
        "<div id='host'><b id='a'></b><i id='b'></i></div>",
        r#"
        const host=document.getElementById('host'),a=document.getElementById('a'),b=document.getElementById('b');
        const get=WeakMap.prototype.get,set=WeakMap.prototype.set,construct=Object.create,reflectApply=Reflect.apply,oldSuper=Object.getPrototypeOf(TreeWalker);let intercepted=0;
        try{
          WeakMap.prototype.get=WeakMap.prototype.set=()=>{intercepted++;throw new Error('private walker registry intercepted');};
          Object.create=()=>{intercepted++;throw new Error('walker allocation intercepted');};Reflect.apply=()=>{intercepted++;throw new Error('private invocation intercepted');};
          Object.setPrototypeOf(TreeWalker,()=>{intercepted++;throw new Error('public super invoked');});
          const walker=document.createTreeWalker(host,1);check(walker.nextNode()===a && walker.nextNode()===b && walker.previousNode()===a && walker.root===host,'captured intrinsics');
        }finally{WeakMap.prototype.get=get;WeakMap.prototype.set=set;Object.create=construct;Reflect.apply=reflectApply;Object.setPrototypeOf(TreeWalker,oldSuper);}
        check(intercepted===0,'private state never reaches overwritten intrinsics');
    "#,
    );
}

#[test]
fn wide_masked_walk_finishes_without_quadratic_sibling_scans() {
    verify(
        "<div id='host'></div>",
        r#"
        const host=document.getElementById('host'),fragment=document.createDocumentFragment();
        for(let index=0;index<2000;index++)fragment.append(document.createTextNode('x'));
        host.append(fragment);let called=0;const walker=document.createTreeWalker(host,1,()=>{called++;return 1;});
        check(walker.nextNode()===null && walker.currentNode===host && called===0,'wide excluded-node scan preserves mask and cursor');
        const all=document.createTreeWalker(host);let count=0;while(all.nextNode())count++;check(count===2000,'wide all-node scan');
    "#,
    );
}

#[test]
fn looping_filter_cannot_swallow_document_cpu_deadline() {
    let error=Session::new(br#"<div id='root'><b></b></div><script>
      const walker=document.createTreeWalker(document.getElementById('root'),1,()=>{try{while(true){}}catch(error){}return 1;});walker.nextNode();
      </script>"#,&Default::default()).err().expect("filter must fail closed");
    assert!(
        error
            .to_string()
            .contains("JavaScript execution deadline exceeded"),
        "{error:#}"
    );
}
