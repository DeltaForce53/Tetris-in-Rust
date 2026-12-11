// Interface web : la logique du jeu vit dans tetris.wasm (Rust, voir web/src/lib.rs).
// Ce fichier transmet les entrées, dessine l'état renvoyé et parle au classement.
'use strict';

const W = 10, H = 22, HIDDEN = 2, VISIBLE = H - HIDDEN;

// Indices du tampon d'état — à garder en phase avec web/src/lib.rs.
const S = {
  STATE: 0, SCORE: 1, BEST: 2, LEVEL: 3, LINES: 4, HOLD: 5, CAN_HOLD: 6,
  NEXT: 7, CURRENT: 12, CELLS: 13, GHOST: 21, CLEAR_MS: 29, CLEAR_ROWS: 30,
  MSG_LEN: 31, BOARD: 32, MSG: 32 + W * H,
};
const ACTION = { left: 0, right: 1, soft: 2, hard: 3, cw: 4, ccw: 5, hold: 6, pause: 7, restart: 8 };
const PLAYING = 0, PAUSED = 1, GAME_OVER = 2;

// Répétition automatique des touches maintenues (ms) et seuils des gestes tactiles.
const DAS = 150, ARR = 35, SOFT_REPEAT = 40;
const TAP_MAX_DIST = 14, TAP_MAX_MS = 280;
const FLICK_WINDOW_MS = 100, FLICK_MIN_VY = 0.55, SWIPE_UP_MIN = 48;
const MAX_CELL = 40, MIN_CELL = 8;
const BEST_KEY = 'tetris-rs-best', PROFILE_KEY = 'tetris-rs-profile', PENDING_KEY = 'tetris-rs-pending';

// Couleurs par type de pièce (I, J, L, O, S, T, Z), indexées par code - 1.
const PALETTE = ['#22d3ee', '#4f7cff', '#fb923c', '#facc15', '#4ade80', '#c084fc', '#f87171'].map((hex) => {
  const n = parseInt(hex.slice(1), 16);
  const rgb = [n >> 16, (n >> 8) & 255, n & 255];
  const mix = (target, t) => `rgb(${rgb.map((v) => Math.round(v + (target - v) * t)).join(',')})`;
  return { base: hex, light: mix(255, 0.35), dark: mix(0, 0.35), rgb: rgb.join(',') };
});

const $ = (id) => document.getElementById(id);
const boardCanvas = $('board'), holdCanvas = $('hold'), nextCanvas = $('next');
const stage = $('stage'), dialog = $('scores');
const compact = matchMedia('(pointer: coarse), (max-width: 720px)');
// Même condition que la mise en page « paysage » de index.html.
const sideways = matchMedia('(pointer: coarse) and (orientation: landscape), '
  + '(max-width: 720px) and (orientation: landscape) and (max-height: 560px)');

let wasm, shapes = [], cell = 30, preview = 22, dpr = 1;
let lastMessage = '', lastState = -1, savedBest = 0;
const held = { dir: null, dirTime: 0, soft: false, softTime: 0 };

// ---------- Stockage local ----------

function load(key) {
  try { return JSON.parse(localStorage.getItem(key)); } catch { return null; }
}
function store(key, value) {
  try {
    if (value == null) localStorage.removeItem(key);
    else localStorage.setItem(key, JSON.stringify(value));
  } catch { /* stockage indisponible */ }
}

// Pseudo réservé ({ name, token }) et meilleur score pas encore publié.
let profile = load(PROFILE_KEY);
let pending = load(PENDING_KEY);

function snapshot() {
  const ptr = wasm.snapshot();
  return new Int32Array(wasm.memory.buffer, ptr, wasm.snapshot_len());
}

// ---------- Dessin ----------

function roundRect(ctx, x, y, w, h, r) {
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + w, y, x + w, y + h, r);
  ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r);
  ctx.arcTo(x, y, x + w, y, r);
  ctx.closePath();
}

