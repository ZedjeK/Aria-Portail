// L'état de l'appairage, partagé entre la fenêtre (pastille) et la page. Il se relit quand le cœur prévient : aucune
// relecture périodique.
import { messageErreur } from 'aria-interface';
import { creerInvitation, ecouterPortail, etatAppairage, type EtatAppairage } from './api';
import { heureDeFin } from './heure';

class Portail {
  etat = $state.raw<EtatAppairage | null>(null);
  erreur = $state('');
  /** L'invitation affichée, et l'heure où elle cesse de valoir. */
  invitation = $state.raw<{ texte: string; jusqua: string } | null>(null);

  async relire(): Promise<void> {
    try {
      this.etat = await etatAppairage();
      this.erreur = '';
      // Consommée, périmée ou fermée : le texte ne sert plus.
      if (this.etat.invitation === null) this.invitation = null;
    } catch (e: unknown) {
      this.erreur = messageErreur(e);
    }
  }

  async inviter(): Promise<void> {
    const { texte, secondes } = await creerInvitation();
    this.invitation = { texte, jusqua: heureDeFin(new Date(), secondes) };
    await this.relire();
  }

  /** Écoute le cœur ; rend la fonction qui arrête. */
  suivre(): () => void {
    const arret = ecouterPortail(() => void this.relire());
    void this.relire();
    return () => {
      arret.then((fin) => fin()).catch((e: unknown) => (this.erreur = messageErreur(e)));
    };
  }
}

export const portail = new Portail();
