<!--
  L'écran de l'autre PC pendant une session : les images arrivent du cœur, WebCodecs les décode, le canvas les montre.
  « Taille réelle » : un point de l'image par point de ton écran, pour lire le texte fin.
-->
<script lang="ts">
  import { Bouton, Panneau, messageErreur } from 'aria-interface';
  import { couperSession, imageAffichee, mesurerSession, regarder, saisir, type Mesure } from '../api';
  import { codecH264, lireMessage } from '../flux';
  import { texteMesure } from '../mesure';
  import { portail } from '../portail.svelte';
  import { bouton, empiler, frappe, molette, position, relache, texte, type Entree } from '../saisie';

  interface Props {
    signaler: (texte: string, erreur?: boolean) => void;
  }

  let { signaler }: Props = $props();

  let toile = $state<HTMLCanvasElement | null>(null);
  let reelle = $state(false);
  let largeur = $state(0);
  let souci = $state('');
  let reservee = $state(false);
  let champ = $state<HTMLTextAreaElement | null>(null);
  let mesureVisible = $state(true);
  let mesure = $state.raw<Mesure | null>(null);

  const nom = $derived(portail.etat?.session?.nom ?? '');
  const controle = $derived(portail.etat?.session?.controle ?? false);

  /** Les gestes en attente de départ ; ils partent une fois par image affichée, dans l'ordre. */
  let file: Entree[] = [];
  let prevu = false;
  let envoi: Promise<void> = Promise.resolve();
  /** La taille d'un paquet accepté par le cœur. */
  const PAQUET = 64;

  function partir() {
    prevu = false;
    const lot = file;
    file = [];
    for (let i = 0; i < lot.length; i += PAQUET) {
      const paquet = lot.slice(i, i + PAQUET);
      envoi = envoi.then(() => saisir(paquet)).catch((e: unknown) => void (souci = messageErreur(e)));
    }
  }

  function jouer(...entrees: Entree[]) {
    if (!controle || entrees.length === 0) return;
    file = empiler(file, entrees);
    if (!prevu) {
      prevu = true;
      requestAnimationFrame(partir);
    }
  }

  /** La souris sur l'image : position, boutons et molette. */
  function souris(cible: HTMLCanvasElement) {
    const ici = (e: PointerEvent) => position(e.offsetX, e.offsetY, cible.clientWidth, cible.clientHeight);
    const bouger = (e: PointerEvent) => jouer(ici(e));
    const enfoncer = (e: PointerEvent) => {
      const b = bouton(e.button);
      if (!controle || b === null) return;
      e.preventDefault();
      cible.setPointerCapture(e.pointerId);
      champ?.focus();
      jouer(ici(e), { genre: 'bouton', bouton: b, enfonce: true });
    };
    const lacher = (e: PointerEvent) => {
      const b = bouton(e.button);
      if (b !== null) jouer(ici(e), { genre: 'bouton', bouton: b, enfonce: false });
    };
    const rouler = (e: WheelEvent) => {
      if (!controle) return;
      e.preventDefault();
      const cran = molette(e.deltaX, e.deltaY);
      if (cran) jouer(cran);
    };
    const taire = (e: Event) => {
      if (controle) e.preventDefault();
    };
    cible.addEventListener('pointermove', bouger);
    cible.addEventListener('pointerdown', enfoncer);
    cible.addEventListener('pointerup', lacher);
    cible.addEventListener('wheel', rouler, { passive: false });
    cible.addEventListener('contextmenu', taire);
    return () => {
      cible.removeEventListener('pointermove', bouger);
      cible.removeEventListener('pointerdown', enfoncer);
      cible.removeEventListener('pointerup', lacher);
      cible.removeEventListener('wheel', rouler);
      cible.removeEventListener('contextmenu', taire);
      jouer({ genre: 'relacher' });
      partir();
    };
  }

  function enfoncee(e: KeyboardEvent) {
    if (e.isComposing) return;
    const effet = frappe({
      key: e.key,
      ctrlKey: e.ctrlKey,
      altKey: e.altKey,
      metaKey: e.metaKey,
      altGraph: e.getModifierState('AltGraph'),
    });
    if (effet.empecher) e.preventDefault();
    jouer(...effet.entrees);
  }

  /** Les caractères composés (accents, touches mortes, AltGr) sortent du champ, qu'on vide aussitôt. */
  function compose(e: Event) {
    // Pendant une composition (IME), on attend sa fin ; une saisie d'accessibilité arrive en simple événement.
    if ((e instanceof InputEvent && e.isComposing) || !(e.target instanceof HTMLTextAreaElement)) return;
    jouer(...texte(e.target.value));
    e.target.value = '';
  }

  function finComposition(e: CompositionEvent) {
    if (!(e.target instanceof HTMLTextAreaElement)) return;
    jouer(...texte(e.target.value));
    e.target.value = '';
  }

  $effect(() => {
    const cible = toile;
    const dessin = cible?.getContext('2d');
    if (!cible || !dessin) return;
    let decodeur: VideoDecoder | null = null;
    let numero = 0;
    let fini = false;
    /** La question de délai que portera la prochaine image décodée. */
    let aPorter: number | null = null;
    /** Le rang de décodage de l'image qui répond, et sa question. */
    let attendue: { rang: number; sonde: number } | null = null;

    const accuser = (sonde: number | null = null) => {
      imageAffichee(sonde).catch((e: unknown) => (souci = messageErreur(e)));
    };

    function creer(codec: string): VideoDecoder {
      const nouveau = new VideoDecoder({
        output(trame) {
          if (cible && cible.width !== trame.displayWidth) {
            cible.width = trame.displayWidth;
            cible.height = trame.displayHeight;
            largeur = trame.displayWidth;
          }
          dessin?.drawImage(trame, 0, 0);
          let sonde: number | null = null;
          if (attendue && trame.timestamp >= attendue.rang) {
            sonde = attendue.sonde;
            attendue = null;
          }
          trame.close();
          accuser(sonde);
        },
        error(e) {
          souci = `l'image ne se décode pas : ${e.message}`;
          decodeur = null;
          // Repartir d'une image complète.
          brancher();
        },
      });
      nouveau.configure({ codec, optimizeForLatency: true });
      return nouveau;
    }

    function recevoir(recu: ArrayBuffer) {
      if (fini) return;
      const message = lireMessage(recu);
      if (message?.genre === 'reservee') {
        reservee = message.oui;
        accuser();
        return;
      }
      if (message?.genre === 'erreur') {
        souci = message.texte;
        return;
      }
      if (message?.genre === 'sonde') {
        aPorter = message.numero;
        return;
      }
      if (message?.genre !== 'image') return;
      if (!decodeur) {
        const codec = message.cle ? codecH264(message.octets) : null;
        if (!codec) {
          accuser();
          return;
        }
        decodeur = creer(codec);
        souci = '';
      }
      numero += 1;
      if (aPorter !== null) {
        attendue = { rang: numero, sonde: aPorter };
        aPorter = null;
      }
      decodeur.decode(
        new EncodedVideoChunk({ type: message.cle ? 'key' : 'delta', timestamp: numero, data: message.octets }),
      );
    }

    function brancher() {
      regarder(recevoir).catch((e: unknown) => (souci = messageErreur(e)));
    }

    brancher();
    return () => {
      fini = true;
      if (decodeur && decodeur.state !== 'closed') decodeur.close();
    };
  });

  /** La mesure attend la première image : le démarrage de la session n'est pas un délai d'affichage. */
  const aMesurer = $derived(mesureVisible && largeur > 0);

  // Une fois par seconde tant que la mesure est affichée : masquée, plus rien n'est mesuré.
  $effect(() => {
    if (!aMesurer) return;
    const relever = () => {
      mesurerSession()
        .then((m) => (mesure = m))
        .catch((e: unknown) => (souci = messageErreur(e)));
    };
    relever();
    const horloge = setInterval(relever, 1000);
    return () => {
      clearInterval(horloge);
      mesure = null;
    };
  });

  async function couper() {
    try {
      await couperSession();
      signaler('Session coupée.');
    } catch (e: unknown) {
      signaler(messageErreur(e), true);
    }
    await portail.relire();
  }

  const largeurReelle = $derived(reelle && largeur > 0 ? `${largeur / window.devicePixelRatio}px` : '100%');