function drawBlock(ctx, x, y, s, code, alpha = 1) {
  const c = PALETTE[code - 1];
  const pad = Math.max(1, s * 0.05), size = s - 2 * pad;
  const grad = ctx.createLinearGradient(x, y, x + s, y + s);
  grad.addColorStop(0, c.light);
  grad.addColorStop(0.5, c.base);
  grad.addColorStop(1, c.dark);
  ctx.globalAlpha = alpha;
  ctx.fillStyle = grad;
  roundRect(ctx, x + pad, y + pad, size, size, s * 0.2);
  ctx.fill();
  ctx.fillStyle = 'rgba(255,255,255,.22)';
  roundRect(ctx, x + pad + size * 0.14, y + pad + size * 0.1, size * 0.72, size * 0.16, size * 0.08);
  ctx.fill();
  ctx.globalAlpha = 1;
}

function drawGhost(ctx, x, y, s, code) {
  const c = PALETTE[code - 1];
  const pad = Math.max(1.5, s * 0.08);
  ctx.fillStyle = `rgba(${c.rgb},.10)`;
  ctx.strokeStyle = `rgba(${c.rgb},.55)`;
  ctx.lineWidth = Math.max(1, s * 0.05);
  roundRect(ctx, x + pad, y + pad, s - 2 * pad, s - 2 * pad, s * 0.2);
  ctx.fill();
  ctx.stroke();
}

function drawBoard(s) {
  const ctx = boardCanvas.getContext('2d');
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, W * cell, VISIBLE * cell);

  // Grille discrète.
  ctx.strokeStyle = 'rgba(255,255,255,.035)';
  ctx.lineWidth = 1;
  ctx.beginPath();
  for (let x = 1; x < W; x++) { ctx.moveTo(x * cell + 0.5, 0); ctx.lineTo(x * cell + 0.5, VISIBLE * cell); }
  for (let y = 1; y < VISIBLE; y++) { ctx.moveTo(0, y * cell + 0.5); ctx.lineTo(W * cell, y * cell + 0.5); }
  ctx.stroke();

  const over = s[S.STATE] === GAME_OVER;
  const clearRows = s[S.CLEAR_ROWS];

  for (let y = HIDDEN; y < H; y++) {
    if (clearRows & (1 << y)) continue;
    for (let x = 0; x < W; x++) {
      const code = s[S.BOARD + y * W + x];
      if (code) drawBlock(ctx, x * cell, (y - HIDDEN) * cell, cell, code, over ? 0.3 : 1);
    }
  }

  const current = s[S.CURRENT];
  if (current) {
    for (const [offset, ghost] of [[S.GHOST, true], [S.CELLS, false]]) {
      for (let i = 0; i < 4; i++) {
        const x = s[offset + 2 * i], y = s[offset + 2 * i + 1] - HIDDEN;
        if (y < 0) continue;
        if (ghost) drawGhost(ctx, x * cell, y * cell, cell, current);
        else drawBlock(ctx, x * cell, y * cell, cell, current);
      }
    }
  }

  // Rangées en cours d'effacement : éclair blanc qui s'estompe.
  if (clearRows) {
    const t = Math.min(1, s[S.CLEAR_MS] / 280);
    ctx.fillStyle = `rgba(255,255,255,${0.15 + 0.75 * t})`;
    for (let y = HIDDEN; y < H; y++) {
      if (clearRows & (1 << y)) {
        const shrink = (1 - t) * cell * 0.4;
        roundRect(ctx, 2, (y - HIDDEN) * cell + shrink, W * cell - 4, cell - 2 * shrink, cell * 0.2);
        ctx.fill();
      }
    }
  }
}

