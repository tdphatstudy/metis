use super::*;

/// Runs an async script that ends by returning text for `#result`.
fn run(body: &str, stored: &str, ticks: u32) -> (String, Session) {
    let html = format!(
        "<p id='result'>pending</p><script>
        const check=(actual,expected)=>{{actual=JSON.stringify(actual);expected=JSON.stringify(expected);if(actual!==expected)throw new Error(actual+' is not '+expected);}};
        const fails=(name,run)=>{{try{{run();}}catch(error){{if(error.name===name)return;throw error;}}throw new Error('accepted, expected '+name);}};
        const wait=request=>new Promise((done,fail)=>{{request.onsuccess=()=>done(request.result);request.onerror=()=>fail(request.error);}});
        const finished=tx=>new Promise(done=>{{tx.oncomplete=()=>done('complete');tx.onabort=()=>done('abort '+tx.error?.name);}});
        const open=(name,version,upgrade)=>{{const request=indexedDB.open(name,version);if(upgrade)request.onupgradeneeded=event=>upgrade(request.result,request.transaction,event);return wait(request);}};
        const walk=(request,step=cursor=>cursor.continue())=>new Promise((done,fail)=>{{const seen=[];request.onerror=()=>fail(request.error);request.onsuccess=()=>{{const cursor=request.result;if(!cursor)return done(seen);seen.push([cursor.key,cursor.primaryKey]);step(cursor);}};}});
        (async()=>{{{body}}})().then(text=>{{document.getElementById('result').textContent=text;}},error=>{{document.getElementById('result').textContent='failed '+error.name+' '+error.message+' '+error.stack;}});
        </script>"
    );
    let storage = crate::protocol::StoredData {
        databases: stored.into(),
        ..Default::default()
    };
    let mut session = Session::new_document_with_sources(
        html.as_bytes(),
        DocumentSources {
            scripts: &Default::default(),
            styles: crate::css_import::Sources {
                raw: &Default::default(),
                expanded: &Default::default(),
            },
            storage: &storage,
        },
        "https://example.com/",
        &[],
        &crate::limits::Limits::default(),
        80,
        None,
    )
    .unwrap();
    for step in 1..=ticks {
        session.tick(step * 20).unwrap();
    }
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    let text = crate::engine::render(&session.snapshot().unwrap(), 300)
        .unwrap()
        .text();
    (text, session)
}

fn passes(body: &str) -> Session {
    let (text, session) = run(&format!("{body}\nreturn 'verified';"), "", 40);
    assert!(text.contains("verified"), "{text}");
    session
}

#[test]
fn indexes_sort_filter_and_reject_duplicates() {
    passes(
        r#"
        const db=await open('shop',1,db=>{
          const items=db.createObjectStore('items',{keyPath:'id'});
          items.add({id:1,name:'pear',tags:['b','a','b'],at:{x:3}});
          items.createIndex('name','name',{unique:true});
          items.createIndex('tags','tags',{multiEntry:true});
          items.createIndex('pair',['at.x','name']);
          fails('ConstraintError',()=>items.createIndex('name','name'));
          fails('InvalidAccessError',()=>items.createIndex('bad',['a'],{multiEntry:true}));
          fails('SyntaxError',()=>items.createIndex('bad','a b'));
        });
        const tx=db.transaction('items','readwrite'),items=tx.objectStore('items');
        items.add({id:3,name:'apple',tags:['a'],at:{x:1}});
        items.add({id:2,name:'fig',at:{x:3}});
        const twice=items.add({id:4,name:'fig'});
        twice.onerror=event=>event.preventDefault();
        check([items.indexNames.length,items.indexNames.contains('tags')],[3,true]);
        check(await finished(tx),'complete');
        check(twice.error.name,'ConstraintError');
        const read=db.transaction('items').objectStore('items'),names=read.index('name');
        check((await wait(names.getAll())).map(item=>item.id),[3,2,1]);
        check(await wait(names.getKey('fig')),2);
        check((await wait(names.get(IDBKeyRange.lowerBound('fig',true)))).name,'pear');
        check(await wait(read.index('tags').getAllKeys('a')),[1,3]);
        check(await wait(read.index('tags').count()),3);
        check(await wait(read.index('pair').getAllKeys(IDBKeyRange.bound([3],[3,[]]))),[2,1]);
        check(await walk(read.index('tags').openKeyCursor()),[['a',1],['a',3],['b',1]]);
        check(await walk(read.index('tags').openKeyCursor(null,'nextunique')),[['a',1],['b',1]]);
        check(await walk(read.index('tags').openKeyCursor(null,'prevunique')),[['b',1],['a',1]]);
        // Replacing and deleting rows keeps the indexes in step.
        const change=db.transaction('items','readwrite');
        change.objectStore('items').put({id:1,name:'plum'});
        change.objectStore('items').delete(IDBKeyRange.only(3));
        check(await finished(change),'complete');
        const after=db.transaction('items').objectStore('items');
        check(await wait(after.index('name').getAllKeys()),[2,1]);
        check(await wait(after.index('tags').count()),0);
        "#,
    );
}

