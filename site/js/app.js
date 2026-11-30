const el = (tag, attributes = {}, ...children) => {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(attributes)) {
    if (key === 'class') node.className = value;
    else node.setAttribute(key, value);
  }
  node.append(...children.flat().filter((child) => child !== null && child !== undefined));
  return node;
};

const load = async (path) => {
  const response = await fetch(path);
  return response.ok ? response.json() : null;
};

const slot = (name) => document.querySelector(`[data-slot="${name}"]`);
const chip = (label, kind = label) => el('span', { class: `chip ${kind}` }, label);
const number = (value) => value.toLocaleString('en-US');

const theme = document.documentElement;
const stored = localStorage.getItem('theme');
if (stored) theme.dataset.theme = stored;
document.getElementById('theme').addEventListener('click', () => {
  theme.dataset.theme = theme.dataset.theme === 'dark' ? 'light' : 'dark';
  localStorage.setItem('theme', theme.dataset.theme);
});

const renderProbes = (data) => {
  slot('probes').append(
    ...data.probes.map((probe) =>
      el(
        'article',
        { class: 'card' },
        el('h3', {}, probe.name, chip(probe.status)),
        el('p', {}, probe.summary),
        el('p', {}, probe.how),
        el(
          'details',
          {},
          el('summary', {}, `Audit findings behind it (${probe.cites.length})`),
          el(
            'ul',
            { class: 'cites' },
            ...probe.cites.map((cite) =>
              el('li', {}, chip(cite.severity), el('a', { href: cite.url }, `#${cite.id} ${cite.title}`), el('span', {}, cite.protocol ? ` ${cite.protocol}` : '')),
            ),
          ),
        ),
      ),
    ),
  );
};

const renderControl = (side, report) => {
  const rows = report.probes
    .filter((probe) => probe.outcome !== 'not-applicable')
    .map((probe) => el('tr', {}, el('td', {}, probe.probe), el('td', {}, chip(probe.outcome)), el('td', {}, probe.reason)));
  const functions = report.functions.map((item) =>
    el('tr', {}, el('td', {}, el('code', {}, item.name)), el('td', {}, item.baseline), el('td', {}, item.without_authorisation ?? ''), el('td', {}, item.with_minus_one ?? '')),
  );
  return el(
    'article',
    { class: 'card' },
    el('h3', {}, side === 'vulnerable' ? 'With the bugs' : 'With the fixes'),
    el('table', {}, el('thead', {}, el('tr', {}, el('th', {}, 'Probe'), el('th', {}, 'Result'), el('th', {}, 'Why'))), el('tbody', {}, rows)),
    el(
      'details',
      {},
      el('summary', {}, 'What happened to each function'),
      el('table', {}, el('thead', {}, el('tr', {}, el('th', {}, 'Function'), el('th', {}, 'Normal call'), el('th', {}, 'No authorisation'), el('th', {}, 'Minus one'))), el('tbody', {}, functions)),
    ),
  );
};

const renderSurvey = (survey) => {
  const target = slot('survey');
  if (!survey) {
    target.append(el('p', { class: 'note' }, 'The survey results are not published yet.'));
    return;
  }
  target.append(el('p', {}, survey.intro));
  for (const table of survey.tables) {
    target.append(
      el('h3', {}, table.title),
      el(
        'table',
        {},
        el('thead', {}, el('tr', {}, ...table.columns.map((column) => el('th', {}, column)))),
        el('tbody', {}, table.rows.map((row) => el('tr', {}, ...row.map((cell, index) => el('td', index === 0 ? {} : { class: 'number' }, typeof cell === 'number' ? number(cell) : cell))))),
      ),
    );
  }
};

const [probes, vulnerable, fixed, survey] = await Promise.all(['probes', 'control-vulnerable', 'control-fixed', 'survey'].map((name) => load(`data/${name}.json`)));
if (probes) renderProbes(probes);
if (vulnerable && fixed) slot('controls').append(renderControl('vulnerable', vulnerable), renderControl('fixed', fixed));
renderSurvey(survey);
