// Accueil : modèles et documents récents.
import { get, post } from './api.js';
import { LOCALE, tr } from './lang.js';
import { adopt, pageSize, uid } from './model.js';
import { thumbnail } from './render.js';
import { TEMPLATES, build } from './templates.js';
import { h, icon, iconButton, menu, toast } from './ui.js';

const when = (t) => {
  const d = new Date(t), days = Math.round((new Date().setHours(0, 0, 0, 0) - new Date(t).setHours(0, 0, 0, 0)) / 864e5);
  if (days === 0) return d.toLocaleTimeString(LOCALE, { hour: '2-digit', minute: '2-digit' });
  if (days === 1) return tr('Hier');
  return d.toLocaleDateString(LOCALE, { day: 'numeric', month: 'short', year: d.getFullYear() === new Date().getFullYear() ? undefined : 'numeric' });
};

/** Vignette aux proportions du papier ; un long rouleau est coupé. */
function sheet(doc, content) {
  const s = pageSize(doc, doc.pages[0]), long = Math.min(s.h, s.w * 1.417), k = Math.min((s.w > s.h ? 168 : 132) / s.w, 187 / long);
  return h('span.thumb', { style: { width: `${Math.round(s.w * k)}px`, height: `${Math.round(long * k)}px` } }, content ?? thumbnail(doc, doc.pages[0], Math.round(s.w * k)));
}

export async function home(root, { open }) {
  const recents = h('div.cards');
  const recentSection = h('section', { hidden: true }, h('h2', {}, tr('Récents')), recents);
  root.replaceChildren(h('main.home', {},
    h('section', {}, h('h2', {}, tr('Nouveau')), h('div.cards', {}, TEMPLATES.map((t, i) => {
      return h('button.card', { type: 'button', onClick: () => open(build(t), true) },
        sheet(build(t), i === 0 ? icon('plus') : null),
        h('span.name', {}, t.name));
    }))),
    recentSection));

  let docs = (await get('/api/docs').catch(() => [])).map(adopt);
  const show = () => {
    docs.sort((a, b) => b.updated - a.updated);
    recentSection.hidden = !docs.length;
    recents.replaceChildren(...docs.map(card));
  };
  const remove = async (doc) => {
    await post(`/api/doc/${doc.id}/delete`);
    docs = docs.filter((d) => d !== doc);
    show();
    toast(tr('« {name} » supprimé', { name: doc.name }), [tr('Annuler'), async () => {
      await post(`/api/doc/${doc.id}`, JSON.stringify(doc));
      docs.push(doc);
      show();
    }]);
  };
  const duplicate = async (doc) => {
    const copy = { ...structuredClone(doc), id: uid() + uid(), name: tr('{name} copie', { name: doc.name }), updated: Date.now() };
    await post(`/api/doc/${copy.id}`, JSON.stringify(copy));
    docs.push(copy);
    show();
  };
  const card = (doc) => {
    const actions = [[tr('Dupliquer'), () => duplicate(doc), { icon: 'copy' }], [tr('Supprimer'), () => remove(doc), { icon: 'trash', danger: true }]];
    const more = iconButton('more', tr('Actions pour {name}', { name: doc.name }), () => menu(more, actions));
    return h('div.card', { onContextmenu: (e) => { e.preventDefault(); menu(null, actions, { at: { x: e.clientX, y: e.clientY } }); } },
      h('button.open', { type: 'button', 'aria-label': doc.name, onClick: () => open(doc) },
        sheet(doc)),
      h('span.name', {}, doc.name), h('span.date', {}, when(doc.updated)), more);
  };
  show();
}
