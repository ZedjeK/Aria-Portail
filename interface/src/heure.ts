/** L'heure à laquelle une durée comptée à partir de `depuis` se termine, en heures et minutes. */
export function heureDeFin(depuis: Date, secondes: number): string {
  const fin = new Date(depuis.getTime() + secondes * 1000);
  return fin.toLocaleTimeString('fr-FR', { hour: '2-digit', minute: '2-digit' });
}
