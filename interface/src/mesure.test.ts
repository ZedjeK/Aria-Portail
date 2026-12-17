import { describe, expect, it } from 'vitest';
import { texteMesure } from './mesure';

describe('texteMesure', () => {
  it('écrit le délai en millisecondes et le débit en mégabits par seconde', () => {
    expect(texteMesure({ delai: 42, debit: 12_345 })).toBe('Délai : 42 ms · Débit : 12,3 Mbit/s');
  });

  it('met un tiret pour ce qui n’est pas encore mesuré', () => {
    expect(texteMesure({ delai: null, debit: 0 })).toBe('Délai : — · Débit : 0,0 Mbit/s');
    expect(texteMesure(null)).toBe('Délai : — · Débit : —');
  });
});
