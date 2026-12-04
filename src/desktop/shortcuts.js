// Shortcut IPC is a hint. Only a matching native keydown can authorize it in the host.
(() => {
  if (window.top !== window) return;
  const mac = __DISCOBOX_MAC__;
  const doc = document;
  const call = Function.prototype.call.bind(Function.prototype.call);
  const getter = (prototype, name) => Object.getOwnPropertyDescriptor(prototype, name).get;
  const activeElement = getter(Document.prototype, 'activeElement');
  const editable = getter(HTMLElement.prototype, 'isContentEditable');
  const htmlElement = HTMLElement.prototype;
  const isPrototypeOf = Object.prototype.isPrototypeOf;
  const matches = Element.prototype.matches;
  const key = getter(KeyboardEvent.prototype, 'key');
  const alt = getter(KeyboardEvent.prototype, 'altKey');
  const shift = getter(KeyboardEvent.prototype, 'shiftKey');
  const ctrl = getter(KeyboardEvent.prototype, 'ctrlKey');
  const meta = getter(KeyboardEvent.prototype, 'metaKey');
  const repeat = getter(KeyboardEvent.prototype, 'repeat');
  const lower = String.prototype.toLowerCase;
  const prevent = Event.prototype.preventDefault;
  const stop = Event.prototype.stopImmediatePropagation;
  const ipc = window.webkit?.messageHandlers?.ipc ?? window.chrome?.webview ?? window.ipc;
  const post = ipc.postMessage.bind(ipc);
  const commands = Object.freeze({__proto__: null, c: 'copy', x: 'cut', a: 'select-all', v: 'paste'});
  const addListener = window.addEventListener.bind(window);
  addListener('keydown', event => {
    if (!event.isTrusted || call(alt, event) || call(shift, event) || call(repeat, event) ||
        (mac ? !call(meta, event) || call(ctrl, event) : !call(ctrl, event) || call(meta, event))) return;
    const el = call(activeElement, doc);
    if (el && (call(matches, el, 'input,textarea') ||
        (call(isPrototypeOf, htmlElement, el) && call(editable, el)))) return;
    const command = commands[call(lower, call(key, event))];
    if (command === undefined) return;
    call(prevent, event);
    call(stop, event);
    post('{"kind":"shortcut","value":"' + command + '"}');
  }, true);
})();
