// The same work items drive the inbox, the manager terminal, and its inspector.
factory.repo='tip-split';
release.repo='release-kit';
docs.repo='developer-guide';
Object.assign(factory.items[0],{summary:'A four-way split displays three decimal places. Round the displayed share to cents.',prNote:'Ready for review. Tests passed in the delivery box. No GitHub CI configured.',age:'3 min ago'});
Object.assign(factory.items[1],{issue:14,summary:'Verify the setup guide from a clean checkout.',stage:'Working',age:'1 min ago'});
factory.items.push({title:'Handle an empty party size',issue:16,summary:'Decide how the bill calculator should handle a blank people field.',stage:'Queued',move:'',workers:[],age:'Just received'});
release.items=[
  {title:'Set the timeout retry policy',issue:41,summary:'A timeout can be transient. The test worker needs the retry limit before delivery can continue.',move:'Answer the retry question',workers:[0],age:'2 min ago'},
  {title:'Rehearse the restore path',issue:43,summary:'Exercise rollback against the previous release fixture.',stage:'Working',workers:[1],age:'1 min ago'},
  {title:'Prepare release notes',pr:47,summary:'Review the notes drafted for the release.',prNote:'Draft pull request. The worker has attached the release notes.',stage:'Ready',workers:[2],age:'4 min ago'}
];
docs.items=[{title:'Verify the installation guide',issue:8,summary:'A clean install revealed a missing prerequisite. The report is ready to read.',stage:'Ready',workers:[0],age:'3 min ago'}];
const queued=factory.items[2];
function dispatchTriage(){
  if(queued.workers.length)return;
  queued.workers.push(factory.workers.length);
  factory.workers.push({name:'Party size triage',harness:'Codex',status:'Working',age:'Just now',tone:'',note:'Checking the empty people field for issue #16.',output:'Preparing a reproduction for tip-split#16…',scope:'Read source and report findings on issue #16.'});
  queued.stage='Working';queued.age='Just now';
}
const dispatchKey='discobox.concept.issue16.dispatched.v1';
try{if(localStorage.getItem(dispatchKey)==='yes')dispatchTriage();}catch{}
// A worker can itself coordinate another box on the same issue or pull request.
function delegateVerification(p, parentIndex) {
  const owner=p.workers[parentIndex];
  const item=p.items.find(i=>i.workers.includes(parentIndex));
  if(!owner || !item)return;
  const existing=item.workers.find(i=>p.workers[i].parentWorker===parentIndex);
  if(existing!==undefined)return existing;
  const index=p.workers.length;
  p.workers.push({name:'Verification for '+owner.name, parentWorker:parentIndex, harness:'Codex',
    status:'Working',tone:'',age:'Just now',note:'Checking the result reported by '+owner.name+'.',
    output:'Preparing an independent check…',scope:'Read the relevant work and report findings to the delegating box.'});
  item.workers.push(index);
  return index;
}
document.addEventListener('click',e=>{
  const b=e.target.closest('[data-verify-worker]');
  if(!b)return;
  const owner=Number(b.dataset.verifyWorker), p=current(), idx=delegateVerification(p,owner);
  const itemIndex=p.items.findIndex(i=>i.workers.includes(owner));
  if(idx!==undefined)location.hash=['terminal',project,itemIndex,'child',idx].join('/');
});
const tickets=projects.flatMap((p,pi)=>p.items.map((item,ii)=>({id:pi+'-'+ii,p,pi,ii,item})));
let scope=-1, filter='All work', selected=tickets[0];
const states=['Needs you','Working','Ready','Queued'];
const phase=t=>t.item.move?'Needs you':t.item.stage;
const color=state=>({'Needs you':'amber','Working':'green','Ready':'violet','Queued':'gray'})[state];
function counts(list,state){return list.filter(t=>phase(t)===state).length;}
const tag=(label)=>'<span class="ref">'+label+'</span>';
function ids(t){return [t.item.issue&&'Issue #'+t.item.issue,t.item.pr&&'PR #'+t.item.pr].filter(Boolean);}
function workspace(kind,idx){
  const t=selected;
  if(!t)return;
  location.hash=['terminal',t.pi,t.ii,kind,idx??t.ii].join('/');
}
function drawDesk(){
  const scoped=tickets.filter(t=>scope<0||scope===t.pi);
  const visible=scoped.filter(t=>filter==='All work'||phase(t)===filter);
  if(!visible.includes(selected))selected=visible[0];
  $('deskTitle').textContent=scope<0?'Work inbox':projects[scope].name;
  $('deskScope').textContent=scope<0?'Across '+projects.length+' orchestrators':projects[scope].repo+'  /  '+projects[scope].host;
  $('openLead').hidden=scope<0;
  $('orchestrators').innerHTML='<h2>Discobox</h2><button data-scope="-1" class="scopeRow '+(scope<0?'chosen':'')+'"><strong>▤　Work inbox</strong><b>'+tickets.length+'</b></button><h3>Orchestrators</h3>'+projects.map((p,i)=>{
    const n=counts(tickets.filter(t=>t.pi===i),'Needs you');
    return '<button data-scope="'+i+'" class="scopeRow '+(scope===i?'chosen':'')+'"><span class="scopeGlyph">'+['T','R','D'][i]+'</span><span><strong>'+p.name+'</strong><small>'+p.host+'</small></span>'+(n?'<b class="countAmber" aria-label="'+n+' needs you">'+n+'</b>':'')+'</button>';
  }).join('');
  appendFactoryLinks($('orchestrators'));
  $('inbox').querySelector('.filters').innerHTML=['All work',...states].map(f=>'<button data-filter="'+f+'" aria-pressed="'+(f===filter)+'">'+f+' <small>'+(f==='All work'?scoped.length:counts(scoped,f))+'</small></button>').join('');
  $('workList').innerHTML=states.map(s=>{
    const group=visible.filter(t=>phase(t)===s);
    if(!group.length)return '';
    return '<section class="ticketGroup"><h3><i class="signal '+color(s)+'"></i>'+s+'<small>'+group.length+'</small></h3>'+group.map(t=>'<button class="ticket '+(t===selected?'current':'')+'" data-ticket="'+t.id+'" aria-pressed="'+(t===selected)+'"><span><strong>'+t.item.title+'</strong><small>'+t.p.repo+'　'+ids(t).join('　·　')+'</small></span><span class="ticketTime">'+t.item.age+'</span></button>').join('')+'</section>';
  }).join('')||'<p class="empty">No work in this state.</p>';
  const d=$('workDetail');
  if(!selected){d.innerHTML='<h2>Work detail</h2><p class="empty">Select another filter to see work.</p>';return;}
  const t=selected, {item,p}=t, outputs=p.outputs.map((o,i)=>({o,i})).filter(x=>item.workers.includes(x.o.child));
  d.innerHTML='<div class="detailHead"><small>'+p.name+'　/　'+p.host+'</small><h2>'+item.title+'</h2><div class="detailRefs">'+(item.issue?'<button data-ref="issue">'+tag('Issue #'+item.issue)+'</button>':'')+(item.pr?'<button data-ref="pr">'+tag('PR #'+item.pr)+'</button>':'')+'</div><p>'+item.summary+'</p></div>'+
    (item.move?'<section class="next"><small>Your move</small><strong>'+item.move+'</strong><button class="primary" data-inspect="'+(outputs.some(x=>x.o.type==='Evidence')?'evidence':'worker')+'">'+(outputs.some(x=>x.o.type==='Evidence')?'Compare before & after':'Open worker terminal')+'　↗</button></section>':'')+
    '<h3>Delegation</h3><button class="actor lead" data-destination="lead"><b>'+p.name+'</b><small>Orchestrator terminal　↗</small></button>'+item.workers.map(i=>'<button class="actor worker" data-worker-terminal="'+i+'"><b>'+p.workers[i].name+'</b><small>'+(p.workers[i].parentWorker===undefined?p.workers[i].status:'Via '+p.workers[p.workers[i].parentWorker].name)+'　↗</small></button>').join('')+
    (item===queued&&!item.workers.length?'<p class="empty">Awaiting triage assignment.</p><button class="primary" id="assign">Delegate triage</button>':'')+
    (outputs.length?'<h3>Evidence & files</h3>'+outputs.map(x=>'<button class="artifact" data-artifact="'+x.i+'"><span>'+x.o.type+'</span><strong>'+x.o.title+'</strong><i>›</i></button>').join(''):'');
}
$('desk').addEventListener('click',e=>{
  const b=e.target.closest('button');if(!b)return;
  if(b.hasAttribute('data-scope')){scope=Number(b.dataset.scope);filter='All work';drawDesk();return;}
  if(b.dataset.filter){filter=b.dataset.filter;drawDesk();return;}
  if(b.dataset.ticket){selected=tickets.find(t=>t.id===b.dataset.ticket);drawDesk();if(matchMedia('(max-width:760px)').matches)$('workDetail').scrollIntoView({block:'start'});return;}
  if(b.id==='openLead'){location.hash='terminal/'+scope+'/0/overview/0';return;}
  if(!selected)return;
  if(b.id==='assign'){dispatchTriage();try{localStorage.setItem(dispatchKey,'yes');}catch{}filter='All work';drawDesk();return;}
  if(b.dataset.ref)workspace(b.dataset.ref);
  if(b.dataset.destination)workspace('overview');
  if(b.dataset.workerTerminal!==undefined)workspace('child',Number(b.dataset.workerTerminal));
  if(b.dataset.artifact!==undefined)workspace('output',Number(b.dataset.artifact));
  if(b.dataset.inspect==='worker')workspace('child',selected.item.workers[0]);
  if(b.dataset.inspect==='evidence')workspace('output',selected.p.outputs.findIndex(o=>o.type==='Evidence'&&selected.item.workers.includes(o.child)));
});
function route(){
  const parts=location.hash.slice(1).split('/');
  if (renderFactoryRoute(parts)) return;
  const terminal=parts[0]==='terminal' && projects[parts[1]]?.items?.[parts[2]]!==undefined;
  $('layout').hidden=!terminal;$('desk').hidden=terminal;
  document.body.classList.toggle('inboxMode',!terminal);
  if(!terminal){$('breadcrumb').textContent='Orchestrators';drawDesk();return;}
  const t=tickets.find(t=>t.id===parts[1]+'-'+parts[2]);if(!t){location.hash='inbox';return;}
  selected=t;const [,p,i,kind,index]=parts;
  if(project!==Number(p))hideShell();
  project=Number(p);wide=false;expandedItems.clear();expandedItems.add(Number(i));renderParent();shellView(false);
  const n=Number(index);
  const valid=(kind==='issue'&&t.item.issue||kind==='pr'&&t.item.pr)&&n===t.ii || kind==='child'&&t.item.workers.includes(n) || kind==='output'&&t.item.workers.includes(t.p.outputs[n]?.child);
  inspect(valid?kind:'overview',valid?n:undefined);$('parentInput').focus({preventScroll:true});
}
document.addEventListener('click',e=>{
  const b=e.target.closest('#parents [data-do=project]');if(!b)return;
  scope=Number(b.dataset.idx);selected=tickets.find(t=>t.pi===scope);filter='All work';
  history.replaceState(null,'','#terminal/'+scope+'/0/overview/0');
});
window.addEventListener('hashchange',route);
route();
