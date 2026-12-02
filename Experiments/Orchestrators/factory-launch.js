// Offline launch wireframe. Persist only fixture choices and the demo stage.
const factoryHosts = {
  'This Mac': {pools: ['Default'], harnesses: ['Claude Code', 'Codex']},
  'Build host': {pools: ['Build pool', 'Default'], harnesses: ['Codex']}
};
const factoryStore = 'discobox.prototype.factory-launch.v1';
let managers = [];
try {
  const saved = JSON.parse(sessionStorage.getItem(factoryStore) || '[]');
  managers = saved.filter(manager => factoryHosts[manager.host]?.pools.includes(manager.pool)
    && factoryHosts[manager.host].harnesses.includes(manager.harness)
    && Number.isInteger(manager.id) && ['setup', 'sample', 'repository'].includes(manager.stage));
} catch { /* An ephemeral browser can still run the wireframe. */ }

function rememberManagers() {
  try { sessionStorage.setItem(factoryStore, JSON.stringify(managers)); } catch { /* Use memory. */ }
}
function managerURL(manager) { return '#factory-manager/' + manager.id; }
function appendFactoryLinks(container, active) {
  for (const manager of managers) {
    const link = document.createElement('a');
    link.href = managerURL(manager);
    link.className = 'factoryLink';
    link.textContent = 'Software factory';
    if (manager === active) link.setAttribute('aria-current', 'page');
    const caption = document.createElement('small');
    caption.textContent = [manager.host, manager.pool, manager.harness].join(' · ');
    link.append(caption);
    container.append(link);
  }
}
function updateFactoryChoices() {
  const host = factoryHosts[$('factoryComputer').value];
  for (const [field, options] of [['factoryPool', host.pools], ['factoryAgent', host.harnesses]]) {
    $(field).replaceChildren(...options.map(name => new Option(name, name)));
  }
  showExistingFactory();
}
function showExistingFactory() {
  const existing = managers.findLast(manager => manager.host === $('factoryComputer').value && manager.pool === $('factoryPool').value);
  $('existingFactory').hidden = !existing;
  $('createFactory').textContent = existing ? 'Create another manager' : 'Create factory manager';
  if (existing) $('resumeFactory').href = managerURL(existing);
}
$('factoryComputer').addEventListener('change', updateFactoryChoices);
$('factoryPool').addEventListener('change', showExistingFactory);
$('cancelFactory').onclick = () => { location.hash = 'inbox'; };
$('factoryDialog').addEventListener('cancel', event => {
  event.preventDefault();
  location.hash = 'inbox';
});
$('factoryForm').addEventListener('submit', event => {
  event.preventDefault();
  if (!$('factoryDialog').open) return;
  const manager = {id: (managers.at(-1)?.id ?? 0) + 1, host: $('factoryComputer').value,
    pool: $('factoryPool').value, harness: $('factoryAgent').value, stage: 'setup'};
  managers.push(manager);
  rememberManagers();
  $('factoryDialog').close();
  location.hash = managerURL(manager);
});

function renderManager(manager) {
  $('factoryList').replaceChildren();
  appendFactoryLinks($('factoryList'), manager);
  $('factoryLocation').textContent = manager.host + ' › ' + manager.pool;
  $('factoryHarness').textContent = 'Manager terminal · ' + manager.harness;
  const transcript = $('factoryTranscript');
  transcript.replaceChildren();
  function line(content, style) {
    const node = document.createElement('p');
    node.className = style;
    node.textContent = content;
    transcript.append(node);
  }
  line('❯ /setup', 'user');
  line('Would you like to try the sample or set up your own repositories?', '');
  line('The sample creates a small private GitHub repository. With your own repositories, we’ll choose the jobs and limits together.', 'subtle');
  if (manager.stage === 'sample') {
    line('❯ Try the sample', 'user');
    line('We’ll need your approval to create the private sample repository. After that, you can describe the bug you want the factory to fix.', '');
  } else if (manager.stage === 'repository') {
    line('❯ Use my repositories', 'user');
    line('Which GitHub repositories should the factory work on, and which account should it use?', '');
  }
  $('factoryStatus').textContent = manager.stage === 'setup' ? 'Waiting for your choice' : 'Setup in progress';
  $('factoryReply').hidden = manager.stage !== 'setup';
  $('factoryInput').placeholder = 'Type “sample” or “my repos”';
  $('factoryInput').value = '';
  if (manager.stage === 'setup') $('factoryInput').focus({preventScroll:true});
}

$('factoryReply').addEventListener('submit', event => {
  event.preventDefault();
  const manager = managers.find(item => managerURL(item) === location.hash);
  if (!manager) return;
  const input = $('factoryInput');
  const value = input.value.trim().toLowerCase();
  if (value.includes('sample')) manager.stage = 'sample';
  else if (value.includes('repo')) manager.stage = 'repository';
  else { input.setCustomValidity('For this preview, enter “sample” or “my repos”.'); input.reportValidity(); return; }
  rememberManagers();
  renderManager(manager);
});
$('factoryInput').oninput = event => event.target.setCustomValidity('');

function renderFactoryRoute(parts) {
  const opening = parts[0] === 'new-factory';
  const manager = parts[0] === 'factory-manager' && managers.find(item => String(item.id) === parts[1]);
  const dialog = $('factoryDialog');
  if (!opening && dialog.open) dialog.close();
  $('factoryWorkspace').hidden = !manager;
  document.body.classList.toggle('factoryPreview', Boolean(manager));
  if (opening) {
    $('desk').hidden = false; $('layout').hidden = true;
    document.body.classList.add('inboxMode');
    $('breadcrumb').textContent = 'Orchestrators';
    drawDesk();
    updateFactoryChoices();
    if (!dialog.open) dialog.showModal();
    return true;
  }
  if (!manager) return false;
  $('desk').hidden = true; $('layout').hidden = true;
  document.body.classList.remove('inboxMode');
  $('breadcrumb').textContent = manager.host + ' › Software factory';
  renderManager(manager);
  return true;
}
