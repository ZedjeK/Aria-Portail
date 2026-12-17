// Le format des messages d'écran que le cœur remet à la fenêtre (appli\src\vue.rs) : un octet de genre, puis le
// contenu. Les images sont en H.264 « Annex B ».

export type Message =
  | { genre: 'image'; cle: boolean; octets: Uint8Array }
  | { genre: 'erreur'; texte: string }
  /** La fenêtre active là-bas refuse (vrai) ou accepte de nouveau la souris et le clavier. */
  | { genre: 'reservee'; oui: boolean }
  /** L'image suivante répond à cette question de délai. */
  | { genre: 'sonde'; numero: number };

/** Les valeurs du premier octet, celles de vue.rs. */
const SUITE = 0;
const CLE = 1;
const ERREUR = 2;
const RESERVEE = 3;
const SONDE = 4;

/** Rien si le message est vide ou d'un genre inconnu. */
export function lireMessage(recu: ArrayBuffer): Message | null {
  const octets = new Uint8Array(recu);
  const genre = octets[0];
  const contenu = octets.subarray(1);
  if (genre === ERREUR) return { genre: 'erreur', texte: new TextDecoder().decode(contenu) };
  if (genre === RESERVEE) return { genre: 'reservee', oui: contenu[0] === 1 };
  if (genre === SONDE) {
    if (contenu.length !== 4) return null;
    return { genre: 'sonde', numero: new DataView(recu).getUint32(1) };
  }
  if (genre === SUITE || genre === CLE) return { genre: 'image', cle: genre === CLE, octets: contenu };
  return null;
}

const hexa = (n: number): string => n.toString(16).padStart(2, '0');

/** Le nom de codec que WebCodecs attend, lu dans le jeu de paramètres (SPS) d'une image complète. */
export function codecH264(octets: Uint8Array): string | null {
  for (let i = 0; i + 6 < octets.length; i += 1) {
    const [a, b, c, type, profil, contraintes, niveau] = octets.subarray(i, i + 7);
    if (a === 0 && b === 0 && c === 1 && type !== undefined && (type & 0x1f) === 7) {
      if (profil === undefined || contraintes === undefined || niveau === undefined) return null;
      return `avc1.${hexa(profil)}${hexa(contraintes)}${hexa(niveau)}`;
    }
  }
  return null;
}
