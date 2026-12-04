const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {test} = require('node:test');
const {createContext, runInContext} = require('node:vm');

const init = readFileSync(`${__dirname}/shortcuts.js`, 'utf8');
const browser = `
  const messages = [];
  let listener;
  let suppressed = 0;
  class Event {
    preventDefault() { suppressed++; }
    stopImmediatePropagation() {}
  }
  class KeyboardEvent extends Event {
    constructor(key, trusted) {
      super();
      this.originalKey = key;
      Object.defineProperty(this, 'isTrusted', {value: trusted});
    }
    get key() { return this.originalKey; }
    get altKey() { return false; }
    get shiftKey() { return false; }
    get repeat() { return false; }
    get ctrlKey() { return true; }
    get metaKey() { return false; }
  }
  class Element { matches() { return false; } }
  class HTMLElement extends Element { get isContentEditable() { return false; } }
  class Document { get activeElement() { return new HTMLElement(); } }
  const document = new Document();
  const window = globalThis;
  window.top = window;
  window.chrome = {webview: {postMessage: message => messages.push(message)}};
  window.addEventListener = (_, callback) => { listener = callback; };
`;

test('shortcuts use captured browser methods and match only their own keys', () => {
  const context = createContext();
  runInContext(browser, context);
  runInContext(init.replace('__DISCOBOX_MAC__', 'false'), context);
  runInContext(`
    Object.prototype.r = 'paste';
    String.prototype.toLowerCase = () => { throw Error('page replaced toLowerCase'); };
    Object.defineProperty(KeyboardEvent.prototype, 'key', {get() { throw Error('page replaced key'); }});
    Object.defineProperty(Document.prototype, 'activeElement', {get() { throw Error('page replaced activeElement'); }});
    chrome.webview.postMessage = () => { throw Error('page replaced postMessage'); };
    listener(new KeyboardEvent('r', true));
    listener(new KeyboardEvent('V', false));
  `, context);
  assert.equal(runInContext('messages.length', context), 0);
  assert.equal(runInContext('suppressed', context), 0);
  runInContext("listener(new KeyboardEvent('V', true));", context);
  assert.deepEqual(JSON.parse(runInContext('messages[0]', context)), {kind: 'shortcut', value: 'paste'});
  assert.equal(runInContext('suppressed', context), 1);
});
