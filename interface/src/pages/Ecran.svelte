<!--
  L'écran de l'autre PC pendant une session : les images arrivent du cœur, WebCodecs les décode, le canvas les montre.
  « Taille réelle » : un point de l'image par point de ton écran, pour lire le texte fin.
-->
<script lang="ts">
  import { Bouton, Panneau, messageErreur } from 'aria-interface';
  import { couperSession, imageAffichee, regarder } from '../api';
  import { codecH264, lireMessage } from '../flux';
  import { portail } from '../portail.svelte';

  interface Props {
    signaler: (texte: string, erreur?: boolean) => void;
  }

  let { signaler }: Props = $props();

  let toile = $state<HTMLCanvasElement | null>(null);
  let reelle = $state(false);
  let largeur = $state(0);
  let souci = $state('');

  const nom = $derived(portail.etat?.session?.nom ?? '');

  $effect(() => {
    const cible = toile;
    const dessin = cible?.getContext('2d');
    if (!cible || !dessin) return;
    let decodeur: VideoDecoder | null = null;
    let numero = 0;
    let fini = false;

    const accuser = () => {
      imageAffichee().catch((e: unknown) => (souci = messageErreur(e)));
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
          trame.close();
          accuser();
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
      if (message?.genre === 'erreur') {
        souci = message.texte;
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
    <Bouton petit genre="principal" onclick={() => void couper()}>Couper</Bouton>
  </div>
  {#if souci}<p class="erreur" role="alert">{souci}</p>{/if}
  {#if largeur === 0 && !souci}<p role="status">En attente de la première image…</p>{/if}
  <div class="cadre">
    <canvas bind:this={toile} style:width={largeurReelle} aria-label="Écran de {nom}"></canvas>
  </div>
</Panneau>

<style>
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }

  .cadre {
    margin-top: 10px;
    max-height: 75vh;
    overflow: auto;
  }

  canvas {
    display: block;
    height: auto;
  }

  .erreur {
    color: var(--rouge);
  }
</style>
