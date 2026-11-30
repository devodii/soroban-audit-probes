const API = 'https://stellarsecurityportal.com/devtools/api/dev-tools';
const status = document.getElementById('status');

const fail = (message) => {
  status.textContent = message;
};

const params = new URLSearchParams(location.hash.slice(1));
const flagged = new Set((params.get('fn') || '').split(',').filter(Boolean));
const wasm = params.get('w');

const run = async () => {
  if (!wasm) return fail('This link has no contract in it. Use the link from your run summary.');
  const padded = wasm.padEnd(Math.ceil(wasm.length / 4) * 4, '=');
  const base64 = padded.replace(/-/g, '+').replace(/_/g, '/');
  status.textContent = 'Asking Inferara soroban-ret to decompile it.';
  const response = await fetch(`${API}/disassemble`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ wasm_base64: base64, spec_only: false }),
  });
  if (!response.ok) return fail(`The Dev Tools API answered ${response.status}. Try again in a minute.`);
  const data = await response.json();
  document.getElementById('title').textContent = `Inspect ${[...flagged].join(', ') || 'the contract'}`;
  const list = document.getElementById('functions');
  for (const fn of data.contract_info.functions) {
    const item = document.createElement('li');
    item.textContent = `${fn.name}(${fn.params.map((p) => `${p.name}: ${p.type_name}`).join(', ')})`;
    if (flagged.has(fn.name)) item.textContent += '  flagged by the probes';
    if (!fn.body_recovered) item.textContent += '  body not recovered';
    list.append(item);
  }
  document.getElementById('source').textContent = data.source;
  document.getElementById('result').hidden = false;
  status.hidden = true;
};

run().catch(() => fail('Could not reach the Dev Tools API.'));