// Aperçus (réserve, suivants) : pièces centrées dans des cases de 4,5 × 3 cellules.
function drawPreview(canvas, codes, horizontal, alpha = 1) {
  const size = preview;
  const slotW = size * 4.5, slotH = size * 3;
  const cols = horizontal ? codes.length : 1, rows = horizontal ? 1 : codes.length;
  const width = slotW * cols, height = slotH * rows;
  if (canvas.dataset.key !== `${width}x${height}x${dpr}`) {
    canvas.dataset.key = `${width}x${height}x${dpr}`;
    canvas.style.width = `${width}px`;
    canvas.style.height = `${height}px`;
    canvas.width = Math.round(width * dpr);
    canvas.height = Math.round(height * dpr);
  }
  const ctx = canvas.getContext('2d');
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, width, height);
  codes.forEach((code, i) => {
    if (!code) return;
    const cells = shapes[code];
    const xs = cells.map((c) => c[0]), ys = cells.map((c) => c[1]);
    const minX = Math.min(...xs), minY = Math.min(...ys);
    const w = Math.max(...xs) - minX + 1, h = Math.max(...ys) - minY + 1;
    const ox = (horizontal ? i * slotW : 0) + (slotW - w * size) / 2;
    const oy = (horizontal ? 0 : i * slotH) + (slotH - h * size) / 2;
    const fade = alpha * (i === 0 ? 1 : 0.75);
    for (const [x, y] of cells) drawBlock(ctx, ox + (x - minX) * size, oy + (y - minY) * size, size, code, fade);
  });
}

function setText(el, value) {
  const text = String(value);
  if (el.textContent !== text) el.textContent = text;
}

function render() {
  const s = snapshot();
  drawBoard(s);
  drawPreview(holdCanvas, [s[S.HOLD]], true, s[S.CAN_HOLD] ? 1 : 0.35);
  $('hold-panel').classList.toggle('locked', !s[S.CAN_HOLD]);
  const nextCount = compact.matches ? 2 : 4;
  drawPreview(nextCanvas, Array.from(s.subarray(S.NEXT, S.NEXT + nextCount)), compact.matches);

  setText($('score'), s[S.SCORE]);
  setText($('best'), s[S.BEST]);
  setText($('level'), s[S.LEVEL]);
  setText($('lines'), s[S.LINES]);

  if (s[S.BEST] > savedBest) {
    savedBest = s[S.BEST];
    store(BEST_KEY, savedBest);
  }

  const message = String.fromCodePoint(...s.subarray(S.MSG, S.MSG + s[S.MSG_LEN]));
  if (message !== lastMessage) {
    lastMessage = message;
    if (message) {
      const toast = $('toast');
      toast.textContent = message;
      toast.classList.remove('show');
      void toast.offsetWidth; // relance l'animation
      toast.classList.add('show');
    }
  }

  const state = s[S.STATE];
  if (state !== lastState) {
    lastState = state;
    $('overlay').classList.toggle('show', state !== PLAYING);
    if (state === PAUSED) {
      setText($('overlay-title'), 'Pause');
      setText($('overlay-text'), 'La partie est en attente.');
      setText($('overlay-note'), '');
      setText($('overlay-button'), 'Reprendre');
      setText($('overlay-scores'), 'Classement');
    } else if (state === GAME_OVER) {
      setText($('overlay-title'), 'Partie terminée');
      setText($('overlay-text'), `Score ${s[S.SCORE]} · Record ${s[S.BEST]}`);
      setText($('overlay-button'), 'Rejouer');
      onGameOver({ score: s[S.SCORE], lines: s[S.LINES], level: s[S.LEVEL] });
    }
  }
}

// ---------- Mise en page ----------

// La grille CSS décide de la place laissée au plateau ; on la mesure et on en
// déduit la plus grande taille de case entière qui tient.
function resize() {
  dpr = window.devicePixelRatio || 1;
  const fit = Math.floor(Math.min(stage.clientWidth / W, stage.clientHeight / VISIBLE));
  cell = Math.max(MIN_CELL, Math.min(MAX_CELL, fit));
  // Aperçus : en portrait, réserve, scores et suivants partagent la largeur de
  // l'écran, donc leur taille en dépend aussi.
  if (!compact.matches) preview = 22;
  else {
    const byWidth = sideways.matches ? Infinity : Math.min(window.innerWidth, 560) / 32;
    preview = Math.round(Math.max(9, Math.min(20, cell * 0.6, byWidth)));
  }
  boardCanvas.style.width = `${W * cell}px`;
  boardCanvas.style.height = `${VISIBLE * cell}px`;
  boardCanvas.width = Math.round(W * cell * dpr);
  boardCanvas.height = Math.round(VISIBLE * cell * dpr);
  if (wasm) render();
}

