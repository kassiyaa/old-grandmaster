const { invoke, convertFileSrc } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const appWindow = window.__TAURI__.window.getCurrentWindow();
const $ = (id) => document.getElementById(id);

let running = false;
let clips = [];
let folder = null; // kullanıcının seçtiği klasör
let scanDir = null; // son taramanın klipleri
let open = -1;
let lastWarning = 0;
let stamp = 0; // her taramada değişir: yeniden kesilen aynı adlı dosya önbellekten gelmesin
const source = (path) => `${convertFileSrc(path)}?${stamp}`;

const clock = (seconds) => {
  const s = Math.max(0, Math.floor(seconds));
  return [s / 3600, (s / 60) % 60, s % 60].map((v) => String(Math.floor(v)).padStart(2, '0')).join(':');
};

function toast(message) {
  const el = $('toast');
  el.textContent = message;
  el.classList.add('show');
  clearTimeout(toast.timer);
  toast.timer = setTimeout(() => el.classList.remove('show'), 4500);
}

const RING = 2 * Math.PI * 33;

function setProgress(ratio) {
  const prog = $('prog');
  prog.style.strokeDasharray = `${RING * ratio} ${RING}`;
  prog.style.opacity = ratio > 0 ? 1 : 0;
}

/* şok halkası + kıvılcımlar */
function burst() {
  const go = $('go');
  go.classList.remove('burst');
  void go.offsetWidth;
  go.classList.add('burst');
}

for (let i = 0; i < 16; i++) {
  const a = i * 0.3927 + 0.2;
  const far = i % 2 ? 44 : 38;
  const line = document.createElementNS('http://www.w3.org/2000/svg', 'line');
  line.setAttribute('x1', Math.cos(a) * 36);
  line.setAttribute('y1', Math.sin(a) * 36);
  line.setAttribute('x2', Math.cos(a) * far);
  line.setAttribute('y2', Math.sin(a) * far);
  $('sparks').appendChild(line);
}

function setRunning(value) {
  running = value;
  const go = $('go');
  go.classList.toggle('running', value);
  go.disabled = false;
  go.setAttribute('aria-label', value ? 'Durdur' : 'Tara');
  if (!value) setProgress(0);
  $('link').disabled = value;
  document.querySelectorAll('.num button, .num input').forEach((el) => (el.disabled = value));
}

/* ---------- klasör ---------- */
function setFolder(path) {
  folder = path;
  $('folder').title = path ?? 'Klip klasörünü seç';
  $('folder-open').title = path ?? '';
  $('folder-open').disabled = !path;
}

async function pickFolder() {
  try {
    const path = await invoke('pick_folder');
    if (!path) return false;
    setFolder(path);
    scanDir = null;
    $('first').classList.add('hidden');
    return true;
  } catch (error) {
    toast(error);
    return false;
  }
}

$('folder').addEventListener('click', pickFolder);
$('first-pick').addEventListener('click', pickFolder);
$('first-close').addEventListener('click', () => $('first').classList.add('hidden'));
$('folder-open').addEventListener('click', () => invoke('reveal', { path: scanDir ?? folder }).catch(toast));

invoke('get_folder').then((path) => {
  setFolder(path);
  // İlk açılışta klipler nereye inecek diye sor.
  if (!path) $('first').classList.remove('hidden');
});

/* ---------- saniye ayarları ---------- */
function setSeconds(key, value) {
  const input = $(key);
  const n = Math.round(Number(value));
  const clean = Number.isFinite(n) && String(value) !== '' ? Math.min(+input.max, Math.max(+input.min, n)) : 7;
  input.value = clean;
  localStorage.setItem(key, clean);
}
for (const key of ['before', 'after']) {
  setSeconds(key, localStorage.getItem(key) ?? 7);
  $(key).addEventListener('change', () => setSeconds(key, $(key).value));
}
document.querySelectorAll('[data-step]').forEach((button) => {
  button.addEventListener('click', () => setSeconds(button.dataset.key, +$(button.dataset.key).value + +button.dataset.step));
});

