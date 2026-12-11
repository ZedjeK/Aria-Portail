import { describe, expect, it } from 'vitest';
import { heureDeFin } from './heure';

describe('heureDeFin', () => {
  it('ajoute la durée à l’heure de départ', () => {
    expect(heureDeFin(new Date(2026, 11, 11, 14, 25, 0), 600)).toBe('14:35');
  });

  it('passe à l’heure et au jour suivants', () => {
    expect(heureDeFin(new Date(2026, 11, 11, 23, 55, 0), 600)).toBe('00:05');
  });
});
