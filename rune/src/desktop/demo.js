const editor = document.querySelector('textarea');
const rfb = new EventTarget();
let clipboard = '';
rfb.clipboardPasteFrom = text => { clipboard = text; };
rfb.sendKey = key => {
  if (key === 99 || key === 120) {
    const selection = editor.value.slice(editor.selectionStart, editor.selectionEnd);
    rfb.dispatchEvent(new CustomEvent('clipboard', {detail:{text:selection}}));
    if (key === 120) editor.setRangeText('', editor.selectionStart, editor.selectionEnd, 'end');
  }
  if (key === 118) editor.setRangeText(clipboard, editor.selectionStart, editor.selectionEnd, 'end');
  if (key === 97) editor.select();
};
const state = {rfb, connected:true};
