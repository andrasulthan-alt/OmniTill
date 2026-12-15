// The only job of this file is to start the Rust app. Everything else is WebAssembly.
import start from './omnitill.js';

start().catch((e) => {
  console.error(e);
  const p = document.querySelector('#boot p');
  if (p) p.textContent = 'OmniTill could not start. Update your browser (on Android: Android System WebView), then try again.';
});