// ---------- Classement ----------

async function api(path, body) {
  const options = body
    ? { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) }
    : { cache: 'no-store' };
  let response;
  try {
    response = await fetch(path, options);
  } catch {
    throw Object.assign(new Error('Connexion impossible.'), { status: 0 });
  }
  const data = await response.json().catch(() => null);
  if (!response.ok) {
    throw Object.assign(new Error((data && data.error) || `Erreur ${response.status}`), { status: response.status });
  }
  return data;
}

const ordinal = (n) => (n === 1 ? '1er' : `${n}e`);

// Publie le meilleur score en attente. Renvoie la réponse du serveur, ou null
// s'il n'y a rien à envoyer. Le score reste en attente si le réseau échoue.
async function submitPending() {
  if (!profile || !pending) return null;
  const sent = pending;
  try {
    const result = await api('api/scores', { ...profile, ...sent });
    if (pending === sent) {
      pending = null;
      store(PENDING_KEY, null);
    }
    return result;
  } catch (error) {
    if (error.status === 401) {
      // Pseudo inconnu du serveur : il faudra en choisir un de nouveau.
      profile = null;
      store(PROFILE_KEY, null);
    } else if (error.status === 400 || error.status === 422) {
      pending = null;
      store(PENDING_KEY, null);
    }
    throw error;
  }
}

async function publish() {
  const note = $('overlay-note');
  if (!pending) return;
  if (!profile) {
    setText(note, '');
    setText($('overlay-scores'), 'Publier mon score');
    return;
  }
  setText(note, 'Envoi du score…');
  try {
    const result = await submitPending();
    if (result && lastState === GAME_OVER) {
      setText(note, `${result.improved ? 'Nouveau record ! ' : ''}Tu es ${ordinal(result.rank)} au classement.`);
    }
  } catch (error) {
    if (lastState !== GAME_OVER) return;
    if (error.status === 401) setText($('overlay-scores'), 'Publier mon score');
    setText(note, error.status === 0 ? 'Hors ligne : score gardé pour plus tard.' : error.message);
  }
}

function onGameOver(result) {
  setText($('overlay-note'), '');
  setText($('overlay-scores'), 'Classement');
  if (result.score > 0 && (!pending || result.score > pending.score)) {
    pending = result;
    store(PENDING_KEY, pending);
  }
  publish();
}

function showProfile() {
  $('profile-info').hidden = !profile;
  $('profile-form').hidden = !!profile;
  if (profile) setText($('profile-name'), profile.name);
}

async function refreshScores() {
  const list = $('score-list'), status = $('score-status');
  setText(status, list.children.length ? '' : 'Chargement…');
  try {
    const data = await api('api/leaderboard');
    list.replaceChildren(...data.entries.map((entry) => {
      const li = document.createElement('li');
      if (profile && entry.name === profile.name) li.className = 'me';
      const cellOf = (className, text) => {
        const span = document.createElement('span');
        span.className = className;
        span.textContent = text;
        return span;
      };
      const score = cellOf('score', entry.score.toLocaleString('fr-FR'));
      const detail = document.createElement('small');
      detail.textContent = `niveau ${entry.level} · ${entry.lines} lignes`;
      score.append(detail);
      li.append(cellOf('rank', entry.rank), cellOf('name', entry.name), score);
      return li;
    }));
    setText(status, data.entries.length ? '' : 'Aucun score pour l’instant. À toi de jouer !');
    const mine = list.querySelector('.me');
    if (mine) mine.scrollIntoView({ block: 'nearest' });
  } catch (error) {
    list.replaceChildren();
    setText(status, error.status === 0 ? 'Classement indisponible hors ligne.' : error.message);
  }
}

