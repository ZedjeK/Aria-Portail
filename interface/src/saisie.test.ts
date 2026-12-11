import { describe, expect, it } from 'vitest';
import { bouton, empiler, frappe, molette, position, relache, texte, type Frappe } from './saisie';

const sans: Frappe = { key: '', ctrlKey: false, altKey: false, metaKey: false, altGraph: false };

describe('frappe', () => {
  it('laisse un caractère simple au champ de saisie, qui connaît la disposition du clavier', () => {
    expect(frappe({ ...sans, key: 'é' })).toEqual({ entrees: [], empecher: false });
  });

  it('envoie une touche sans caractère et retient le navigateur', () => {
    expect(frappe({ ...sans, key: 'Enter' })).toEqual({
      entrees: [{ genre: 'touche', touche: 'Enter', enfonce: true }],
      empecher: true,
    });
  });

  it('envoie Ctrl + lettre comme un raccourci', () => {
    expect(frappe({ ...sans, key: 'c', ctrlKey: true })).toEqual({
      entrees: [{ genre: 'raccourci', caractere: 'c' }],
      empecher: true,
    });
  });

  it('ne prend pas AltGr pour un raccourci', () => {
    expect(frappe({ ...sans, key: '@', ctrlKey: true, altKey: true, altGraph: true }).entrees).toEqual([]);
    expect(frappe({ ...sans, key: 'AltGraph' }).entrees).toHaveLength(2);
  });

  it('ne transmet pas les touches du système', () => {
    expect(frappe({ ...sans, key: 'Meta', metaKey: true })).toEqual({ entrees: [], empecher: true });
  });
});

describe('les autres gestes', () => {
  it('relâche seulement les touches transmises', () => {
    expect(relache('Shift')).toEqual([{ genre: 'touche', touche: 'Shift', enfonce: false }]);
    expect(relache('a')).toEqual([]);
  });

  it('découpe un texte par caractère, emoji compris', () => {
    expect(texte('é🙂')).toEqual([
      { genre: 'texte', caractere: 'é' },
      { genre: 'texte', caractere: '🙂' },
    ]);
  });

  it('rapporte la position à l’écran partagé, sans en sortir', () => {
    expect(position(50, 100, 100, 100)).toEqual({ genre: 'souris', x: 32768, y: 65535 });
    expect(position(-5, 900, 100, 100)).toEqual({ genre: 'souris', x: 0, y: 65535 });
    expect(position(1, 1, 0, 0)).toEqual({ genre: 'souris', x: 0, y: 0 });
  });

  it('range les boutons dans l’ordre de la liaison', () => {
    expect([bouton(0), bouton(1), bouton(2), bouton(4)]).toEqual([0, 2, 1, null]);
  });

  it('inverse le sens de la molette', () => {
    expect(molette(0, 100)).toEqual({ genre: 'molette', dx: 0, dy: -120 });
    expect(molette(0, 0)).toBeNull();
  });

  it('fond les déplacements qui se suivent, sans traverser un clic', () => {
    const a = position(1, 1, 10, 10);
    const b = position(2, 2, 10, 10);
    const clic = { genre: 'bouton', bouton: 0, enfonce: true } as const;
    expect(empiler([a], [b])).toEqual([b]);
    expect(empiler([a, clic], [b])).toEqual([a, clic, b]);
  });
});
