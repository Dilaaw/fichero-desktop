// Point d'entrée : navigation, fichiers, commandes de la barre de menus.
import { explain, get, ipc, loadPrefs, post, prefsSaved, printer, setPref } from './api.js';
import { openEditor, upload } from './editor.js';
import { home } from './home.js';
import { LOCALE, tr } from './lang.js';
import { adopt, newDoc } from './model.js';
import { standard } from './paper.js';
import { shortcut } from './platform.js';
import { exportPdf, exportPng, finished, openPrint } from './print.js';
import { chip, remember } from './printer.js';
import { closeSettings, openSettings } from './settings.js';
import { blank } from './templates.js';
import { closePopover, h, icon, iconButton, toast } from './ui.js';

const app = document.getElementById('app');
const status = chip();
let editor = null;

async function goHome() {
  await editor?.close();
  editor = null;
  closePopover();
  document.title = 'Fichero';
  const body = h('div.scroll');
  app.replaceChildren(h('div.start', {},
    h('header.bar', {}, h('div.brand', { role: 'img', 'aria-label': 'Fichero' }, icon('logo'), 'FICHERO'), h('div.spacer'), status, iconButton('gear', tr('Réglages'), settings), h('button.primary', { type: 'button', onClick: openFiles }, tr('Ouvrir…'))), body));
  await home(body, { open });
}

function open(doc, fresh = false) {
  closePopover();
  editor = openEditor(app, doc, { chip: status, onHome: goHome, onPrint: () => openPrint(doc, editor.page, editor.store.at) });
  if (fresh) editor.store.touch();
  return editor;
}

/** Change la langue : la page est relue, puis on se retrouve au même endroit. */
async function speak(lang) {
  setPref('lang', lang);
  await editor?.flush();
  await prefsSaved();
  if ((await (await fetch('/')).text()).includes(`lang="${LOCALE}"`)) return;
  ipc('lang');
  location.replace(`/?settings=${editor?.store.doc.id ?? ''}`);
}
const settings = () => openSettings({ speak });

async function receive(items, print = false) {
  const good = items.filter((i) => !i.error);
  if (!good.length) { if (items.length) toast(explain(items[0].error)); return; }
  closeSettings();
  await editor?.close();
  open(newDoc({ name: good[0].name, ...standard() }), true);
  await editor.add(items);
  if (print) openPrint(editor.store.doc);
}

const openFiles = async () => receive(await post('/api/pick').catch((e) => [{ error: e.message }]));
const exported = (p) => p.then((r) => r.saved && toast(tr('Exporté')), (e) => toast(explain(e)));

let last = ['', 0];
/** Un raccourci peut arriver à la fois du menu et du clavier : le doublon est ignoré. */
function command(name) {
  const now = performance.now();
  if (last[0] === name && now - last[1] < 40) return;
  last = [name, now];
  // Dans un champ du panneau, annuler et tout sélectionner concernent ce champ.
  const native = { undo: 'undo', redo: 'redo', all: 'selectAll' }[name], field = document.activeElement;
  if (native && /^(INPUT|TEXTAREA)$/.test(field?.tagName) && !field.classList.contains('typing')) return document.execCommand(native);
  if (document.querySelector('.modal')) return;
  if (name === 'new') return Promise.resolve(editor?.close()).then(() => open(blank(), true));
  if (name === 'settings') return settings();
  if (name === 'home') return editor && goHome();
  if (name === 'open' && !editor) return openFiles();
  if (!editor) return;
  if (name === 'export-pdf') return exported(exportPdf(editor.store.doc));
  if (name === 'export-png') return exported(exportPng(editor.store.doc, editor.page, editor.store.at));
  editor.command(name);
}

const KEYS = { n: 'new', o: 'open', p: 'print', z: 'undo', y: 'redo', d: 'duplicate', e: 'export-pdf', a: 'all', ',': 'settings', '=': 'zoom-in', '+': 'zoom-in', '-': 'zoom-out', 0: 'zoom-fit' };
const SHIFTED = { z: 'redo', o: 'home', e: 'export-png' };
document.addEventListener('keydown', (e) => {
  if (!shortcut(e)) return;
  const name = (e.shiftKey ? SHIFTED : KEYS)[e.key.toLowerCase()];
  if (!name) return;
  e.preventDefault();
  command(name);
});

/* Déplacement de la fenêtre par sa barre supérieure. */
document.addEventListener('mousedown', (e) => {
  if (e.button === 0 && e.target.closest('.bar') && !e.target.closest('button, input')) ipc(e.detail === 2 ? 'zoom' : 'drag');
});

/* Dépôt de fichiers. */
let depth = 0;
const veil = h('div.veil', {}, icon('plus'));
const hasFiles = (e) => [...(e.dataTransfer?.types ?? [])].includes('Files');
addEventListener('dragenter', (e) => { if (hasFiles(e) && ++depth === 1) document.body.append(veil); });
addEventListener('dragleave', (e) => { if (hasFiles(e) && --depth <= 0) { depth = 0; veil.remove(); } });
addEventListener('dragover', (e) => e.preventDefault());
addEventListener('drop', async (e) => {
  e.preventDefault();
  depth = 0;
  veil.remove();
  const files = [...e.dataTransfer.files];
  if (!files.length || document.querySelector('.modal')) return;
  const at = { clientX: e.clientX, clientY: e.clientY, target: document.elementFromPoint(e.clientX, e.clientY) };
  const items = await upload(files, editor?.store.doc);
  if (editor) editor.drop(at, items); else receive(items);
});

window.fichero = {
  command,
  finished,
  state: (s) => { printer.value = s; },
  opened: receive,
  focus: () => printer.value.link === 'ready' && !printer.value.job && post('/api/printer/refresh'),
  flush: async () => { await editor?.flush(); await prefsSaved(); ipc('bye'); },
};

await loadPrefs();
printer.on(remember);
const s = await get('/api/state').catch(() => null);
if (s) printer.value = s;
const back = new URLSearchParams(location.search).get('settings');
const doc = back && (await get('/api/docs').catch(() => [])).find((d) => d.id === back);
if (doc) open(adopt(doc)); else await goHome();
if (back !== null) settings();
ipc('ready');