</script>

<Panneau titre="Écran de {nom}">
  <div class="actions">
    <Bouton petit onclick={() => (reelle = !reelle)}>{reelle ? 'Ajuster à la fenêtre' : 'Taille réelle'}</Bouton>
    <Bouton petit genre="discret" onclick={() => (mesureVisible = !mesureVisible)}>
      {mesureVisible ? 'Masquer la mesure' : 'Afficher la mesure'}
    </Bouton>
    <Bouton petit genre="principal" onclick={() => void couper()}>Couper</Bouton>
  </div>
  {#if souci}<p class="erreur" role="alert">{souci}</p>{/if}
  {#if largeur === 0 && !souci}<p role="status">En attente de la première image…</p>{/if}
  <p class="discret">
    {controle ? 'Tu contrôles ce PC : clique sur l’image pour taper au clavier.' : 'Tu vois ce PC, sans le contrôler.'}
  </p>
  {#if mesureVisible}<p class="discret mesure">{texteMesure(mesure)}</p>{/if}
  {#if reservee}
    <p class="erreur" role="alert">
      La fenêtre active là-bas est lancée en administrateur : Windows y ignore ta souris et ton clavier.
    </p>
  {/if}
  <div class="cadre">
    <canvas bind:this={toile} style:width={largeurReelle} aria-label="Écran de {nom}" {@attach souris}></canvas>
  </div>
  {#if controle}
    <textarea
      bind:this={champ}
      class="clavier"
      aria-label="Clavier de {nom}"
      autocomplete="off"
      spellcheck="false"
      onkeydown={enfoncee}
      onkeyup={(e) => jouer(...relache(e.key))}
      oninput={compose}
      oncompositionend={finComposition}
      onblur={() => jouer({ genre: 'relacher' })}></textarea>
  {/if}
</Panneau>

<style>
  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
  }

  /* Des chiffres de même largeur : la ligne ne tremble pas à chaque seconde. */
  .mesure {
    font-variant-numeric: tabular-nums;
  }

  .cadre {
    margin-top: 10px;
    max-height: 75vh;
    overflow: auto;
  }

  canvas {
    display: block;
    height: auto;
    touch-action: none;
  }

  /* Invisible mais présent : il reçoit le clavier et compose les accents. */
  .clavier {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
    padding: 0;
    border: 0;
  }

  .erreur {
    color: var(--rouge);
  }
</style>