function openScores() {
  if (wasm && state() === PLAYING) wasm.input(ACTION.pause);
  releaseAll();
  setText($('profile-error'), '');
  showProfile();
  if (!dialog.open) dialog.showModal();
  if (!profile) $('name-input').focus();
  refreshScores();
}

async function onProfileSubmit(event) {
  event.preventDefault();
  const button = event.target.querySelector('button');
  button.disabled = true;
  setText($('profile-error'), '');
  try {
    const registered = await api('api/register', { name: $('name-input').value });
    profile = { name: registered.name, token: registered.token };
    store(PROFILE_KEY, profile);
    showProfile();
    await publish();
    await refreshScores();
  } catch (error) {
    setText($('profile-error'), error.message);
  } finally {
    button.disabled = false;
  }
}

// ---------- Entrées ----------

function state() {
  return snapshot()[S.STATE];
}

function press(name) {
  if (name === 'pause') {
    if (state() !== GAME_OVER) wasm.input(ACTION.pause);
    return;
  }
  if (name === 'restart') {
    if (state() === GAME_OVER) wasm.input(ACTION.restart);
    return;
  }
  wasm.input(ACTION[name]);
  if (name === 'left' || name === 'right') {
    held.dir = name;
    held.dirTime = 0;
  } else if (name === 'soft') {
    held.soft = true;
    held.softTime = 0;
  }
}

function release(name) {
  if (held.dir === name) held.dir = null;
  if (name === 'soft') held.soft = false;
}

function releaseAll() {
  held.dir = null;
  held.soft = false;
}

function repeatHeld(dt) {
  if (held.dir) {
    held.dirTime += dt;
    while (held.dirTime >= DAS) {
      wasm.input(ACTION[held.dir]);
      held.dirTime -= ARR;
    }
  }
  if (held.soft) {
    held.softTime += dt;
    while (held.softTime >= SOFT_REPEAT) {
      wasm.input(ACTION.soft);
      held.softTime -= SOFT_REPEAT;
    }
  }
}

const KEYS = {
  ArrowLeft: 'left', ArrowRight: 'right', ArrowDown: 'soft', ArrowUp: 'cw',
  KeyX: 'cw', KeyZ: 'ccw', KeyW: 'ccw', Space: 'hard',
  KeyC: 'hold', ShiftLeft: 'hold', ShiftRight: 'hold',
  KeyP: 'pause', Escape: 'pause', KeyR: 'restart', Enter: 'restart',
};

function vibrate(ms) {
  if (navigator.vibrate) navigator.vibrate(ms);
}

