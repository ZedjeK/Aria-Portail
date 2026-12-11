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

  async function repondre(numero: number, accepte: boolean) {
    try {
      await repondreDemande(numero, accepte);
      signaler(accepte ? 'PC accepté.' : 'Demande refusée.');
    } catch (e: unknown) {
      signaler(messageErreur(e), true);
    }
    await portail.relire();
  }
</script>

{#if demande}
  <Dialogue titre="Un PC demande à s'appairer" fermer={() => void repondre(demande.numero, false)}>
    <p>
      <strong>{demande.nom}</strong> a présenté ton invitation. Accepte seulement si tu l'attends : une fois appairé, ce
      PC sera reconnu sans nouvelle invitation.
    </p>
    <p class="discret">Empreinte de sa clé : <span class="code">{demande.empreinte}</span></p>
    {#snippet pied()}
      <Bouton genre="discret" onclick={() => void repondre(demande.numero, false)}>Refuser</Bouton>
      <Bouton genre="principal" onclick={() => void repondre(demande.numero, true)}>Accepter</Bouton>
    {/snippet}
  </Dialogue>
{/if}
