const params = new URLSearchParams(location.hash.slice(1));
const wasm = params.get('w');
const target = wasm
  ? `https://stellarsecurityportal.com/dev-tools#wasm=${wasm}`
  : 'https://stellarsecurityportal.com/dev-tools';
location.replace(target);
