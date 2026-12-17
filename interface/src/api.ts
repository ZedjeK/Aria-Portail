// Les commandes Rust de l'appli que l'interface peut appeler (appli\src\commandes.rs), avec leurs types. Celles du
// socle viennent du paquet aria-interface. Une commande ajoutée ici doit aussi l'être dans appli\build.rs et dans
// appli\capabilities\principale.json.
import { Channel, invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type { Entree } from './saisie';

/** Un autre PC attend ta réponse : pour s'appairer, ou pour ouvrir une session. */
export interface Demande {
  genre: 'appairage' | 'session';
  numero: number;
  nom: string;
  empreinte: string;
}

/** Un PC appairé. */
export interface Appareil {
  cle: string;
  nom: string;
  empreinte: string;
  /** Date de l'appairage, en secondes depuis 1970. */
  ajoute: number;
  /** Ce PC-ci sait où le joindre. */
  joignable: boolean;
}

/** La session en cours. */
export interface Session {
  nom: string;
  /** Vrai si l'autre PC est venu chez toi. */
  recue: boolean;
  /** La souris et le clavier sont accordés. */
  controle: boolean;
}

/** Le PC connecté à celui-ci, tel que le montre le bandeau. */
export interface Visiteur {
  nom: string;
  controle: boolean;
}

/** Tout ce que montre la page. */
export interface EtatAppairage {
  nom: string;
  empreinte: string;
  reception: boolean;
  /** Secondes restantes de l'invitation en cours. */
  invitation: number | null;
  demande: Demande | null;
  session: Session | null;
  appareils: Appareil[];
}

export interface Invitation {
  texte: string;
  secondes: number;
}

export const etatAppairage = (): Promise<EtatAppairage> => invoke<EtatAppairage>('etat_appairage');
export const creerInvitation = (): Promise<Invitation> => invoke<Invitation>('creer_invitation');
/** Écoute le réseau local pour les PC déjà appairés, sans invitation. */
export const ouvrirReception = (): Promise<void> => invoke<void>('ouvrir_reception');
export const arreterReception = (): Promise<void> => invoke<void>('arreter_reception');
export const repondreDemande = (numero: number, accepte: boolean, controle: boolean): Promise<void> =>
  invoke<void>('repondre_demande', { numero, accepte, controle });
/** Les gestes de la personne qui contrôle, 64 au plus. Sans effet si l'autre PC n'a accordé que la vue. */
export const saisir = (entrees: Entree[]): Promise<void> => invoke<void>('saisir', { entrees });
/** Colle une invitation reçue ; rend le nom du PC appairé, après l'accord donné en face. */
export const rejoindre = (invitation: string): Promise<string> => invoke<string>('rejoindre', { invitation });
export const testerLiaison = (cle: string): Promise<string> => invoke<string>('tester_liaison', { cle });
export const oublierAppareil = (cle: string): Promise<void> => invoke<void>('oublier_appareil', { cle });

/** La règle du pare-feu de Windows qui laisse les PC appairés te joindre. */
export type EtatPareFeu = 'ouverte' | 'absente' | 'differente';
/** Lit l'état de la règle, sans droits administrateur. */
export const etatPareFeu = (): Promise<EtatPareFeu> => invoke<EtatPareFeu>('etat_pare_feu');
/** Ouvre ou retire la règle ; Windows demande l'accord administrateur et la commande attend la réponse. */
export const reglerPareFeu = (ouvrir: boolean): Promise<EtatPareFeu> =>
  invoke<EtatPareFeu>('regler_pare_feu', { ouvrir });

/** Ouvre une session sur un PC appairé, après son accord. */
export const ouvrirSession = (cle: string): Promise<string> => invoke<string>('ouvrir_session', { cle });
export const couperSession = (): Promise<void> => invoke<void>('couper_session');
/** Pour le bandeau : le PC connecté à celui-ci. */
export const visiteur = (): Promise<Visiteur | null> => invoke<Visiteur | null>('visiteur');
/** Le bandeau est affiché : la session peut commencer. */
export const bandeauPret = (): Promise<void> => invoke<void>('bandeau_pret');

/** Donne au cœur le canal par lequel l'écran de la session arrive, un message par image. */
export function regarder(recevoir: (message: ArrayBuffer) => void): Promise<void> {
  const canal = new Channel<ArrayBuffer>();
  canal.onmessage = recevoir;
  return invoke<void>('regarder', { canal });
}
/** Une image a été affichée : le cœur peut en remettre une autre. `sonde` : la question de délai à laquelle elle
 *  répond. */
export const imageAffichee = (sonde: number | null = null): Promise<void> =>
  invoke<void>('image_affichee', { sonde });

/** La mesure de la session regardée. Une valeur pas encore mesurée est nulle. */
export interface Mesure {
  /** En millisecondes. */
  delai: number | null;
  /** En kilobits par seconde. */
  debit: number | null;
}
/** Relève la mesure et pose la question de délai suivante ; rien hors session. */
export const mesurerSession = (): Promise<Mesure | null> => invoke<Mesure | null>('mesurer_session');

/** Prévient quand l'état a changé ; rend la fonction qui arrête d'écouter. */
export const ecouterPortail = (rappel: () => void): Promise<UnlistenFn> => listen('portail-change', () => rappel());
