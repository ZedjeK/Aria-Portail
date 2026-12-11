<!-- La demande d'un autre PC, posée sur la page quelle qu'elle soit. Échap refuse. -->
<script lang="ts">
  import { Bouton, Dialogue, messageErreur } from 'aria-interface';
  import { repondreDemande } from '../api';
  import { portail } from '../portail.svelte';

  interface Props {
    signaler: (texte: string, erreur?: boolean) => void;
  }

  let { signaler }: Props = $props();
  const demande = $derived(portail.etat?.demande ?? null);

  async function repondre(numero: number, accepte: boolean, controle = false) {
    try {
      await repondreDemande(numero, accepte, controle);
      signaler(accepte ? 'Demande acceptée.' : 'Demande refusée.');
    } catch (e: unknown) {
      signaler(messageErreur(e), true);
    }
    await portail.relire();
  }
</script>

{#if demande}
  <Dialogue
    titre={demande.genre === 'session' ? 'Ouvrir une session ?' : "Un PC demande à s'appairer"}
    fermer={() => void repondre(demande.numero, false)}
  >
    {#if demande.genre === 'session'}
      <p>
        <strong>{demande.nom}</strong> veut ouvrir une session sur ce PC. Un bandeau restera affiché tant qu'elle dure,
        avec un bouton pour couper.
      </p>
      <p>
        « Voir seulement » montre ton écran. « Accepter le contrôle » donne aussi ta souris et ton clavier : la personne
        pourra faire tout ce que tu peux faire.
      </p>
    {:else}
      <p>
        <strong>{demande.nom}</strong> a présenté ton invitation. Accepte seulement si tu l'attends : une fois appairé,
        ce PC sera reconnu sans nouvelle invitation.
      </p>
    {/if}
    <p class="discret">Empreinte de sa clé : <span class="code">{demande.empreinte}</span></p>
    {#snippet pied()}
      <Bouton genre="discret" onclick={() => void repondre(demande.numero, false)}>Refuser</Bouton>
      {#if demande.genre === 'session'}
        <Bouton onclick={() => void repondre(demande.numero, true)}>Voir seulement</Bouton>
        <Bouton genre="principal" onclick={() => void repondre(demande.numero, true, true)}>Accepter le contrôle</Bouton>
      {:else}
        <Bouton genre="principal" onclick={() => void repondre(demande.numero, true)}>Accepter</Bouton>
      {/if}
    {/snippet}
  </Dialogue>
{/if}