function bindTouchGestures() {
  let gesture = null;

  const cancelGesture = () => { gesture = null; };
  window.addEventListener('blur', cancelGesture);
  document.addEventListener('visibilitychange', () => { if (document.hidden) cancelGesture(); });

  stage.addEventListener('pointerdown', (e) => {
    if (dialog.open || e.target.closest('#overlay') || state() !== PLAYING) return;
    if (e.pointerType === 'mouse' && !compact.matches) return;
    if (gesture) return;
    e.preventDefault();
    try { stage.setPointerCapture(e.pointerId); } catch {}
    const now = performance.now();
    gesture = {
      id: e.pointerId,
      startX: e.clientX,
      startY: e.clientY,
      startTime: now,
      anchorX: e.clientX,
      anchorY: e.clientY,
      maxDist: 0,
      moved: false,
      softSteps: 0,
      trail: [{ x: e.clientX, y: e.clientY, t: now }],
    };
  });

  stage.addEventListener('pointermove', (e) => {
    if (!gesture || e.pointerId !== gesture.id) return;
    if (state() !== PLAYING) { gesture = null; return; }
    e.preventDefault();

    const now = performance.now();
    gesture.trail.push({ x: e.clientX, y: e.clientY, t: now });
    while (gesture.trail.length > 2 && now - gesture.trail[1].t > 140) {
      gesture.trail.shift();
    }

    const totalDist = Math.hypot(e.clientX - gesture.startX, e.clientY - gesture.startY);
    if (totalDist > gesture.maxDist) gesture.maxDist = totalDist;

    const stepX = Math.max(22, cell * 0.92);
    const stepY = Math.max(22, cell * 0.85);
    const firstX = Math.max(14, stepX * 0.72);

    // Glisser horizontalement : déplace la pièce colonne par colonne sous le doigt.
    const dx = e.clientX - gesture.anchorX;
    const dy = e.clientY - gesture.anchorY;
    const threshX = gesture.moved ? stepX : firstX;
    if (Math.abs(dx) >= threshX && (gesture.moved || Math.abs(dx) >= Math.abs(dy) * 0.8)) {
      const dir = dx < 0 ? -1 : 1;
      wasm.input(dir < 0 ? ACTION.left : ACTION.right);
      gesture.anchorX += dir * (gesture.moved ? stepX : firstX);
      gesture.moved = true;
      while (Math.abs(e.clientX - gesture.anchorX) >= stepX) {
        const d = e.clientX < gesture.anchorX ? -1 : 1;
        wasm.input(d < 0 ? ACTION.left : ACTION.right);
        gesture.anchorX += d * stepX;
      }
      // Réinitialise l'ancre verticale pour qu'un glissement latéral ne déclenche pas de descente.
      gesture.anchorY = e.clientY;
      return;
    }

    // Glisser doucement vers le bas : descente contrôlée (après un court délai pour ne pas gêner un balayage rapide).
    if (dy >= stepY && dy > Math.abs(dx) * 1.2 && now - gesture.startTime >= 95) {
      while (e.clientY - gesture.anchorY >= stepY) {
        wasm.input(ACTION.soft);
        gesture.anchorY += stepY;
        gesture.moved = true;
        gesture.softSteps += 1;
      }
    }
  });

  stage.addEventListener('pointerup', (e) => {
    if (!gesture || e.pointerId !== gesture.id) return;
    const g = gesture;
    gesture = null;
    if (state() !== PLAYING) return;

    const now = performance.now();
    const totalDt = now - g.startTime;
    const totalDx = e.clientX - g.startX;
    const totalDy = e.clientY - g.startY;

    // Tapoter le plateau : rotation horaire.
    if (!g.moved && g.maxDist < TAP_MAX_DIST && totalDt < TAP_MAX_MS) {
      wasm.input(ACTION.cw);
      vibrate(6);
      return;
    }

    // Balayage rapide vers le bas : chute instantanée (hard drop).
    let ref = g.trail[0];
    for (let i = g.trail.length - 1; i >= 0; i--) {
      if (now - g.trail[i].t >= FLICK_WINDOW_MS) { ref = g.trail[i]; break; }
    }
    const flickDt = Math.max(1, now - ref.t);
    const flickDx = e.clientX - ref.x;
    const flickDy = e.clientY - ref.y;
    const flickVy = flickDy / flickDt;
    if (g.softSteps <= 3
        && flickDy >= Math.max(42, cell * 1.35)
        && flickDy > Math.abs(flickDx) * 1.5
        && flickVy >= FLICK_MIN_VY) {
      wasm.input(ACTION.hard);
      vibrate(14);
      return;
    }

    // Balayage rapide vers le haut : rotation anti-horaire.
    if (!g.moved
        && -totalDy >= Math.max(SWIPE_UP_MIN, cell * 1.4)
        && -totalDy > Math.abs(totalDx) * 1.6
        && totalDt < 350) {
      wasm.input(ACTION.ccw);
      vibrate(6);
    }
  });

  stage.addEventListener('pointercancel', (e) => {
    if (gesture && e.pointerId === gesture.id) gesture = null;
  });
  stage.addEventListener('contextmenu', (e) => e.preventDefault());
}