#[test]
fn cursors_walk_update_delete_and_jump() {
    passes(
        r#"
        const db=await open('n',1,db=>{const s=db.createObjectStore('s');for(let i=1;i<=6;i++)s.put({v:i},i);});
        const tx=db.transaction('s','readwrite'),s=tx.objectStore('s'),keys=list=>list.map(pair=>pair[0]);
        check(keys(await walk(s.openCursor(null,'prev'))),[6,5,4,3,2,1]);
        check(keys(await walk(s.openCursor(IDBKeyRange.bound(2,5,true,false)))),[3,4,5]);
        check(keys(await walk(s.openCursor(),cursor=>cursor.advance(2))),[1,3,5]);
        check(keys(await walk(s.openCursor(),cursor=>cursor.continue(cursor.key<4?4:undefined))),[1,4,5,6]);
        check(keys(await walk(s.openCursor(null,'prev'),cursor=>cursor.continue(cursor.key>2?2:undefined))),[6,2,1]);
        await walk(s.openCursor(),cursor=>{
          if(cursor.key%2)cursor.delete();else cursor.update({v:cursor.value.v*10});
          fails('DataError',()=>cursor.continue(cursor.key));
          cursor.continue();
          fails('InvalidStateError',()=>cursor.continue());
        });
        check((await wait(s.getAll())).map(row=>row.v),[20,40,60]);
        check((await wait(s.getAllKeys(null,2))),[2,4]);
        fails('TypeError',()=>s.openCursor(null,'sideways'));
        fails('InvalidAccessError',()=>db.transaction([]));
        "#,
    );
}

#[test]
fn values_and_keys_keep_their_types_across_a_reload() {
    let mut first = passes(
        r#"
        const db=await open('types',2,(db,tx,event)=>{
          check([event.oldVersion,event.newVersion,event instanceof IDBVersionChangeEvent],[0,2,true]);
          db.createObjectStore('auto',{autoIncrement:true});
          db.createObjectStore('path',{keyPath:'meta.id',autoIncrement:true});
        });
        const tx=db.transaction(['auto','path'],'readwrite'),auto=tx.objectStore('auto'),path=tx.objectStore('path');
        const cyclic={};cyclic.self=cyclic;
        fails('DataCloneError',()=>auto.put(cyclic));
        fails('DataCloneError',()=>auto.put(()=>{}));
        fails('DataError',()=>auto.put(1,NaN));
        fails('DataError',()=>path.put({},1));
        fails('DataError',()=>path.put('text'));
        auto.put({when:new Date(5),map:new Map([['k',new Set([1])]]),bytes:new Uint8Array([1,255]),
          none:undefined,nan:NaN,big:12n,re:/a/gi,$:'dollar'});
        check(await wait(auto.put('jump',9.5)),9.5);
        check(await wait(auto.put('next')),10);
        check(await wait(path.put({x:1})),1);
        for(const key of [new Date(3),'text',[2,'b'],[2,'a'],new Uint8Array([7]),-Infinity])auto.put(0,key);
        check(await finished(tx),'complete');
        "#,
    );
    let stored = take(&mut first);
    let (text, _) = run(
        r#"
        const db=await open('types');check(db.version,2);
        const tx=db.transaction(['auto','path'],'readwrite'),auto=tx.objectStore('auto');
        const value=await wait(auto.get(1));
        check([value.when instanceof Date,value.when.getTime(),value.map.get('k').has(1)],[true,5,true]);
        check([value.bytes instanceof Uint8Array,Array.from(value.bytes),'none' in value,value.none===undefined],[true,[1,255],true,true]);
        check([value.nan!==value.nan,value.big===12n,String(value.re),value.$],[true,true,'/a/gi','dollar']);
        const keys=await wait(auto.getAllKeys());
        check(keys.map(key=>key instanceof Date?'date':key instanceof ArrayBuffer?'bytes':Array.isArray(key)?key.join():String(key)),
          ['-Infinity','1','9.5','10','date','text','bytes','2,a','2,b']);
        check(await wait(tx.objectStore('path').getAll()),[{x:1,meta:{id:1}}]);
        check(await wait(auto.put('after')),11);
        return 'verified';
        "#,
        &stored,
        40,
    );
    assert!(text.contains("verified"), "{text}");
}

