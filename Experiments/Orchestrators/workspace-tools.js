// Workspace chrome uses local fixtures; terminal text never drives tool selection.
const owners = new Map();
let preferredEditor = 'VS Code';
let sheetOwner;
let activeFile = '', directory = '';
const dialog = $('toolDialog');
const sampleFiles = [
  {'manager.json':'{\n  "workers": { "max": 4 }\n}', 'README.md':'# Tip Split factory\n\nTriage incoming issues and review worker evidence.', 'docs/workflow.md':'Review the issue, inspect delivery evidence, then decide.'},
  {'README.md':'# Release 1.8\n\nRun the release checks before tagging.', 'docs/checklist.md':'Verify retry policy\nRehearse rollback\nReview release notes'},
  {'README.md':'# Docs refresh\n\nVerify installation from a clean checkout.', 'docs/setup.md':'Install the CLI tools, then bootstrap the repository.'}
];
function owner(worker=-1){
  const p=current(), w=p.workers[worker];
  const id=key('tools-'+worker);
  if(!owners.has(id)){
    const files=w?{'README.md':'# '+w.name+'\n\n'+w.note}:{...sampleFiles[project]};
    if(w) for(const out of p.outputs.filter(o=>o.child===worker)){
      if(out.type==='Diff')files[out.title]=out.lines.filter(l=>!l.startsWith('−')).map(l=>l.slice(2)).join('\n');
      if(out.type==='File')files[out.title.includes('.')?out.title:'verdict.md']=out.content;
      if(out.type==='Evidence'){files['docs/before.png']={image:'tip-before.png'};files['docs/after.png']={image:'tip-after.png'};}
    }
    owners.set(id,{name:w?.name||p.name,host:p.host,harness:w?.harness||p.harness,worker,project,files:Object.assign(Object.create(null),files),shells:[],serial:0,selected:null,forward:false});
  }
  return owners.get(id);
}
function childTools(idx){
  return ['files','shell','editors','desktop','services','inspector'].map((tool,i)=>'<button class="ctrl" data-tool="'+tool+'" data-worker="'+idx+'">'+['Files','Shell','Editor','Desktop','Services','Inspector'][i]+'</button>').join('');
}
function act(label,action){return '<button class="ctrl" data-act="'+action+'">'+label+'</button>';}
function present(title,html){
  $('toolTitle').textContent=title;
  $('toolOwner').textContent=sheetOwner.host+' › '+sheetOwner.name;
  $('toolBody').innerHTML=html;
  if(!dialog.open)dialog.showModal();
}
function fileView(){
  const files=sheetOwner.files, dirs=new Set(), names=[];
  for(const path of Object.keys(files).sort()){
    if(!path.startsWith(directory))continue;
    const rest=path.slice(directory.length);
    if(rest.includes('/'))dirs.add(rest.split('/')[0]);else names.push(rest);
  }
  const list=[...dirs].map(d=>'<button data-folder="'+escapeText(directory+d+'/')+'">▸ '+escapeText(d)+'/</button>').concat(names.map(n=>'<button data-file="'+escapeText(directory+n)+'" aria-current="'+(activeFile===directory+n)+'">'+escapeText(n)+'</button>')).join('');
  const content=files[activeFile];
  const preview=content===undefined?'Select a file to preview.':typeof content==='string'?'<pre>'+escapeText(content)+'</pre>':'<img src="'+content.image+'" alt="Sample file preview">';
  present('Files','<div class="toolActions"><strong>/workspace/'+escapeText(directory)+'</strong><span class="grow"></span>'+(directory?act('Up','up'):'')+act('Upload…','upload')+'<input id="upload" type="file" hidden></div><div class="filesLayout"><div class="fileList">'+list+'</div><div class="preview"><b>'+escapeText(activeFile)+'</b>'+preview+(content!==undefined?act('Download','download'):'')+'</div></div>');
}
function editorMenu(){
  present('Choose editor','<div class="toolActions">'+['VS Code','Zed'].map(name=>act((name===preferredEditor?'✓ ':'')+name,'choose-'+name)).join('')+'</div><p class="sub">Sample installed editors on this Mac.</p>');
}
function editorLaunch(){
  $('launchEditor').textContent=preferredEditor;
  present('Open in '+preferredEditor,'<p>Open the workspace for <b>'+escapeText(sheetOwner.name)+'</b> on '+sheetOwner.host+'.</p><pre class="editorRoute">'+escapeText('Discobox → '+sheetOwner.host+' → '+sheetOwner.name+' → /workspace')+'</pre><p class="sub">Launcher preview. The native app opens the local editor on this box.</p>');
}
function services(){
  present('Services','<div class="serviceLine"><span class="dot"></span><strong>Workspace preview</strong><span class="grow"></span><code>TCP 8080</code></div><div class="toolActions">'+(sheetOwner.forward?'<span class="mint">Forwarded · localhost:49180</span>'+act('Open preview','preview')+act('Disconnect','forward'):act('Forward port','forward'))+'</div>');
}
function desktop(service=false){
  const tip=sheetOwner.project===0;
  present(service?'Service preview':'Desktop','<div class="desktopFrame"><small>'+escapeText(sheetOwner.name)+' · '+(service?'localhost:8080':'Box desktop')+'</small>'+(tip?'<img class="desktopCapture" src="tip-after.png" alt="Tip Split sample application">':'<div class="preview"><pre>'+escapeText(sheetOwner.files['README.md'])+'</pre></div>')+'</div>');
}
function inspector(){
  const o=sheetOwner, p=projects[o.project];
  const rows=[['Computer',o.host],['Harness',o.harness],['Box',o.name],['Relationship',o.worker<0?'Parent':p.name+' › child'],['Delegated access',o.worker<0?'Discobox API enabled':p.workers[o.worker].scope]];
  present('Box inspector',rows.map(([k,v])=>'<div class="metadata"><span>'+k+'</span><strong>'+escapeText(v)+'</strong></div>').join('')+'<div class="toolActions">'+act('Workspace files','files')+act('Services','services')+act('Activity','activity')+act('Tags','tags')+act('Tools & additional agent…','tools')+'</div>');
}
let trayOwner=null;
function newShell(o,agent=false){
  const s={id:++o.serial,agent,lines:[agent?o.harness+' · additional session in '+o.name:'Connected to '+o.name+' · '+o.host],draft:''};
  o.shells.push(s);o.selected=s.id;
}
function shellView(focus=true){
  const tray=$('shellTray'),o=trayOwner;
  $('shellLabel').textContent=owner().shells.length?'Shells · '+owner().shells.length:'New shell';
  tray.hidden=!o;
  if(!o){tray.innerHTML='';return;}
  const s=o.shells.find(x=>x.id===o.selected);
  tray.innerHTML='<div class="shellbar"><strong>Shells</strong><select aria-label="Choose shell" id="shellSelect">'+o.shells.map(x=>'<option value="'+x.id+'" '+(x===s?'selected':'')+'>'+ (x.agent?'Agent ':'Shell ')+x.id+'</option>').join('')+'</select>'+act('+ Shell','addShell')+'<span class="grow"></span>'+act(s.agent?'End session':'End shell','endShell')+act('Hide','hideShell')+'</div><div class="shellpath">'+escapeText(o.host+' › '+o.name+' · /workspace')+'</div><pre class="shellout" id="shellOut"></pre><form id="shellForm" class="command"><span class="mint">$</span><input id="shellInput" aria-label="Shell command" autocomplete="off" placeholder="'+(s.agent?'Message this agent…':'Try ls, pwd, or cat README.md')+'"></form>';
  $('shellInput').value=s.draft;$('shellOut').textContent=s.lines.join('\n');$('shellOut').scrollTop=$('shellOut').scrollHeight;
  if(focus)$('shellInput').focus({preventScroll:true});
}
function showShell(o){trayOwner=o;if(!o.shells.length)newShell(o);shellView();}
function hideShell(){trayOwner=null;shellView(false);$('parentInput').focus({preventScroll:true});}
function command(o,s,text){
  if(s.agent){s.lines.push('❯ '+text);return;}
  if(text==='clear'){s.lines=[];return;}
  let result;
  if(text==='pwd')result='/workspace';
  else if(text==='ls'||text==='ls -la')result=Object.keys(o.files).join('   ');
  else if(text.startsWith('cat ')){const file=o.files[text.slice(4)];result=typeof file==='string'?file:'No text preview for this path.';}
  else result='Simulated shell · try pwd, ls, cat README.md, or clear.';
  s.lines.push('$ '+text,result);
}
$('closeTool').onclick=()=>dialog.close();
dialog.addEventListener('close',()=>{if(trayOwner)$('shellInput')?.focus();else $('parentInput').focus({preventScroll:true});});
document.addEventListener('click',async e=>{
  const t=e.target.closest('[data-tool]');
  if(t){
    sheetOwner=owner(t.hasAttribute('data-worker')?Number(t.dataset.worker):-1);
    switch(t.dataset.tool){
      case 'shell':showShell(sheetOwner);break;
      case 'files':activeFile='README.md';directory='';fileView();break;
      case 'editors':editorMenu();break;
      case 'editor':editorLaunch();break;
      case 'desktop':desktop();break;
      case 'services':services();break;
      case 'inspector':inspector();break;
    }
    return;
  }
  if(e.target.closest('[data-do="project"]')){hideShell();return;}
  const folder=e.target.closest('[data-folder]'),file=e.target.closest('[data-file]');
  if(folder){directory=folder.dataset.folder;activeFile='';fileView();return;}
  if(file){activeFile=file.dataset.file;fileView();return;}
  const a=e.target.closest('[data-act]')?.dataset.act;
  if(!a)return;
  if(a.startsWith('choose-')){preferredEditor=a.slice(7);editorLaunch();return;}
  switch(a){
    case 'files':directory='';activeFile='README.md';fileView();break;
    case 'up':directory=directory.split('/').slice(0,-2).join('/');if(directory)directory+='/';activeFile='';fileView();break;
    case 'upload':$('upload').click();break;
    case 'download':{
      const value=sheetOwner.files[activeFile],link=document.createElement('a');
      const local=typeof value==='string';link.href=local?URL.createObjectURL(new Blob([value],{type:'text/plain'})):value.image;
      link.download=activeFile.split('/').pop();link.click();if(local)setTimeout(()=>URL.revokeObjectURL(link.href),1000);break;
    }
    case 'forward':sheetOwner.forward=!sheetOwner.forward;services();break;
    case 'services':services();break;
    case 'preview':desktop(true);break;
    case 'tags':{
      const item=sheetOwner.project===0 && sheetOwner.worker>=0?factory.items.find(item=>item.workers.includes(sheetOwner.worker)):null;
      const tags=sheetOwner.worker<0?{role:'manager'}:{role:'worker'};
      if(item?.issue)Object.assign(tags,{repo:'tip-split',issue:item.issue});
      if(item?.pr && sheetOwner.worker===1)tags.pr=item.pr;
      present('Tags',Object.entries(tags).map(([k,v])=>'<div class="metadata"><code>'+k+'</code><strong>'+v+'</strong></div>').join(''));break;
    }
    case 'tools':{
      const p=projects[sheetOwner.project];
      const diff=p.outputs.find(o=>o.type==='Diff' && (sheetOwner.worker<0 || sheetOwner.worker===o.child));
      present('Tools & additional agent','<div class="toolActions">'+(diff?act('Review '+diff.title,'diffTool'):'')+act('Open another agent session','newAgent')+'</div><small>Additional sessions use this box’s harness and workspace.</small>');break;
    }
    case 'newAgent':{
      trayOwner=sheetOwner;newShell(trayOwner,true);dialog.close();shellView();break;
    }
    case 'diffTool':{
      const idx=current().outputs.findIndex(o=>o.type==='Diff' && (sheetOwner.worker<0 || sheetOwner.worker===o.child));
      if(idx>=0){dialog.close();inspect('output',idx);}break;
    }
    case 'activity':present('Activity','<p>'+escapeText(sheetOwner.worker<0?projects[sheetOwner.project].report:projects[sheetOwner.project].workers[sheetOwner.worker].note)+'</p>');break;
    case 'addShell':newShell(trayOwner);shellView();break;
    case 'hideShell':hideShell();break;
    case 'endShell':trayOwner.shells=trayOwner.shells.filter(s=>s.id!==trayOwner.selected);if(!trayOwner.shells.length){hideShell();break;}trayOwner.selected=trayOwner.shells.at(-1).id;shellView();break;
  }
});
document.addEventListener('change',async e=>{
  if(e.target.id==='shellSelect'){trayOwner.selected=Number(e.target.value);shellView();return;}
  if(e.target.id!=='upload'||!e.target.files.length)return;
  const f=e.target.files[0],o=sheetOwner,path=directory+f.name;
  if(Object.hasOwn(o.files,path)){alert('A file with that name already exists.');return;}
  if(f.size>1024*1024 || (!f.type.startsWith('text/') && !/\.(md|txt|json|js|go|swift|csv)$/i.test(f.name))){alert('Choose a text file up to 1 MB for this prototype.');return;}
  const value=await f.text();
  o.files[path]=value;
  if(dialog.open&&sheetOwner===o&&$('upload')===e.target){activeFile=path;fileView();}
});
document.addEventListener('input',e=>{if(e.target.id==='shellInput')trayOwner.shells.find(s=>s.id===trayOwner.selected).draft=e.target.value;});
document.addEventListener('submit',e=>{
  if(e.target.id!=='shellForm')return;e.preventDefault();
  const s=trayOwner.shells.find(x=>x.id===trayOwner.selected),text=s.draft.trim();if(!text)return;
  command(trayOwner,s,text);s.draft='';shellView();
});
document.addEventListener('keydown',e=>{if(e.key==='Escape'&&!dialog.open&&trayOwner&&$('shellTray').contains(document.activeElement)){e.preventDefault();hideShell();}},true);
