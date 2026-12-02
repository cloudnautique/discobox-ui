// Only native key events can request a host clipboard read from the remote view.
(() => {
  if (window.top !== window) return;
  const post = window.ipc.postMessage.bind(window.ipc);
  const encode = JSON.stringify.bind(JSON);
  const mac = __DISCOBOX_MAC__;
  const nonce = '__DISCOBOX_NONCE__';
  window.addEventListener('keydown', event => {
    if (!event.isTrusted || event.altKey || event.shiftKey || event.repeat ||
        (mac ? !event.metaKey || event.ctrlKey : !event.ctrlKey || event.metaKey)) return;
    const el = document.activeElement;
    if (el && (el.matches('input,textarea') || el.isContentEditable)) return;
    const command = {c:'copy', x:'cut', a:'select-all', v:'paste'}[event.key.toLowerCase()];
    if (typeof command !== 'string') return;
    event.preventDefault();
    event.stopImmediatePropagation();
    post('{"kind":"shortcut","value":{"command":' + encode(command) + ',"nonce":"' + nonce + '"}}');
  }, true);
})();
