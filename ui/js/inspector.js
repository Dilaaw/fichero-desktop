// Panneau de droite : réglages de la page ou de la sélection.
import { get, pref, setPref } from './api.js';
import { percent, tr } from './lang.js';
import { resize } from './model.js';
import { formatFields, sheetOf, sizeOf } from './paper.js';
import { paperPicker } from './papers.js';
import { FAVORITES } from './platform.js';
import { code } from './render.js';
import { cites, columns, records } from './series.js';
import { button, h, icon, iconButton, number, row, section, segmented, select, slider, toggle, toggleGroup } from './ui.js';

let families = null;

export function fontPicker(value, onChange) {
  const styled = (f) => [f, f, { fontFamily: `"${f}"` }];
  const build = () => {
    const rest = (families ?? []).filter((f) => !FAVORITES.includes(f));
    const known = FAVORITES.includes(value) || rest.includes(value) ? [] : [value];
    return select([...known, ...FAVORITES, ...rest].map(styled), value, onChange, tr('Police'));
  };
  const el = h('div.fill', {}, build());
  if (!families) get('/api/fonts').then((f) => { families = f; el.replaceChildren(build()); }, () => {});
  return el;
}

export function inspector(root, ed) {
  let live = [], held = false, stale = false;
  const custom = {}, last = {};
  let base = null, result = '';
  /** Change le papier en repartant du contenu d'origine : essayer plusieurs formats ne l'abîme pas. */
  function refit(to, group) {
    if (ed.recompose(to, group)) return;
    const { doc } = ed.store, { paper, w, h: long, landscape, pages } = doc;
    if (JSON.stringify(pages) !== result) base = structuredClone({ paper, w, h: long, landscape, pages });
    ed.store.change((d) => resize(Object.assign(d, structuredClone(base)), to), group);
    result = JSON.stringify(doc.pages);
    ed.command('zoom-fit');
  }
  root.addEventListener('pointerdown', () => { held = true; });
  addEventListener('pointerup', () => { held = false; if (stale) setTimeout(() => update(true)); });
  const typing = () => root.contains(document.activeElement) && /^(INPUT|TEXTAREA|SELECT)$/.test(document.activeElement.tagName) && document.activeElement.type !== 'range';

  /** Reconstruit le panneau, sauf pendant qu'on s'en sert. */
  function update(force = false) {
    if (!root.isConnected) return;
    if (held || (!force && typing())) { stale = true; live.forEach((f) => f()); return; }
    stale = false;
    live = [];
    const list = ed.selected();
    root.replaceChildren(...(list.length === 0 ? pagePanel() : list.length === 1 ? objectPanel(list[0]) : [arrange(list)]).filter(Boolean));
  }

  const { change } = ed;

  function pagePanel() {
    const { doc } = ed.store, wide = doc.w > doc.h && doc.paper === 'sheet';
    const kind = (v) => {
      if (v === doc.paper) return;
      last[doc.paper] = { w: doc.w, h: doc.h };
      const size = last[v] ?? sizeOf(v);
      refit(v === 'sheet' ? sheetOf(size, doc.landscape) : { paper: v, w: last[v] ? size.w : Math.min(doc.w, size.w), h: size.h, landscape: doc.landscape });
    };
    return [
      section(tr('Papier'),
        paperPicker('page', ['sheet', 'roll'], doc.paper, kind, (k) => (k === doc.paper ? doc : last[k] ?? sizeOf(k))),
        formatFields(doc.paper, { w: doc.w, h: doc.h }, (s) => refit(doc.paper === 'sheet' ? sheetOf(s, doc.landscape) : { paper: 'roll', ...s, landscape: doc.landscape }, 'paper'), custom),
        doc.w !== doc.h && row('Orientation', segmented([[false, null, 'portrait', 'Portrait'], [true, null, 'landscape', tr('Paysage')]], doc.landscape !== wide, (v) => { if (ed.recompose({ landscape: v !== wide })) return; ed.store.change((d) => { d.landscape = v !== wide; }); result = ''; ed.command('zoom-fit'); }))),
      section(tr('Fond'),
        segmented([['none', null, 'plain', tr('Uni')], ['lines', null, 'lines', tr('Lignes|fond')], ['grid', null, 'grid', tr('Carreaux')], ['dots', null, 'dots', tr('Points')]], ed.page().bg, (v) => ed.store.change(() => { ed.page().bg = v; }))),
      seriesPanel(doc.data),
    ];
  }

  /** Mots à insérer ; le champ en cours de saisie garde le curseur. */
  const chips = (list, use) => h('div.chips', { onMousedown: (e) => e.preventDefault() }, list.map(([label, token]) => h('button', { type: 'button', onClick: () => use(token) }, label)));
  const cited = (data) => data && chips(columns(data).map((c) => [c, `{${c}}`]), ed.cite);

  /** Un tableau dont chaque ligne donne un exemplaire de la page. */
  function seriesPanel(data) {
    if (!data) return section(tr('Série'), button(tr('Ouvrir un tableau…'), ed.openTable));
    return section(tr('Série'),
      h('div.file', {}, icon('table'), h('span', { title: data.name }, data.name), iconButton('open', tr('Changer de tableau'), ed.openTable), iconButton('close', tr('Retirer le tableau'), ed.closeTable)),
      chips(columns(data).map((c) => [c, c]), ed.column),
      data.rows.length > 1 && row(tr('Ligne de titres'), toggle(data.head, ed.retitleTable, tr('Ligne de titres'))));
  }

  function objectPanel(o) {
    const body = { text: textPanel, image: imagePanel, shape: shapePanel, draw: drawPanel, code: codePanel, table: tablePanel }[o.type](o);
    return [...body, arrange([o])];
  }

  const fontRow = (o) => fontPicker(o.font, (v) => { setPref('text', { ...pref('text', {}), font: v }); change((x) => { x.font = v; }); });
  const sizeField = (o) => {
    const f = number(o.size, { min: 4, max: 800, label: tr('Taille'), step: o.size >= 40 ? 4 : 1 }, (v) => change((x) => { x.size = v; }, 'size'));
    live.push(() => { const x = ed.selected()[0]; if (x?.size) f.set(x.size); });
    return f;
  };
  const alignment = (o) => segmented([['left', null, 'left', tr('Gauche')], ['center', null, 'center', tr('Centre')], ['right', null, 'right', tr('Droite')]], o.align, (v) => change((x) => { x.align = v; }));

  function textPanel(o) {
    const letter = (key, label, glyph) => {
      const b = h('button', { type: 'button', 'aria-label': label, title: label, 'aria-pressed': String(o[key]), class: `glyph ${key}` }, glyph);
      b.addEventListener('click', () => change((x) => { x[key] = !x[key]; }));
      return b;
    };
    return [
      section(tr('Texte'),
        fontRow(o),
        h('div.pair', {}, sizeField(o), h('div.segmented', {}, letter('bold', tr('Gras'), tr('G')), letter('italic', tr('Italique'), 'I'), letter('underline', tr('Souligné'), tr('S')))),
        alignment(o),
        segmented([['none', null, 'none', tr('Sans puce')], ['bullet', null, 'bullet', tr('Puces')], ['number', null, 'number', tr('Numéros')], ['check', null, 'check', tr('Cases à cocher')]], o.list, (v) => change((x) => { x.list = v; })),
        row(tr('Interligne'), slider(o.lh, { min: 0.8, max: 2.6, step: 0.05, label: tr('Interligne') }, (v) => change((x) => { x.lh = v; }, 'lh'))),
        cites(o, ed.store.doc.data) && row(tr('Sur une ligne'), toggle(o.fit, (v) => change((x) => { x.fit = v; }), tr('Sur une ligne'))),
        row(tr('Fond noir'), toggle(o.invert, (v) => change((x) => { x.invert = v; x.white = false; }), tr('Fond noir'))),
        !o.invert && row(tr('Texte blanc'), toggle(o.white, (v) => change((x) => { x.white = v; }), tr('Texte blanc')))),
      section(tr('Insérer'),
        cited(ed.store.doc.data),
        chips([['Date', '{date}'], [tr('Heure'), tr('{heure}')], [tr('N° de copie'), '{n}']], ed.cite)),
    ];
  }

  function imagePanel(o) {
    const tone = (key, label) => row(label, slider(o[key], { min: -100, max: 100, neutral: 0, label }, (v) => change((x) => { x[key] = v; }, key)));
    return [section('Image',
      segmented([['auto', 'Auto'], ['photo', 'Photo'], ['line', tr('Trait|image')]], o.mode, (v) => change((x) => { x.mode = v; })),
      tone('light', tr('Luminosité')),
      tone('contrast', tr('Contraste')),
      row(tr('Inverser'), toggle(o.invert, (v) => change((x) => { x.invert = v; }), tr('Inverser'))),
      h('button.btn', { type: 'button', onClick: ed.replaceImage }, tr('Remplacer…')))];
  }

  const strokeRow = (max = 6) => (o) => row(tr('Trait'), slider(o.stroke, { min: 0, max, step: 0.05, label: tr('Épaisseur du trait') }, (v) => change((x) => { x.stroke = v; }, 'stroke')));

  function shapePanel(o) {
    const line = o.shape === 'line' || o.shape === 'arrow';
    return [section(tr('Forme'),
      segmented([['rect', null, 'rect', 'Rectangle'], ['ellipse', null, 'ellipse', 'Ellipse'], ['line', null, 'line', tr('Ligne')], ['arrow', null, 'arrow', tr('Flèche')]], o.shape, (v) => change((x) => { x.shape = v; })),
      strokeRow()(o),
      row(tr('Pointillés'), toggle(o.dash, (v) => change((x) => { x.dash = v; }), tr('Pointillés'))),
      !line && row(tr('Remplissage'), segmented([0, 25, 50, 100].map((p) => [p, h('i', { class: `fill f${p}` }), null, p ? percent(p) : tr('Vide')]), o.fill, (v) => change((x) => { x.fill = v; }))),
      o.shape === 'rect' && row(tr('Arrondi'), slider(o.radius, { min: 0, max: 40, step: 0.5, label: tr('Arrondi') }, (v) => change((x) => { x.radius = v; }, 'radius'))))];
  }

  const drawPanel = (o) => [section(tr('Dessin'), strokeRow(5)(o))];

  function tablePanel(o) {
    return [section(tr('Tableau'),
      row(tr('Lignes'), number(o.rows, { min: 1, max: 60, label: tr('Lignes') }, (v) => change((x) => { x.h *= Math.round(v) / x.rows; x.rows = Math.round(v); }, 'rows'))),
      row(tr('Colonnes'), number(o.cols, { min: 1, max: 20, label: tr('Colonnes') }, (v) => change((x) => { x.cols = Math.round(v); }, 'cols'))),
      row(tr('En-tête'), toggle(o.head, (v) => change((x) => { x.head = v; }), tr('En-tête'))),
      strokeRow(2)(o)),
    section(tr('Texte'), fontRow(o), h('div.pair', {}, sizeField(o),
      segmented([['top', null, 'valignT', tr('En haut')], ['middle', null, 'valignM', tr('Au milieu')]], o.valign, (v) => change((x) => { x.valign = v; }))), alignment(o)),
    ed.cell() && ed.store.doc.data && section(tr('Insérer'), cited(ed.store.doc.data))];
  }

  function codePanel(o) {
    const input = (key, label, props = {}) => {
      const el = h(props.rows ? 'textarea.input' : 'input.input', { type: 'text', 'aria-label': label, placeholder: label, spellcheck: 'false', autocomplete: 'off', ...props });
      el.value = o[key];
      el.addEventListener('input', () => { change((x) => { x[key] = el.value; }, key); check(); });
      return el;
    };
    const warn = h('p.warn', { hidden: true });
    const check = () => {
      const x = ed.selected()[0];
      if (x?.type !== 'code') return;
      const m = code(ed.shown(x));
      if (m === undefined) return setTimeout(check, 60);
      warn.hidden = !!m || !(x.kind === 'wifi' ? x.ssid : x.value);
      warn.textContent = x.kind === 'ean' ? tr('12 ou 13 chiffres') : x.kind === '128' ? tr('Lettres sans accent et chiffres') : tr('Texte trop long');
    };
    const bars = o.kind === 'ean' || o.kind === '128';
    const group = bars ? 'bars' : o.kind;
    const els = [section('Code',
      segmented([['qr', 'QR'], ['wifi', 'Wi-Fi'], ['bars', tr('Barres')]], group, (v) => change((x) => {
        const was = x.kind === 'ean' || x.kind === '128';
        x.kind = v === 'bars' ? '128' : v;
        if (v === 'bars' && !was) { x.w = 70; x.h = 24; ed.contain(x); if (x.value === 'https://') x.value = 'FICHERO-001'; }
        if (v !== 'bars' && was) x.w = 40;
      })),
      bars && segmented([['128', 'Code 128'], ['ean', 'EAN-13']], o.kind, (v) => change((x) => { x.kind = v; if (v === 'ean' && !x.value.includes('{') && !/^\d{12,13}$/.test(x.value)) x.value = '400638133393'; })),
      o.kind === 'wifi' ? [input('ssid', tr('Nom du réseau')), input('pass', tr('Mot de passe'))] : input('value', o.kind === 'qr' ? tr('Lien ou texte') : tr('Contenu'), o.kind === 'qr' ? { rows: '3' } : {}),
      warn,
      o.kind !== 'qr' && row(tr('Afficher le texte'), toggle(o.label, (v) => change((x) => { x.label = v; }), tr('Afficher le texte')))),
    ed.store.doc.data && section(tr('Insérer'), cited(ed.store.doc.data))];
    check();
    return els;
  }

  function arrange(list) {
    const one = list.length === 1 ? list[0] : null;
    const field = (key, label, unit, props = {}) => {
      const f = number(one[key], { min: -500, max: 2000, buttons: false, unit, label, ...props }, (v) => change((x) => {
        if (key === 'w' && x.type !== 'text') { const k = v / x.w; if (['image', 'draw', 'code'].includes(x.type)) x.h *= k; }
        if (key === 'h' && ['image', 'draw'].includes(x.type)) x.w *= v / x.h;
        x[key] = v;
      }, key));
      live.push(() => { const x = ed.selected()[0]; if (x) f.set(x[key]); });
      return h('label.coord', {}, h('span', {}, label), f);
    };
    return section('Position',
      h('div.icons', {}, [['L', tr('Aligner à gauche')], ['C', tr('Aligner au centre')], ['R', tr('Aligner à droite')], ['T', tr('Aligner en haut')], ['M', tr('Aligner au milieu')], ['B', tr('Aligner en bas')]]
        .map(([k, n]) => iconButton(`align${k}`, n, () => ed.align(k)))),
      one && h('div.coords', {}, field('x', 'X', 'mm'), field('y', 'Y', 'mm'), field('w', tr('L'), 'mm', { min: 2 }), one.type !== 'text' && field('h', 'H', 'mm', { min: 1 }), field('r', 'Angle', '°', { min: -360, max: 360 })),
      h('div.icons', {},
        iconButton('front', tr('Premier plan'), () => ed.order(1)),
        iconButton('behind', tr('Arrière-plan'), () => ed.order(-1)),
        iconButton('copy', tr('Dupliquer'), ed.duplicate),
        iconButton('trash', tr('Supprimer'), ed.remove, { class: 'danger' })));
  }

  return { update, live: () => live.forEach((f) => f()) };
}