/* ---------- klip kartları ---------- */
function card(clip) {
  const el = document.createElement('button');
  el.type = 'button';
  el.className = 'card';
  el.dataset.index = clip.index;
  el.innerHTML = '<span class="pic"><img alt=""><span class="shade"></span><span class="sweep"></span><span class="flash"></span></span>'
    + '<i class="c a"></i><i class="c b"></i><span class="lv"></span><em></em><span class="ply"></span>';
  el.querySelector('img').src = source(clip.thumb);
  el.querySelector('.lv').textContent = clip.index;
  el.querySelector('em').textContent = clock(clip.at);
  el.addEventListener('click', () => play(clips.findIndex((c) => c.index === clip.index)));
  return el;
}

function addClip(clip) {
  const playing = open >= 0 ? clips[open].index : null;
  clips.push(clip);
  clips.sort((a, b) => a.index - b.index);
  if (playing !== null) open = clips.findIndex((c) => c.index === playing);
  const next = [...$('grid').children].find((el) => +el.dataset.index > clip.index);
  $('grid').insertBefore(card(clip), next ?? null);
  $('empty').classList.add('hidden');
}

/* ---------- oynatıcı ---------- */
function play(i) {
  if (i < 0 || i >= clips.length) return;
  open = i;
  const clip = clips[i];
  $('player').classList.remove('hidden');
  $('player-title').textContent = [clip.index, clock(clip.at), clip.kda].filter(Boolean).join('  ·  ');
  $('video').src = source(clip.video);
  $('prev').disabled = i === 0;
  $('next').disabled = i === clips.length - 1;
}

function closePlayer() {
  open = -1;
  $('video').pause();
  $('video').removeAttribute('src');
  $('video').load();
  $('player').classList.add('hidden');
}

document.querySelectorAll('[data-close]').forEach((el) => el.addEventListener('click', closePlayer));
$('player').addEventListener('click', (e) => e.target === $('player') && closePlayer());
$('prev').addEventListener('click', () => play(open - 1));
$('next').addEventListener('click', () => play(open + 1));
$('show').addEventListener('click', () => invoke('reveal', { path: clips[open].video }).catch(toast));
const showHelp = (show) => $('help').classList.toggle('hidden', !show);
$('help-open').addEventListener('click', () => showHelp(true));
$('help-close').addEventListener('click', () => showHelp(false));
$('help').addEventListener('click', (e) => e.target === $('help') && showHelp(false));
document.addEventListener('keydown', (e) => {
  if (e.key !== 'Escape') return;
  showHelp(false);
  if (open >= 0) closePlayer();
});

$('win-min').addEventListener('click', () => appWindow.minimize());
$('win-max').addEventListener('click', () => appWindow.toggleMaximize());
$('win-close').addEventListener('click', () => appWindow.close());

/* ---------- ilk açılış: eksik araçlar ---------- */
let ready = false;
let installing = false;

async function prepare() {
  if (installing) return;
  installing = true;
  $('go').disabled = true;
  let shown = false;
  const stopListening = await listen('setup', ({ payload: [name, percent] }) => {
    shown = true;
    $('meter').classList.add('on');
    for (const id of ['head', 'flare']) $(id).style.left = `${percent}%`;
    $('fill').style.width = `${percent}%`;
    $('time').textContent = `${name} indiriliyor`;
    $('percent').textContent = `%${percent}`;
  });
  try {
    await invoke('prepare');
    ready = true;
  } catch (error) {
    toast(error);
  }
  stopListening();
  if (shown) {
    $('meter').classList.remove('on');
    $('time').textContent = '';
    $('percent').textContent = '';
    $('fill').style.width = '0';
    if (ready) toast('Hazır');
  }
  $('go').disabled = false;
  installing = false;
}
prepare();

