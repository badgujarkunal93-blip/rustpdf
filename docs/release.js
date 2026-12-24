const repo = 'badgujarkunal93-blip/rustpdf';
const api = 'https://api.github.com/repos/' + repo;
const latest = 'https://github.com/' + repo + '/releases/latest';
const formats = {
  installer: ['Windows installer', /^RustPDF-[\d.]+-Setup-x64\.exe$/i],
  portable: ['Portable ZIP', /^RustPDF-windows-x64-portable\.zip$/i],
  standalone: ['Standalone EXE', /^RustPDF-[\d.]+-Standalone-x64\.exe$/i],
  checksums: ['Checksums', /^SHA256SUMS\.txt$/i]
};
async function github(path) {
  const response = await fetch(api + path, {cache:'no-cache', signal:AbortSignal.timeout(8000)});
  if (!response.ok) throw new Error('GitHub unavailable');
  return response.json();
}
let lastCount = 0;
async function stars() {
  if (document.hidden || Date.now() - lastCount < 15000) return;
  lastCount = Date.now();
  try {
    const {stargazers_count: count} = await github('');
    if (Number.isInteger(count)) {
      document.querySelectorAll('[data-stars]').forEach(el => {
        el.textContent = count.toLocaleString();
        el.parentElement.setAttribute('aria-label', 'Star RustPDF on GitHub, ' + count + ' stars');
      });
    }
  } catch { /* Keep the repository link usable when offline or rate limited. */ }
}
stars();
setInterval(stars, 120000);
document.addEventListener('visibilitychange', stars);

const dialog = document.querySelector('#support');
const proceed = document.querySelector('#continue');
const star = document.querySelector('#give-star');
const links = document.querySelectorAll('[data-kind]');
let lookup;
let checked = 0;
function refresh() {
  if (lookup && Date.now() - checked < 60000) return lookup;
  checked = Date.now();
  lookup = github('/releases/latest').catch(() => null).then(release => {
    document.querySelector('#version').textContent = release?.tag_name || 'Latest release';
    for (const link of links) {
      const kind = link.dataset.kind;
      const file = release?.assets.find(a => a.state === 'uploaded' && formats[kind][1].test(a.name));
      link.href = file?.browser_download_url || latest;
      const size = link.querySelector('small');
      if (size) size.textContent = file ? (file.size / 1e6).toFixed(2) + ' MB ↓' : 'View latest release ↗';
      link.hidden = Boolean(release && !file && !['installer','portable'].includes(kind));
    }
  });
  return lookup;
}
refresh();
for (const link of links) {
  if (link.dataset.kind === 'checksums') continue;
  link.addEventListener('click', async event => {
    if (!dialog.showModal || event.ctrlKey || event.metaKey || event.shiftKey) return;
    event.preventDefault();
    document.querySelector('#choice').textContent = formats[link.dataset.kind][0];
    star.hidden = false;
    proceed.removeAttribute('href');
    proceed.textContent = 'Checking latest release…';
    dialog.showModal();
    await refresh();
    if (!dialog.open) return;
    proceed.href = link.href;
    updateAction();
  });
}
function updateAction() {
  if (!proceed.href) return;
  proceed.textContent = proceed.href === latest ? 'View latest GitHub release ↗' :
    star.hidden ? 'Download now ↓' : 'Skip and download ↓';
}
star.addEventListener('click', () => {
  star.hidden = true;
  updateAction();
  proceed.focus();
});
proceed.addEventListener('click', () => dialog.close());
