const release = {
  name: 'Release 1.8', host: 'Studio', harness: 'Claude Code', branch: 'release/1.8',
  request: 'Check the retry path, exercise rollback, and prepare the release notes.',
  report: 'The timeout test reproduced the issue. I split the follow-up into three boxes so we can verify the fix and the release independently.',
  workers: [
    {name:'Retry policy', harness:'Codex', status:'Needs reply', tone:'ask', age:'2 min ago', note:'Should a timeout get a single retry?', output:'$ go test ./retry\nPASS  TestRetryOnTimeout\nPASS  TestPermanentError', scope:'Read source and write changes on its work branch.'},
    {name:'Rollback rehearsal', harness:'Claude Code', status:'Working', tone:'', age:'1 min ago', note:'Restoring the previous build against the test fixture.', output:'$ ./verify-restore\n✓ loaded fixture\n→ checking migration history…', scope:'Read source and run the test fixture.'},
    {name:'Release notes', harness:'Codex', status:'Ready', tone:'quiet', age:'4 min ago', note:'Draft is ready for review.', output:'Wrote release-notes.md\nReady for review.', scope:'Write documentation on its work branch.'}
  ],
  outputs:[
    {type:'Diff',title:'retry.go',child:0,info:'Working tree · +2 −1',lines:['  func call(ctx context.Context) error {','−     return send(ctx)','+     err := send(ctx)','+     return retryTimeoutOnce(ctx, err)','  }']},
    {type:'File',title:'release-notes.md',child:2,info:'Reported file · Markdown',content:'## Network reliability\n\nRequests that time out can retry once. Permanent errors still return immediately.\n\n## Rollback\n\nRestore rehearsal is in progress.'}
  ]
};
const docs = {
  name:'Docs refresh',host:'Laptop',harness:'Codex',branch:'docs/getting-started',
  request:'Check the new onboarding guide from a clean install.',
  report:'I asked one worker to follow the guide. Its installation notes are ready.',
  workers:[{name:'Clean install',harness:'Claude Code',status:'Ready',tone:'quiet',age:'3 min ago',note:'Found a missing prerequisite in the install steps.',output:'$ make verify-guide\nFound 1 missing prerequisite.',scope:'Read the guide and write installation notes.'}],
  outputs:[{type:'File',title:'install-notes.md',child:0,info:'Reported file · Markdown',content:'## Clean install\n\nInstall the command-line tools before running the bootstrap command.'}]
};
const factory = {
  name: 'Tip Split factory', host: 'Studio', harness: 'Claude Code', branch: 'main',
  request: 'Triage the rounding report and bring me the fix when it is ready to review.',
  report: 'Triage reproduced the extra decimal place. Delivery changed the currency formatter and captured the same bill on both revisions.',
  workers: [
    {name:'Rounding triage', harness:'Codex', status:'Completed', tone:'quiet', age:'22 min ago', note:'Reproduced with a $50 bill, a 15% tip and four people.', output:'Observed: $14.375 per person. Expected: $14.38.\nVerdict posted to issue #12.', scope:'Read repository contents and comment on issue #12.'},
    {name:'Rounding delivery', harness:'Claude Code', status:'Waiting for review', tone:'ask', age:'3 min ago', note:'The two captures use identical inputs. The PR is ready for your review.', output:'$ node --test\nTests passed in this box.\nAttached the base and proposed screenshots to PR #18.', scope:'Push the work branch and open its pull request.'},
    {name:'Setup guide', harness:'Codex', status:'Working', tone:'', age:'1 min ago', note:'Checking the setup instructions from a clean checkout.', output:'$ node --version\nChecking prerequisites…', scope:'Read source and write installation notes.'}
  ],
  items: [
    {title:'Round each share to cents', issue:12, pr:18, move:'Review the visible change', workers:[0,1]},
    {title:'Check the setup guide', move:'', workers:[2]}
  ],
  outputs: [
    {type:'Evidence',title:'Before / After',child:1,info:'PR #18 · Delivery evidence'},
    {type:'Diff',title:'tip.js',child:1,info:'PR #18 · Currency formatter',lines:['  function money(n) {',"−   return '$' + n;","+   return '$' + n.toFixed(2);",'  }']},
    {type:'File',title:'Triage verdict',child:0,info:'Issue #12 · Worker comment',content:'Reproduced · Small bug\n\nA $50 bill with a 15% tip split four ways displays $14.375 for each person. Display currency to two decimal places.\n\nNext: ready for delivery.'}
  ]
};
const projects=[factory,release,docs];
const $=id=>document.getElementById(id);
let project=0, panel={kind:'overview'}, open=true, wide=false, childTyping=false;
const drafts=new Map(), entries=new Map();
const current=()=>projects[project];
const key=(worker='parent')=>project+'-'+worker;
const escapeText=value=>String(value).replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;');
function button(label,action,idx='',cls='ctrl') {
  return '<button type="button" class="'+cls+'" data-do="'+action+'" data-idx="'+idx+'">'+label+'</button>';
}
function historyText(id){return (entries.get(id)||[]).map(t=>'❯ '+t).join('\n');}
function renderParent(){
  const p=current();
  $('parents').innerHTML='<h2>Orchestrators</h2><div class="navgroup">Manager terminals</div>'+projects.map((item,i)=>'<button class="parent '+(i===project?'selected':'')+'" aria-pressed="'+(i===project)+'" data-do="project" data-idx="'+i+'"><strong><span class="dot"></span>'+item.name+'</strong><small>'+item.host+' · '+item.workers.length+' worker'+(item.workers.length===1?'':'s')+'</small></button>').join('');
  $('breadcrumb').textContent=p.host+'  ›  '+p.name;
  $('name').textContent=p.name;
  $('host').textContent=p.host+'  /  Orchestrator';
  $('harness').textContent=p.harness+'   ·   '+p.branch+'   ·   Discobox API enabled';
  // Illustrative harness output. Native buttons and metadata belong to the surrounding workspace.
  $('transcript').innerHTML='<p class="user">❯ '+escapeText(p.request)+'</p><p>'+escapeText(p.report)+'</p><div class="history" id="parentHistory"></div>';
  $('parentHistory').textContent=historyText(key());
  $('parentInput').value=drafts.get(key())||'';
  $('parentInput').placeholder='Message '+p.name+'…';
  $('parentInput').setAttribute('aria-label','Input to '+p.name);
  $('parentTarget').textContent='Input to '+p.name+' · '+p.host;
  $('shelf').innerHTML='<span class="sub">From subtasks</span>'+p.outputs.map((o,i)=>button(o.type+' · '+o.title,'output',i)).join('');
}
function evidenceView(){
  const captures=[['before','Base','$14.375'],['after','Proposed','$14.38']];
  return '<p>Same $50 bill · 15% tip · 4 people</p><div class="captures">'+captures.map(([state,label,amount])=>
    '<figure><figcaption>'+label+' <strong>'+amount+'</strong></figcaption><a href="tip-'+state+'.png" target="_blank" rel="noopener"><img src="tip-'+state+'.png" alt="'+label+' Tip Split screenshot showing '+amount+' per person"></a></figure>'
  ).join('')+'</div><p class="subtle">Captured from the Factory Demo sample with an illustrative formatter change.</p>';
}
const expandedItems=new Set([0]);
function workItems(p){
  return '<small>Managed by '+p.name+'</small>'+p.items.map((item,i)=>{
    const expanded=expandedItems.has(i);
    const heading='<button class="itemTitle" aria-expanded="'+expanded+'" data-do="item" data-idx="'+i+'"><span>'+ (expanded?'⌄':'›')+'</span><strong>'+item.title+'</strong></button>';
    const state=item.move?'Your move · '+item.move:item.stage||'Working';
    if(!expanded) return '<section class="card">'+heading+'<small>'+state+'</small></section>';
    const links=(item.issue?button('Issue #'+item.issue,'issue',i,'control'):'')+(item.pr?button('PR #'+item.pr,'pr',i,'control'):'');
    const workers=item.workers.map(j=>'<button class="workerRow" data-do="child" data-idx="'+j+'"><span>'+p.workers[j].name+'</span><small>'+p.workers[j].status+' ›</small></button>').join('');
    const outputs=p.outputs.flatMap((o,j)=>item.workers.includes(o.child)?[button(o.type==='Diff'?'Diff':o.title,'output',j)]:[]).join('');
    return '<section class="card">'+heading+'<div class="actionrow">'+links+'</div>'+workers+'<p class="'+(item.move?'amber':'subtle')+'">'+state+'</p><div class="actionrow">'+outputs+'</div></section>';
  }).join('');
}
function showRail(){
  const p=current(), {kind,idx}=panel;
  $('layout').className=open?(wide&&kind!=='overview'?'wide':''):'closed';
  $('toggle').classList.toggle('active',open);
  $('toggle').setAttribute('aria-expanded',String(open));
  const railTitle=p.items?'Work items':'Subtasks';
  $('toggle').textContent=railTitle+' · '+(p.items||p.workers).length;
  $('rail').hidden=!open;
  if(!open)return;
  const back=button('‹ '+railTitle,'overview','','crumb');
  const headings={overview:railTitle,child:'Child terminal',issue:'Issue',pr:'Pull request'};
  const heading=headings[kind] || ({Diff:'Diff viewer',File:'File viewer',Evidence:'Visual evidence'}[p.outputs[idx].type]);
  const header='<div class="asidehead"><h2>'+heading+'</h2><span class="grow"></span>'+
  (kind!=='overview'?button(wide?'Narrow':'Widen','width','','control'):'')+button('Close','close','','control')+'</div>';
  let body='';
  if(kind==='overview'){
    if(p.items) body=workItems(p);
    else body='<small>Delegated by '+p.name+' · '+p.host+'</small>'+p.workers.map((w,i)=>'<section class="card"><div class="row"><span class="dot '+w.tone+'"></span><h3>'+w.name+'</h3><span class="grow"></span><small>'+w.age+'</small></div><span class="sub">'+w.status+' · '+w.harness+'</span><p>'+w.note+'</p><div class="actionrow">'+button('Open terminal','child',i)+p.outputs.map((o,j)=>o.child===i?button('View '+o.type.toLowerCase(),'output',j,'control'):'').join('')+'</div></section>').join('');
  } else if(kind==='child'){
    const w=p.workers[idx],id=key(idx);
    body=back+'<div class="reader"><small>'+(w.parentWorker===undefined?p.name:p.workers[w.parentWorker].name)+' › '+p.host+'</small><h2>'+w.name+'</h2><small>'+w.harness+' · '+w.status+'</small><div class="childTerm"><div class="history">'+escapeText(w.output)+'</div><p>'+w.note+'</p><div class="history">'+escapeText(historyText(id))+'</div>'+
    (childTyping?'<form class="command" id="childForm"><span class="lav">❯</span><input id="childInput" aria-label="Input to '+w.name+'" autocomplete="off" placeholder="Message '+w.name+'…"></form>':'')+'</div>'+
    (childTyping?button('Return input to parent','parentFocus'):button('Type in this child','type'))+'<div class="childTools">'+childTools(idx)+'<button class="control" data-verify-worker="'+idx+'">'+(p.workers.some(child=>child.parentWorker===idx)?'Open verification box':'Delegate verification')+'</button></div><h3 class="sect">Delegated access</h3><p>'+w.scope+'</p>'+p.outputs.map((o,j)=>o.child===idx?button(o.type+' · '+o.title,'output',j,'file'):'').join('')+'</div>';
  } else if(kind==='issue' || kind==='pr'){
    const item=p.items[idx], isPR=kind==='pr';
    body=back+'<div class="reader"><small>'+p.repo+' / '+(isPR?'PR #'+item.pr:'Issue #'+item.issue)+'</small><h2>'+item.title+'</h2>'+
      '<p>'+escapeText(isPR?item.prNote:item.summary)+'</p>'+
      p.outputs.filter(o=>item.workers.includes(o.child) && (!(item.issue && item.pr) || (isPR?o.type!=='File':o.type==='File'))).map(o=>button(o.title,'output',p.outputs.indexOf(o),'file')).join('')+
      ((isPR?item.issue:item.pr)?button(isPR?'Linked issue #'+item.issue:'Delivery PR #'+item.pr,isPR?'issue':'pr',idx,'control'):'')+'</div>';
  } else {
    const o=p.outputs[idx], w=p.workers[o.child];
    body=back+'<div class="reader"><small>'+p.name+' › '+w.name+' · '+p.host+'</small><h2>'+o.title+'</h2><small>'+o.info+'</small>'+
    (o.type==='Evidence'?evidenceView():o.type==='Diff'?'<pre>'+o.lines.map(l=>'<span class="'+(l.startsWith('−')?'del':l.startsWith('+')?'add':'')+'">'+escapeText(l)+'</span>').join('\n')+'</pre>':'<pre style="white-space:pre-wrap">'+escapeText(o.content)+'</pre>')+button('Open '+w.name+' terminal','child',o.child)+'</div>';
  }
  $('rail').innerHTML=header+'<div class="contents">'+body+'</div>';
  if($('childInput'))$('childInput').value=drafts.get(key(idx))||'';
}
function inspect(kind,idx){if(kind==='output' && current().outputs[idx].type==='Evidence')wide=true;panel={kind,idx};childTyping=false;open=true;showRail();}
function closeRail(){open=false;childTyping=false;showRail();$('parentInput').focus();}
document.addEventListener('click',event=>{
  const b=event.target.closest('[data-do]');if(!b)return;
  const i=Number(b.dataset.idx);
  switch(b.dataset.do){
    case 'project':project=i;wide=false;renderParent();inspect('overview');$('parentInput').focus();break;
    case 'item':if(expandedItems.has(i)) expandedItems.delete(i);else expandedItems.add(i);showRail();$('rail').querySelector('[data-do=item][data-idx="'+i+'"]').focus();break;
    case 'issue':case 'pr':case 'child':case 'output':inspect(b.dataset.do,i);$('parentInput').focus({preventScroll:true});break;
    case 'overview':inspect('overview');$('parentInput').focus({preventScroll:true});break;
    case 'width':wide=!wide;showRail();$('rail').querySelector('[data-do=width]').focus();break;
    case 'close':closeRail();break;
    case 'type':childTyping=true;showRail();$('childInput').focus();break;
    case 'parentFocus':childTyping=false;showRail();$('parentInput').focus();break;
  }
});
$('toggle').onclick=()=>{if(open)closeRail();else inspect('overview');};
document.addEventListener('input',e=>{
  if(e.target.id==='parentInput')drafts.set(key(),e.target.value);
  if(e.target.id==='childInput')drafts.set(key(panel.idx),e.target.value);
});
document.addEventListener('submit',e=>{
  if(!['parentForm','childForm'].includes(e.target.id))return;
  e.preventDefault();
  const parent=e.target.id==='parentForm',field=$(parent?'parentInput':'childInput'),id=parent?key():key(panel.idx);
  if(!field.value.trim())return;
  entries.set(id,[...(entries.get(id)||[]),field.value]);drafts.delete(id);field.value='';
  if(parent){$('parentHistory').textContent=historyText(id);$('parentHistory').scrollIntoView({block:'nearest'});}
  else {showRail();$('childInput').focus();}
});
document.addEventListener('keydown',e=>{if(e.key==='Escape'&&!$('layout').hidden&&open&&!$('toolDialog').open&&!e.defaultPrevented){if(panel.kind==='overview')closeRail();else{inspect('overview');$('parentInput').focus();}}});
renderParent();showRail();$('parentInput').focus({preventScroll:true});
