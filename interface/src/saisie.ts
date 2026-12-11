// La traduction des gestes du navigateur en gestes à jouer sur l'autre PC (appli\\src\\saisie.rs). Un caractère tapé
// voyage tel quel : les deux claviers peuvent être différents (AZERTY, QWERTY).

/** Les touches sans caractère qui sont transmises. Les touches du système (Windows) ne le sont pas. */
const TOUCHES = [
  'Enter', 'Escape', 'Tab', 'Backspace', 'Delete', 'Insert', 'Home', 'End', 'PageUp', 'PageDown',
  'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'F1', 'F2', 'F3', 'F4', 'F5', 'F6', 'F7', 'F8', 'F9',
  'F10', 'F11', 'F12', 'Shift', 'Control', 'Alt', 'CapsLock',
] as const;

export type Touche = (typeof TOUCHES)[number];

export type Entree =
  | { genre: 'souris'; x: number; y: number }
  | { genre: 'bouton'; bouton: number; enfonce: boolean }
  | { genre: 'molette'; dx: number; dy: number }
  | { genre: 'texte'; caractere: string }
  | { genre: 'touche'; touche: Touche; enfonce: boolean }
  | { genre: 'raccourci'; caractere: string }
  | { genre: 'relacher' };

/** Ce qu'une touche enfoncée dit du clavier. */
export interface Frappe {
  key: string;
  ctrlKey: boolean;
  altKey: boolean;
  metaKey: boolean;
  /** AltGr est enfoncée : elle compose un caractère, ce n'est pas un raccourci. */
  altGraph: boolean;
}

export interface Effet {
  entrees: Entree[];
  /** Le navigateur ne doit pas agir sur cette touche. */
  empecher: boolean;
}

const touche = (nom: string): Touche | undefined => TOUCHES.find((t) => t === nom);

/** Une touche enfoncée. Un caractère simple n'est pas envoyé ici : le champ de saisie le donnera, accents compris. */
export function frappe(f: Frappe): Effet {
  // AltGr arrive d'abord comme « Contrôle » : on le relâche là-bas avant le caractère.
  if (f.key === 'AltGraph') {
    return {
      entrees: [
        { genre: 'touche', touche: 'Control', enfonce: false },
        { genre: 'touche', touche: 'Alt', enfonce: false },
      ],
      empecher: false,
    };
  }
  const connue = touche(f.key);
  if (connue) return { entrees: [{ genre: 'touche', touche: connue, enfonce: true }], empecher: true };
  const unSeulCaractere = [...f.key].length === 1;
  if (unSeulCaractere && (f.ctrlKey || f.altKey) && !f.altGraph && !f.metaKey) {
    return { entrees: [{ genre: 'raccourci', caractere: f.key }], empecher: true };
  }
  // Touches du système : ni transmises, ni laissées au navigateur.
  return { entrees: [], empecher: f.key === 'Meta' || f.metaKey };
}

/** Une touche relâchée. */
export function relache(key: string): Entree[] {
  const connue = touche(key);
  return connue ? [{ genre: 'touche', touche: connue, enfonce: false }] : [];
}

/** Le texte composé par le champ de saisie : un geste par caractère. */
export function texte(saisi: string): Entree[] {
  return [...saisi].map((caractere) => ({ genre: 'texte', caractere }));
}

const borner = (n: number, min: number, max: number): number => Math.min(max, Math.max(min, Math.round(n)));

/** La position sur l'image affichée, rapportée à l'écran partagé : l'échelle d'affichage n'y change rien. */
export function position(x: number, y: number, largeur: number, hauteur: number): Entree {
  const part = (v: number, total: number) => borner(total > 0 ? (v / total) * 65535 : 0, 0, 65535);
  return { genre: 'souris', x: part(x, largeur), y: part(y, hauteur) };
}

/** Le bouton du navigateur (0 gauche, 1 milieu, 2 droit) dans l'ordre de la liaison (gauche, droit, milieu). */
export function bouton(duNavigateur: number): number | null {
  return [0, 2, 1][duNavigateur] ?? null;
}

/** La molette : le navigateur compte vers le bas, Windows vers le haut, par crans de 120. */
export function molette(deltaX: number, deltaY: number): Entree | null {
  const dx = borner(deltaX * 1.2, -32768, 32767);
  const dy = borner(-deltaY * 1.2, -32768, 32767);
  return dx === 0 && dy === 0 ? null : { genre: 'molette', dx, dy };
}

/** Ajoute des gestes à la file : deux déplacements qui se suivent n'en font qu'un. */
export function empiler(file: readonly Entree[], ajout: readonly Entree[]): Entree[] {
  const suite = [...file];
  for (const entree of ajout) {
    if (entree.genre === 'souris' && suite.at(-1)?.genre === 'souris') suite.pop();
    suite.push(entree);
  }
  return suite;
}
