import { describe, expect, it } from 'vitest';
import { codecH264, lireMessage } from './flux';

const message = (...octets: number[]): ArrayBuffer => new Uint8Array(octets).buffer;

describe('lireMessage', () => {
  it('lit une image complète et la suivante', () => {
    expect(lireMessage(message(1, 7, 8))).toEqual({ genre: 'image', cle: true, octets: new Uint8Array([7, 8]) });
    expect(lireMessage(message(0, 9))).toEqual({ genre: 'image', cle: false, octets: new Uint8Array([9]) });
  });

  it('lit le texte d’une erreur', () => {
    expect(lireMessage(message(2, 111, 117, 105))).toEqual({ genre: 'erreur', texte: 'oui' });
  });

  it('lit l’avis de fenêtre réservée', () => {
    expect(lireMessage(message(3, 1))).toEqual({ genre: 'reservee', oui: true });
    expect(lireMessage(message(3, 0))).toEqual({ genre: 'reservee', oui: false });
  });

  it('lit le numéro d’une question de délai', () => {
    expect(lireMessage(message(4, 0, 0, 1, 2))).toEqual({ genre: 'sonde', numero: 258 });
    expect(lireMessage(message(4, 1, 2))).toBeNull();
  });

  it('ignore un message vide ou d’un genre inconnu', () => {
    expect(lireMessage(message())).toBeNull();
    expect(lireMessage(message(9, 1))).toBeNull();
  });
});

describe('codecH264', () => {
  it('compose le nom à partir du jeu de paramètres', () => {
    expect(codecH264(new Uint8Array([0, 0, 0, 1, 0x67, 0x64, 0x00, 0x34, 0]))).toBe('avc1.640034');
  });

  it('ne trouve rien sans jeu de paramètres, ni s’il est tronqué', () => {
    expect(codecH264(new Uint8Array([0, 0, 0, 1, 0x65, 0x88, 0x80, 0x10, 0, 0]))).toBeNull();
    expect(codecH264(new Uint8Array([0, 0, 1, 0x67, 0x64]))).toBeNull();
  });
});
