const repo = 'badgujarkunal93-blip/rustpdf';
const api = 'https://api.github.com/repos/' + repo;
const latest = 'https://github.com/' + repo + '/releases/latest';
const formats = {
  installer: ['Windows installer', /^RustPDF-[\d.]+-Setup-x64\.exe$/i],
  portable: ['Portable ZIP', /^RustPDF-windows-x64-portable\.zip$/i],
  standalone: ['Standalone EXE', /^RustPDF-[\d.]+-Standalone-x64\.exe$/i],
  linux: ['Linux archive', /^RustPDF-linux-x64\.tar\.gz$/i],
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
const links = document.querySelectorAll('[data-kind]');
const setup = document.querySelector('#linux-setup');
function showSetup() {
  if (location.hash === '#linux-setup') setup.open = true;
}
showSetup();
window.addEventListener('hashchange', showSetup);
document.querySelector('a[href="#linux-setup"]').addEventListener('click', () => { setup.open = true; });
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
      link.href = file?.browser_download_url || (kind === 'linux' ? latest + '/download/RustPDF-linux-x64.tar.gz' : latest);
      const size = link.querySelector('small');
      if (size) size.textContent = file ? (file.size / 1e6).toFixed(2) + ' MB ↓' : 'View latest release ↗';
      if (!release && kind === 'linux' && size) size.textContent = 'Download ↓';
      link.hidden = Boolean(release && !file && !['installer','portable'].includes(kind));
    }
  });
  return lookup;
}
refresh();
let pending;
let timer;

function updateCountdown() {
  if (!pending || !dialog.open) return;
  const seconds = Math.ceil((pending.deadline - Date.now()) / 1000);
  if (seconds > 0) {
    proceed.textContent = 'Download available in ' + seconds + 's';
  } else if (!pending.url) {
    proceed.textContent = 'Checking latest release…';
  } else {
    clearInterval(timer);
    proceed.href = pending.url;
    proceed.removeAttribute('aria-disabled');
    proceed.textContent = pending.url === latest ? 'View latest GitHub release ↗' : 'Download now ↓';
  }
}

for (const link of links) {
  if (link.dataset.kind === 'checksums') continue;
  link.addEventListener('click', async event => {
    if (!dialog.showModal) return;
    event.preventDefault();
    if (link.dataset.kind === "linux") setup.open = true;
    document.querySelector('#choice').textContent = formats[link.dataset.kind][0];
    const request = {deadline: Date.now() + 10000};
    pending = request;
    proceed.removeAttribute('href');
    proceed.setAttribute('aria-disabled', 'true');
    dialog.showModal();
    updateCountdown();
    timer = setInterval(updateCountdown, 250);
    await refresh();
    if (pending !== request) return;
    request.url = link.href;
    updateCountdown();
  });
}
document.addEventListener('visibilitychange', updateCountdown);
dialog.addEventListener('close', () => {
  clearInterval(timer);
  pending = null;
});
proceed.addEventListener('click', event => {
  if (!proceed.href) event.preventDefault();
  else dialog.close();
});
