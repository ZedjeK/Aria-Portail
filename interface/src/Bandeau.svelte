<!--
  Le bandeau d'une session reçue : il reste au premier plan, nomme le PC connecté et coupe d'un clic. La session ne
  commence qu'une fois qu'il s'est déclaré affiché.
-->
<script lang="ts">
  import { Bouton, messageErreur } from 'aria-interface';
  import { bandeauPret, couperSession, visiteur } from './api';

  let nom = $state('');
  let controle = $state(false);
  let erreur = $state('');

  async function couper() {
    try {
      await couperSession();
    } catch (e: unknown) {
      erreur = messageErreur(e);
    }
  }

  $effect(() => {
    visiteur()
      .then((v) => {
        nom = v?.nom ?? '';
        controle = v?.controle ?? false;
      })
      .then(() => bandeauPret())
      .catch((e: unknown) => (erreur = messageErreur(e)));
  });
</script>

<div class="bandeau" data-tauri-drag-region role="status">
  <span class="texte" data-tauri-drag-region>
    {#if erreur}{erreur}{:else}<strong>{nom || 'Un PC appairé'}</strong>
      {controle ? 'contrôle ce PC' : 'voit ce PC'}{/if}
  </span>
  <Bouton genre="principal" petit onclick={() => void couper()}>Couper</Bouton>
</div>

<style>
  .bandeau {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    box-sizing: border-box;
    height: 100vh;
    padding: 0 14px;
    border: 2px solid var(--orange);
    overflow: hidden;
    cursor: move;
    user-select: none;
  }

  .texte {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
</style>
