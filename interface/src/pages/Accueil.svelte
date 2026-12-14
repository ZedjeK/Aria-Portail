<!--
  « Mes PC » : recevoir un autre PC par une invitation, rejoindre celle qu'on t'envoie, et la liste des PC appairés.
-->
<script lang="ts">
  import { ASavoir, Bouton, Dialogue, Panneau, messageErreur, type Identite } from 'aria-interface';
  import {
    arreterReception,
    couperSession,
    etatPareFeu,
    oublierAppareil,
    ouvrirReception,
    ouvrirSession,
    rejoindre,
    reglerPareFeu,
    testerLiaison,
    type Appareil,
    type EtatPareFeu,
  } from '../api';
  import { portail } from '../portail.svelte';

  interface Props {
    identite: Identite | null;
    signaler: (texte: string, erreur?: boolean) => void;
  }

  let { identite, signaler }: Props = $props();

  let colle = $state('');
  let occupe = $state(false);
  let attente = $state(false);
  let aOublier = $state.raw<Appareil | null>(null);

  /** Le port d'écoute de la liaison (PORT dans appli\src\portail.rs). */
  const PORT = 47900;
  /** Ce qui arrive quand la règle manque : à dire à chaque refus. */
  const SANS_REGLE = ' Ce PC ne pourra pas être joint tant que le port n’est pas autorisé.';

  let pareFeu = $state<EtatPareFeu | null>(null);
  /** Ce que tu voulais faire quand l'explication sur le pare-feu s'est ouverte. */
  let avantPareFeu = $state<'recevoir' | 'inviter' | null>(null);
  /** L'explication ne se redonne pas à chaque clic : une fois par lancement. */
  let explique = false;
  /** Pourquoi la règle n'a pas changé. Dit près du bouton : la ligne d'état du bas de page sort de l'écran. */
  let refusPareFeu = $state('');

  const etat = $derived(portail.etat);

  async function lirePareFeu() {
    try {
      pareFeu = await etatPareFeu();
    } catch (e: unknown) {
      signaler(messageErreur(e), true);
    }
  }

  // Une lecture à l'ouverture de la page : la règle ne change pas toute seule.
  $effect(() => {
    void lirePareFeu();
  });

  // À l'heure où l'invitation périme, l'état se relit une fois.
  $effect(() => {
    const secondes = etat?.invitation;
    if (secondes === null || secondes === undefined) return;
    const minuterie = setTimeout(() => void portail.relire(), (secondes + 1) * 1000);
    return () => clearTimeout(minuterie);
  });

  async function faire(action: () => Promise<string>) {
    occupe = true;
    try {
      signaler(await action());
    } catch (e: unknown) {
      signaler(messageErreur(e), true);
    } finally {
      occupe = false;
      await portail.relire();
    }
  }

  /** Ouvre ou retire la règle (Windows demande l'accord) ; rend l'erreur à dire, ou '' si c'est fait. */
  async function regler(ouvrir: boolean): Promise<string> {
    occupe = true;
    refusPareFeu = '';
    try {
      pareFeu = await reglerPareFeu(ouvrir);
      return '';
    } catch (e: unknown) {
      return messageErreur(e);
    } finally {
      occupe = false;
      await lirePareFeu();
    }
  }

  async function reglageManuel(ouvrir: boolean) {
    const erreur = await regler(ouvrir);
    if (erreur) refusPareFeu = ouvrir ? `${erreur}${SANS_REGLE}` : erreur;
    else signaler(ouvrir ? 'Le pare-feu laisse tes PC appairés te joindre.' : 'La règle du pare-feu est retirée.');
  }

  const lancerInvitation = () =>
    faire(async () => {
      await portail.inviter();
      return 'Invitation prête : copie-la sur l’autre PC.';
    });

  const lancerReception = () =>
    faire(async () => {
      await ouvrirReception();
      return 'Réception ouverte pour tes PC appairés.';
    });

  /** Sans règle, on explique d'abord pourquoi Windows va demander un accord, une fois par lancement. */
  const sansRegle = () => !explique && pareFeu !== null && pareFeu !== 'ouverte';

  function inviter() {
    if (sansRegle()) avantPareFeu = 'inviter';
    else void lancerInvitation();
  }

  function recevoir() {
    if (sansRegle()) avantPareFeu = 'recevoir';
    else void lancerReception();
  }

  /** Après l'explication : autoriser (Windows demande l'accord) ou continuer sans règle. Dans les deux cas, ce que tu
   *  voulais faire se fait ; un refus se dit après, et dit ce qu'il coûte. */
  async function suite(autoriser: boolean) {
    const voulu = avantPareFeu;
    avantPareFeu = null;
    explique = true;
    const refus = autoriser ? await regler(true) : '';
    if (voulu === 'recevoir') await lancerReception();
    else if (voulu === 'inviter') await lancerInvitation();
    if (refus) refusPareFeu = `${refus}${SANS_REGLE}`;
  }

  const copier = () =>
    faire(async () => {
      await navigator.clipboard.writeText(portail.invitation?.texte ?? '');
      return 'Invitation copiée.';
    });

  const arreter = () =>
    faire(async () => {
      await arreterReception();
      return 'Réception fermée.';
    });

  async function appairer() {
    attente = true;
    await faire(async () => {
      const nom = await rejoindre(colle);
      colle = '';
      return `Appairé avec ${nom}.`;
    });
    attente = false;
  }

  const tester = (appareil: Appareil) => faire(() => testerLiaison(appareil.cle));

  async function connecter(appareil: Appareil) {
    attente = true;
    await faire(() => ouvrirSession(appareil.cle));
    attente = false;
  }

  const couper = () =>
    faire(async () => {
      await couperSession();
      return 'Session coupée.';
    });

  async function oublier(appareil: Appareil) {
    aOublier = null;
    await faire(async () => {
      await oublierAppareil(appareil.cle);
      return `${appareil.nom} est oublié.`;
    });
  }

  const jour = (secondes: number) => new Date(secondes * 1000).toLocaleDateString('fr-FR');
