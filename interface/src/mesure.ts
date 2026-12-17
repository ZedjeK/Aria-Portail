// La ligne de mesure d'une session : le délai et le débit relevés par le cœur (appli\src\mesure.rs).
import type { Mesure } from './api';

const megabits = new Intl.NumberFormat('fr-FR', { minimumFractionDigits: 1, maximumFractionDigits: 1 });

/** Un tiret tient la place d'une valeur pas encore mesurée. */
export function texteMesure(mesure: Mesure | null): string {
  const delai = mesure?.delai ?? null;
  const debit = mesure?.debit ?? null;
  return [
    `Délai : ${delai === null ? '—' : `${delai} ms`}`,
    `Débit : ${debit === null ? '—' : `${megabits.format(debit / 1000)} Mbit/s`}`,
  ].join(' · ');
}