function bindInputs() {
  window.addEventListener('keydown', (e) => {
    // Le classement ouvert (ou un champ de saisie) garde le clavier pour lui.
    if (dialog.open || e.target.closest('input, textarea, button')) return;
    const name = KEYS[e.code];
    if (!name || e.ctrlKey || e.metaKey || e.altKey) return;
    e.preventDefault();
    if (!e.repeat) press(name);
  });
  window.addEventListener('keyup', (e) => {
    const name = KEYS[e.code];
    if (name) release(name);
  });
  window.addEventListener('blur', releaseAll);
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) {
      releaseAll();
      if (state() === PLAYING) wasm.input(ACTION.pause);
    }
  });

  // Case Réserve cliquable / tactile : met la pièce courante en réserve.
  const holdPanel = $('hold-panel');
  holdPanel.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    holdPanel.classList.add('down');
    holdPanel.blur();
    if (state() === PLAYING) {
      wasm.input(ACTION.hold);
      vibrate(10);
    }
  });
  const releaseHold = () => holdPanel.classList.remove('down');
  holdPanel.addEventListener('pointerup', releaseHold);
  holdPanel.addEventListener('pointercancel', releaseHold);
  holdPanel.addEventListener('pointerleave', releaseHold);
  holdPanel.addEventListener('click', (e) => {
    // Active au clavier (Entrée/Espace) sans doubler le pointerdown souris/tactile.
    if (e.detail === 0 && state() === PLAYING) wasm.input(ACTION.hold);
  });
  holdPanel.addEventListener('contextmenu', (e) => e.preventDefault());

  bindTouchGestures();

  $('toggle-pause').addEventListener('click', (e) => {
    e.currentTarget.blur();
    vibrate(8);
    press('pause');
  });

  const overlayButton = $('overlay-button');
  overlayButton.addEventListener('click', () => {
    const current = state();
    if (current === PAUSED) wasm.input(ACTION.pause);
    else if (current === GAME_OVER) wasm.input(ACTION.restart);
    overlayButton.blur(); // rend le clavier au jeu
  });
  $('overlay-scores').addEventListener('click', openScores);
  $('open-scores').addEventListener('click', (e) => {
    e.currentTarget.blur();
    openScores();
  });
  $('close-scores').addEventListener('click', () => dialog.close());
  dialog.addEventListener('click', (e) => {
    if (e.target === dialog) dialog.close(); // clic sur le fond
  });
  $('profile-form').addEventListener('submit', onProfileSubmit);

  new ResizeObserver(resize).observe(stage);
  window.addEventListener('resize', resize);
  compact.addEventListener('change', resize);
  sideways.addEventListener('change', resize);
}

// ---------- Démarrage ----------

async function main() {
  const response = await fetch('tetris.wasm');
  if (!response.ok) throw new Error(`tetris.wasm : HTTP ${response.status}`);
  const { instance } = await WebAssembly.instantiate(await response.arrayBuffer(), {});
  wasm = instance.exports;

  for (let code = 1; code <= 7; code++) {
    const packed = wasm.shape(code);
    shapes[code] = [0, 1, 2, 3].map((i) => {
      const nibble = (packed >> (4 * i)) & 15;
      return [nibble & 3, nibble >> 2];
    });
  }

  savedBest = Number(load(BEST_KEY)) || 0;
  const seed = new Uint32Array(2);
  crypto.getRandomValues(seed);
  wasm.init(seed[0], seed[1], savedBest);

  bindInputs();
  resize();

  let last = performance.now();
  const frame = (now) => {
    const dt = Math.min(100, now - last);
    last = now;
    repeatHeld(dt);
    wasm.update(dt);
    render();
    requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);

  // Un score resté en attente (partie finie hors ligne) part au démarrage.
  submitPending().catch(() => {});
}

main().catch((error) => {
  console.error(error);
  $('overlay').classList.add('show');
  $('overlay-title').textContent = 'Erreur de chargement';
  $('overlay-text').textContent = String(error.message || error);
  $('overlay-button').hidden = true;
  $('overlay-scores').hidden = true;
});

// Mode hors ligne et installation (nécessite HTTPS ou localhost).
if ('serviceWorker' in navigator) {
  window.addEventListener('load', () => navigator.serviceWorker.register('sw.js').catch(() => {}));
}
