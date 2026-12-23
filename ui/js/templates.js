// Modèles proposés à l'accueil.
import { tr } from './lang.js';
import { make, newDoc, newPage, resize } from './model.js';
import { sheetOf, sizeOf, standard } from './paper.js';
import { DISPLAY, SERIF } from './platform.js';
import { textHeight } from './render.js';

const text = (x, y, w, value, props = {}) => {
  const o = make('text', { x, y, w, text: value, ...props });
  o.h = textHeight(o);
  return o;
};
const line = (x, y, w, stroke = 0.4) => make('shape', { shape: 'line', x, y: y - 1.5, w, h: 3, stroke });
const doc = (name, objects, props = {}, bg = 'none') => newDoc({ name, pages: [newPage(objects, bg)], ...props });

/** Page vide, au format du papier choisi dans les réglages. */
export const blank = () => doc(tr('Sans titre'), [], standard());

/** Un modèle suit le format des réglages, sauf sur les étiquettes où il deviendrait illisible. */
export function build(t) {
  const made = t.build(), size = sizeOf('sheet');
  return t.fixed || size.w < 100 || size.h < 140 ? made : resize(made, sheetOf(size, made.landscape));
}

/** Une rangée de cases. */
const cells = (list) => list.split(',');

export const TEMPLATES = [
  { name: tr('Vierge'), build: blank, fixed: true },
  {
    name: tr('Liste'),
    build: () => doc(tr('Liste'), [
      text(18, 20, 174, tr('À faire'), { font: DISPLAY, size: 48, bold: true, lh: 1.1 }),
      line(18, 45, 174, 0.8),
      text(18, 54, 174, tr('Faire les courses\nAppeler le médecin\nRéserver les billets\nPayer la facture\nArroser les plantes\nPréparer le dîner'), { font: DISPLAY, size: 24, lh: 1.75, list: 'check' }),
    ]),
  },
  {
    name: tr('Lettre'),
    build: () => doc(tr('Lettre'), [
      text(22, 22, 80, tr('Prénom Nom\n12 rue des Lilas\n75011 Paris'), { size: 12, lh: 1.45 }),
      text(118, 52, 74, tr('Nom du destinataire\nAdresse\nCode postal et ville'), { size: 12, lh: 1.45 }),
      text(118, 84, 74, tr('Paris, le {date}'), { size: 12 }),
      text(22, 104, 166, tr('Objet : votre objet'), { size: 12, bold: true }),
      text(22, 118, 166, tr('Madame, Monsieur,\n\nÉcrivez votre lettre ici.\n\nJe vous prie d’agréer, Madame, Monsieur, l’expression de mes salutations distinguées.'), { size: 12, lh: 1.55 }),
      text(118, 190, 74, tr('Prénom Nom'), { size: 12 }),
    ]),
  },
  {
    name: tr('Affiche'),
    build: () => doc(tr('Affiche'), [
      make('shape', { x: 12, y: 14, w: 186, h: 74, fill: 100, stroke: 0, radius: 0 }),
      text(18, 32, 174, tr('À vendre'), { font: DISPLAY, size: 98, bold: true, align: 'center', lh: 1.05, white: true }),
      text(18, 108, 174, tr('Vélo de ville'), { font: DISPLAY, size: 66, bold: true, align: 'center', lh: 1.1 }),
      text(18, 142, 174, tr('Très bon état, révisé cette année'), { font: DISPLAY, size: 26, align: 'center' }),
      text(18, 176, 174, tr('120 €'), { font: DISPLAY, size: 110, bold: true, align: 'center', lh: 1.1 }),
      line(60, 240, 90, 0.8),
      text(18, 251, 174, tr('06 00 00 00 00'), { font: DISPLAY, size: 40, align: 'center' }),
    ]),
  },
  {
    name: 'Wi-Fi',
    build: () => doc('Wi-Fi', [
      text(18, 34, 174, 'Wi-Fi', { font: DISPLAY, size: 88, bold: true, align: 'center', lh: 1.1 }),
      make('code', { kind: 'wifi', ssid: tr('MaisonBleue'), pass: tr('bienvenue2026'), x: 45, y: 88, w: 120, h: 152 }),
    ]),
  },
  {
    name: tr('Colis'),
    build: () => doc(tr('Colis'), [
      make('shape', { x: 12, y: 14, w: 186, h: 128, stroke: 0.8 }),
      text(18, 20, 90, tr('Prénom Nom\n12 rue des Lilas\n75011 Paris'), { size: 12, lh: 1.35 }),
      line(12, 42, 186, 0.5),
      text(24, 52, 162, tr('Nom du destinataire\n8 avenue de la Gare\n69003 Lyon'), { font: DISPLAY, size: 32, bold: true, lh: 1.3 }),
      text(12.4, 119, 185.2, 'FRAGILE', { font: DISPLAY, size: 40, bold: true, align: 'center', lh: 1, invert: true }),
    ]),
  },
  {
    // Rien sous 17 points : il reste lisible sur une étiquette de 100 × 150.
    name: tr('Bordereau'),
    build: () => doc(tr('Bordereau'), [
      make('shape', { x: 12, y: 14, w: 186, h: 268, stroke: 0.8 }),
      text(12.4, 14.4, 185.2, tr('BORDEREAU D’ENVOI'), { font: DISPLAY, size: 30, bold: true, align: 'center', lh: 1.5, invert: true }),
      text(20, 42, 98, tr('Expéditeur'), { font: DISPLAY, size: 17, bold: true }),
      text(20, 51, 98, tr('Prénom Nom\n12 rue des Lilas\n75011 Paris'), { font: DISPLAY, size: 20, lh: 1.35 }),
      line(12, 83, 186, 0.5),
      make('shape', { shape: 'line', x: 101.35, y: 58.85, w: 45.3, h: 3, r: 90, stroke: 0.5 }),
      text(131, 42, 62, 'Date\n{date}', { font: DISPLAY, size: 17, lh: 1.35, fit: true }),
      text(131, 62.5, 62, tr('Poids\n0,5 kg'), { font: DISPLAY, size: 17, lh: 1.35 }),
      text(20, 91, 100, tr('Destinataire'), { font: DISPLAY, size: 17, bold: true }),
      text(20, 101, 170, tr('Nom du destinataire\n8 avenue de la Gare\n69003 Lyon'), { font: DISPLAY, size: 40, bold: true, lh: 1.25 }),
      text(20, 159, 170, tr('Tél. 06 00 00 00 00'), { font: DISPLAY, size: 20 }),
      line(12, 176, 186, 0.5),
      text(20, 182, 170, tr('Contenu : vêtements'), { font: DISPLAY, size: 20 }),
      line(12, 199, 186, 0.5),
      make('code', { kind: '128', value: tr('COLIS-0001'), x: 25, y: 209, w: 160, h: 64 }),
    ]),
  },
  {
    name: tr('Bon de livraison'),
    build: () => doc(tr('Bon de livraison'), [
      text(12, 14, 120, tr('Bon de livraison'), { font: DISPLAY, size: 34, bold: true, lh: 1.1 }),
      text(128, 15, 70, tr('N° 0001\n{date}'), { font: DISPLAY, size: 14, align: 'right', lh: 1.4 }),
      line(12, 35, 186, 0.8),
      text(12, 42, 88, tr('Expéditeur'), { font: DISPLAY, size: 13, bold: true }),
      text(12, 49, 88, tr('Prénom Nom\n12 rue des Lilas\n75011 Paris'), { font: DISPLAY, size: 14, lh: 1.4 }),
      text(110, 42, 88, tr('Destinataire'), { font: DISPLAY, size: 13, bold: true }),
      text(110, 49, 88, tr('Nom du client\n8 avenue de la Gare\n69003 Lyon'), { font: DISPLAY, size: 14, lh: 1.4 }),
      make('table', { x: 12, y: 80, w: 186, h: 130, rows: 11, cols: 3, font: DISPLAY, size: 13, cells: [cells(tr('Article,Référence,Quantité')), ['', '', '']] }),
      text(12, 220, 88, tr('Remarques'), { font: DISPLAY, size: 13, bold: true }),
      text(110, 220, 40, tr('Reçu le'), { font: DISPLAY, size: 13, bold: true }),
      text(154, 220, 44, 'Signature', { font: DISPLAY, size: 13, bold: true }),
      make('shape', { x: 12, y: 229, w: 88, h: 48, stroke: 0.4 }),
      make('shape', { x: 110, y: 229, w: 88, h: 48, stroke: 0.4 }),
    ]),
  },
  {
    name: tr('Semaine'),
    build: () => doc(tr('Semaine'), [
      text(12, 12, 200, tr('Semaine'), { font: DISPLAY, size: 34, bold: true, lh: 1.1 }),
      make('table', { x: 12, y: 32, w: 273, h: 166, rows: 2, cols: 7, cells: [cells(tr('Lundi,Mardi,Mercredi,Jeudi,Vendredi,Samedi,Dimanche')), []], font: DISPLAY, size: 13, valign: 'top' }),
    ], { landscape: true }),
  },
  { name: tr('Cahier'), build: () => doc(tr('Cahier'), [], {}, 'lines') },
  {
    name: tr('Étiquettes'),
    build: () => doc(tr('Étiquettes'), [
      make('table', { x: 12, y: 14, w: 186, h: 264, rows: 8, cols: 3, head: false, align: 'center', size: 18, font: DISPLAY,
        cells: cells(tr('Farine,Sucre,Riz,Pâtes,Lentilles,Pois chiches,Café,Thé,Cacao,Amandes,Noix,Raisins,Sel,Poivre,Paprika,Cumin,Curry,Cannelle,Thym,Laurier,Origan,Levure,Miel,Confiture'))
          .reduce((rows, v, i) => { (rows[Math.floor(i / 3)] ??= []).push(v); return rows; }, []) }),
    ]),
  },
  {
    name: tr('Prix'), fixed: true,
    build: () => doc(tr('Prix'), [
      text(3, 3.5, 52, tr('Savon de Marseille'), { font: DISPLAY, size: 12, bold: true, align: 'center', lh: 1.2 }),
      text(3, 10, 52, tr('4,50 €'), { font: DISPLAY, size: 34, bold: true, align: 'center', lh: 1.1 }),
      make('code', { kind: 'ean', value: '2000000000015', x: 9, y: 24.5, w: 40, h: 13 }),
    ], { w: 58, h: 40 }),
  },
  {
    name: tr('Adresses'), fixed: true,
    build: () => doc(tr('Adresses'), [
      text(7, 9, 86, tr('{Nom}'), { font: DISPLAY, size: 22, bold: true, lh: 1.2, fit: true }),
      text(7, 20.5, 86, tr('{Adresse}\n{Ville}'), { font: DISPLAY, size: 16, lh: 1.4, fit: true }),
    ], {
      w: 100, h: 50, data: {
        id: 'adresses', name: tr('Exemple'), head: true,
        rows: [tr('Nom,Adresse,Ville'), tr('Camille Martin,12 rue des Lilas,75011 Paris'), tr('Boulangerie du Port,3 quai des Belges,13001 Marseille'), tr('Alex Moreau,8 avenue de la Gare,69003 Lyon')].map(cells),
      },
    }),
  },
  {
    name: 'Menu',
    build: () => doc('Menu', [
      text(25, 30, 160, 'Menu', { font: SERIF, size: 84, align: 'center', lh: 1.1 }),
      line(92, 74, 26, 0.4),
      text(25, 88, 160, tr('Entrée'), { font: SERIF, size: 16, italic: true, align: 'center' }),
      text(25, 98, 160, tr('Velouté de potimarron'), { font: SERIF, size: 28, align: 'center' }),
      text(25, 132, 160, tr('Plat'), { font: SERIF, size: 16, italic: true, align: 'center' }),
      text(25, 142, 160, tr('Filet de bar, fenouil rôti'), { font: SERIF, size: 28, align: 'center' }),
      text(25, 176, 160, 'Dessert', { font: SERIF, size: 16, italic: true, align: 'center' }),
      text(25, 186, 160, tr('Tarte fine aux pommes'), { font: SERIF, size: 28, align: 'center' }),
      line(92, 222, 26, 0.4),
      text(25, 232, 160, '{date}', { font: SERIF, size: 16, align: 'center' }),
    ]),
  },
  {
    name: tr('Bannière'), fixed: true,
    build: () => doc(tr('Bannière'), [
      text(20, 34, 700, tr('Bienvenue'), { font: DISPLAY, size: 370, bold: true, lh: 1.1 }),
    ], { paper: 'roll', h: 0, landscape: true }),
  },
];