</script>

<h1>Mes PC</h1>
{#if identite}<p class="sous-titre">{identite.promesse}</p>{/if}

<ASavoir>
  Pour appairer deux PC du même réseau : crée une invitation sur celui que tu veux joindre, colle-la sur l'autre, puis
  accepte. Une invitation sert une seule fois, pendant dix minutes.
</ASavoir>

{#if portail.erreur}<p class="erreur" role="alert">{portail.erreur}</p>{/if}

{#if etat?.session}
  <Panneau titre="Session en cours">
    <p role="status">
      {#if etat.session.recue}<strong>{etat.session.nom}</strong>
        {etat.session.controle ? 'contrôle ce PC.' : 'voit ce PC.'}
      {:else}Tu es connecté à <strong>{etat.session.nom}</strong>.{/if}
    </p>
    <div class="actions">
      <Bouton desactive={occupe} onclick={couper}>Couper</Bouton>
    </div>
  </Panneau>
{/if}

<Panneau titre="Recevoir un PC" accentue>
  {#if etat}
    <p class="discret">Ce PC s'appelle <strong>{etat.nom}</strong>, empreinte <span class="code">{etat.empreinte}</span>.</p>
  {/if}
  {#if portail.invitation}
    <label for="invitation">Invitation, valable une fois jusqu'à {portail.invitation.jusqua}</label>
    <textarea id="invitation" class="code" readonly rows="4" value={portail.invitation.texte}></textarea>
  {:else if etat?.reception}
    <p>La réception est ouverte : les PC appairés te trouvent tant qu'Aria Portail reste lancé.</p>
  {:else}
    <p class="discret">
      La réception est fermée : aucun PC ne peut te joindre.
      {#if etat && etat.appareils.length > 0}« Recevoir » l'ouvre aux seuls PC déjà appairés.{/if}
    </p>
  {/if}
  {#if pareFeu}
    <p class="discret" role="status">
      {#if pareFeu === 'ouverte'}
        Pare-feu : le port {PORT} est ouvert pour Aria Portail, sur les réseaux privés seulement.
      {:else if pareFeu === 'differente'}
        Pare-feu : une règle d'Aria Portail existe, mais elle ne correspond plus à ce programme. Refais-la.
      {:else}
        Pare-feu : aucune règle. Windows peut bloquer les PC qui veulent te joindre.
      {/if}
    </p>
  {/if}
  {#if refusPareFeu}<p class="erreur" role="alert">{refusPareFeu}</p>{/if}
  <div class="actions">
    {#if pareFeu === 'ouverte'}
      <Bouton genre="discret" desactive={occupe} onclick={() => void reglageManuel(false)}>
        Retirer l'autorisation
      </Bouton>
    {:else if pareFeu}
      <Bouton genre="discret" desactive={occupe} onclick={() => void reglageManuel(true)}>
        Autoriser dans le pare-feu
      </Bouton>
    {/if}
    {#if etat?.reception}
      <Bouton desactive={occupe} onclick={arreter}>Arrêter de recevoir</Bouton>
    {:else if etat && etat.appareils.length > 0}
      <Bouton desactive={occupe} onclick={recevoir}>Recevoir</Bouton>
    {/if}
    {#if portail.invitation}<Bouton desactive={occupe} onclick={copier}>Copier</Bouton>{/if}
    <Bouton genre="principal" desactive={occupe} onclick={inviter}>Créer une invitation</Bouton>
  </div>
</Panneau>

<Panneau titre="Rejoindre un PC">
  <label for="colle">Colle ici l'invitation reçue</label>
  <textarea id="colle" class="code" rows="4" bind:value={colle}></textarea>
  <div class="actions">
    <Bouton desactive={occupe || colle.trim() === ''} onclick={appairer}>Appairer</Bouton>
  </div>
</Panneau>

<Panneau titre="PC appairés">
  {#if attente}<p role="status">En attente de l'accord sur l'autre PC…</p>{/if}
  {#if !etat || etat.appareils.length === 0}
    <p class="discret">Aucun pour l'instant.</p>
  {:else}
    <ul>
      {#each etat.appareils as appareil (appareil.cle)}
        <li>
          <span>
            <strong>{appareil.nom}</strong>
            <span class="discret">appairé le {jour(appareil.ajoute)}, <span class="code">{appareil.empreinte}</span></span>
          </span>
          <span class="actions">
            {#if appareil.joignable}
              <Bouton petit desactive={occupe || etat.session !== null} onclick={() => void connecter(appareil)}>
                Se connecter
              </Bouton>
              <Bouton petit genre="discret" desactive={occupe} onclick={() => void tester(appareil)}>
                Tester la liaison
              </Bouton>
            {/if}
            <Bouton petit genre="discret" desactive={occupe} onclick={() => (aOublier = appareil)}>Oublier</Bouton>
          </span>
        </li>
      {/each}
    </ul>
  {/if}
</Panneau>

{#if avantPareFeu}
  <Dialogue titre="Laisser tes autres PC te joindre ?" fermer={() => (avantPareFeu = null)}>
    <p>
      Pour que tes PC appairés te trouvent, Windows doit laisser entrer le port {PORT} (UDP) vers Aria Portail,
      <strong>sur les réseaux privés seulement</strong>. Rien d'autre n'est ouvert.
    </p>
    <p>
      Windows va te demander l'accord administrateur, pour cette seule règle. Si Windows classe ton réseau « Public »,
      la règle n'y servira pas : passe-le en « Privé ».
    </p>
    <p class="discret">Sans cette règle, ce PC ne peut pas être joint.</p>
    {#snippet pied()}
      <Bouton genre="discret" onclick={() => (avantPareFeu = null)}>Annuler</Bouton>
      <Bouton genre="discret" onclick={() => void suite(false)}>Continuer sans règle</Bouton>
      <Bouton genre="principal" onclick={() => void suite(true)}>Autoriser</Bouton>
    {/snippet}
  </Dialogue>
{/if}

{#if aOublier}
  {@const appareil = aOublier}
  <Dialogue titre="Oublier ce PC ?" fermer={() => (aOublier = null)}>
    <p><strong>{appareil.nom}</strong> devra présenter une nouvelle invitation pour revenir.</p>
    {#snippet pied()}
      <Bouton genre="discret" onclick={() => (aOublier = null)}>Annuler</Bouton>
      <Bouton genre="principal" onclick={() => void oublier(appareil)}>Oublier</Bouton>
    {/snippet}
  </Dialogue>
{/if}

<style>
  textarea {
    box-sizing: border-box;
    width: 100%;
    margin-top: 6px;
    padding: 8px 10px;
    border: 1px solid var(--ligne);
    background: var(--panneau);
    color: var(--texte);
    resize: vertical;
    word-break: break-all;
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 0;
    border-bottom: 1px solid var(--ligne);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
  }

  div.actions {
    margin-top: 16px;
  }

  .erreur {
    color: var(--rouge);
  }
</style>