fn take(session: &mut Session) -> String {
    session
        .take_storage()
        .unwrap()
        .databases
        .expect("databases")
}

#[test]
fn aborted_work_leaves_no_trace_and_reports_why() {
    let mut session = passes(
        r#"
        const db=await open('a',1,db=>{db.createObjectStore('s').put('kept',1);});
        let tx=db.transaction('s','readwrite'),events=[];
        db.onabort=event=>events.push('db '+(event.target===tx));
        tx.objectStore('s').put('lost',2);tx.objectStore('s').clear();tx.abort();
        fails('TransactionInactiveError',()=>tx.objectStore('s').get(1));
        check(await finished(tx),'abort undefined');
        fails('InvalidStateError',()=>tx.objectStore('s'));
        tx=db.transaction('s','readwrite');
        db.onerror=event=>events.push(event.target.error.name);
        tx.objectStore('s').put('lost',3);tx.objectStore('s').add('again',1);
        check(await finished(tx),'abort ConstraintError');
        check(events,['db true','ConstraintError','db true']);
        fails('ReadOnlyError',()=>db.transaction('s').objectStore('s').put(1,1));
        fails('NotFoundError',()=>db.transaction('nope'));
        check(await wait(db.transaction('s').objectStore('s').getAll()),['kept']);
        db.close();
        // A failed upgrade keeps the old version and stores.
        const failed=await open('a',2,(db,tx)=>{db.deleteObjectStore('s');db.createObjectStore('t');tx.abort();}).then(()=>'opened',error=>error.name);
        check(failed,'AbortError');
        const broken=await open('a',2,(db,tx)=>{const s=tx.objectStore('s');s.put('kept',2);s.put({},3);s.createIndex('same','length',{unique:true});}).then(()=>'opened',error=>error.name);
        check(broken,'AbortError');
        check(await open('a').then(db=>[db.version,Array.from(db.objectStoreNames)]),[1,['s']]);
        "#,
    );
    let stored = take(&mut session);
    assert!(!stored.contains("lost"), "{stored}");
}

#[test]
fn upgrades_wait_for_other_connections() {
    passes(
        r#"
        const log=[],first=await open('w',1,db=>db.createObjectStore('s'));
        first.onversionchange=event=>log.push('change '+event.oldVersion+'>'+event.newVersion);
        const request=indexedDB.open('w',2);
        request.onblocked=()=>{log.push('blocked');setTimeout(()=>first.close(),1);};
        request.onupgradeneeded=()=>log.push('upgrade');
        const second=await wait(request);
        check(log,['change 1>2','blocked','upgrade']);
        fails('InvalidStateError',()=>first.transaction('s'));
        second.onversionchange=()=>second.close();
        await wait(indexedDB.deleteDatabase('w'));
        check(await indexedDB.databases(),[]);
        check((await open('w',1).then(db=>db.objectStoreNames.length)),0);
        "#,
    );
}

#[test]
fn a_store_over_the_site_limit_aborts_and_many_rows_finish_in_few_turns() {
    let (text, mut session) = run(
        r#"
        const db=await open('big',1,db=>db.createObjectStore('s'));
        let tx=db.transaction('s','readwrite');
        for(let i=0;i<1500;i++)tx.objectStore('s').put(i,i);
        check(await finished(tx),'complete');
        check((await walk(db.transaction('s').objectStore('s').openCursor())).length,1500);
        tx=db.transaction('s','readwrite');
        for(let i=0;i<4;i++)tx.objectStore('s').put('é'.repeat(40000),'big'+i);
        check(await finished(tx),'abort QuotaExceededError');
        check(await wait(db.transaction('s').objectStore('s').count()),1500);
        return 'verified';
        "#,
        "",
        80,
    );
    assert!(text.contains("verified"), "{text}");
    assert!(take(&mut session).len() <= crate::protocol::STORAGE_BYTES);
}
