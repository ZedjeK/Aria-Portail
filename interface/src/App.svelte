<!--
  La fenêtre d'Aria Portail : le socle (Fenetre) apporte le menu latéral, le décor, la barre de titre, le bandeau
  de mise à jour, le Journal et les Paramètres ; l'appli donne son logo, ses familles de pages, ses pastilles d'état
  et ses pages.
-->
<script lang="ts">
  import { Fenetre, type Famille, type MotifFond, type Pastille } from 'aria-interface';
  import logo from './logo.svg';
  import Accueil from './pages/Accueil.svelte';
  import DemandeRecue from './pages/DemandeRecue.svelte';
  import { portail } from './portail.svelte';

  const familles: Famille[] = [{ titre: 'Travail', pages: [{ id: 'accueil', titre: 'Mes PC' }] }];

  $effect(() => portail.suivre());

  // Le fond de la fiche : des paquets lumineux qui vont d'un écran à l'autre.
  const motif: MotifFond = ({ contexte, x, y, taille, couleur }) => {
    contexte.fillStyle = couleur;
    for (let i = 0; i < 4; i += 1) {
      contexte.globalAlpha = 0.6 - i * 0.14;
      contexte.fillRect(x - i * taille * 3, y, taille * 2, taille);
    }
  };

  const pastilles: Pastille[] = $derived([
    {
      nom: 'Réception',
      detail: portail.etat?.reception ? 'ouverte' : 'fermée',
      ton: portail.etat?.reception ? 'actif' : 'repos',
    },
    {
      nom: 'Session',
      detail: portail.etat?.session?.nom ?? 'aucune',
      ton: portail.etat?.session ? 'attention' : 'repos',
    },
  ]);
</script>

<Fenetre {logo} {familles} {pastilles} {motif}>
  {#snippet contenu(page, outils)}
    {#if page === 'accueil'}
      <Accueil identite={outils.identite} signaler={outils.signaler} />
    {/if}
    <DemandeRecue signaler={outils.signaler} />
  {/snippet}
</Fenetre>