/* ---------- tarama ---------- */
$('form').addEventListener('submit', async (e) => {
  e.preventDefault();
  if (running) {
    $('go').disabled = true;
    await invoke('stop');
    return;
  }
  if (!ready) return prepare(); // indirme yarım kaldıysa yeniden dene
  const link = $('link').value.trim();
  if (!link) return $('link').focus();
  if (!folder && !(await pickFolder())) return;

  closePlayer();
  stamp = Date.now();
  clips = [];
  scanDir = null;
  $('grid').replaceChildren();
  $('empty').classList.remove('hidden');
  $('time').textContent = '';
  $('percent').textContent = '';
  $('fill').style.width = '0';
  for (const id of ['head', 'flare']) $(id).style.left = '0';
  setRunning(true);
  burst();
  $('meter').classList.add('on');
  try {
    await invoke('start', { link, before: +$('before').value, after: +$('after').value });
  } catch (error) {
    setRunning(false);
    $('meter').classList.remove('on');
    toast(error);
  }
});

listen('info', ({ payload }) => {
  scanDir = payload.dir;
  $('time').textContent = `00:00:00 / ${clock(payload.duration)}`;
});
listen('progress', ({ payload }) => {
  const ratio = payload.total ? Math.min(1, payload.done / payload.total) : 0;
  $('fill').style.width = `${ratio * 100}%`;
  $('head').style.left = `${ratio * 100}%`;
  $('flare').style.left = `${ratio * 100}%`;
  if (running) setProgress(ratio);
  $('time').textContent = `${clock(payload.done)} / ${clock(payload.total)}`;
  $('percent').textContent = `%${Math.floor(ratio * 100)}`;
});
listen('clip', ({ payload }) => addClip(payload));
listen('warning', ({ payload }) => {
  if (Date.now() - lastWarning < 4000) return;
  lastWarning = Date.now();
  toast(payload);
});
listen('finished', ({ payload: [deaths, stopped] }) => {
  setRunning(false);
  if (!stopped) burst();
  if (!deaths && !stopped) toast('Ölüm bulunamadı');
});
listen('failed', ({ payload }) => {
  setRunning(false);
  $('meter').classList.remove('on');
  toast(payload);
});

/* ---------- süzülen ışık tozları ---------- */
(() => {
  if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
  const canvas = $('dust');
  const ctx = canvas.getContext('2d');
  // parıltı bir kez çizilir, her karede kopyalanır (tarama sırasında işlemciyi yormasın)
  const sprite = document.createElement('canvas');
  sprite.width = sprite.height = 24;
  const sctx = sprite.getContext('2d');
  const glow = sctx.createRadialGradient(12, 12, 0, 12, 12, 12);
  glow.addColorStop(0, 'rgba(255,255,255,1)');
  glow.addColorStop(0.18, 'rgba(255,255,255,.75)');
  glow.addColorStop(1, 'rgba(255,255,255,0)');
  sctx.fillStyle = glow;
  sctx.fillRect(0, 0, 24, 24);

  const motes = Array.from({ length: 90 }, () => ({ x: Math.random(), y: Math.random(), size: Math.random() * 8 + 4, v: Math.random() * 22 + 8, p: Math.random() * 6.28 }));
  let last = 0;
  const draw = (now) => {
    requestAnimationFrame(draw);
    if (now - last < 33) return;
    last = now;
    const t = now / 1000;
    const w = canvas.clientWidth;
    const h = canvas.clientHeight;
    if (canvas.width !== w || canvas.height !== h) Object.assign(canvas, { width: w, height: h });
    ctx.clearRect(0, 0, w, h);
    for (const m of motes) {
      const y = (((m.y * h - m.v * t) % h) + h) % h;
      const x = m.x * w + Math.sin(t * 0.9 + m.p) * 7;
      ctx.globalAlpha = 0.18 + 0.4 * (0.5 + 0.5 * Math.sin(t * 2.3 + m.p));
      ctx.drawImage(sprite, x - m.size / 2, y - m.size / 2, m.size, m.size);
    }
  };
  requestAnimationFrame(draw);
})();
