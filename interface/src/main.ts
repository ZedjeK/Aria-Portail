// Point d'entrée de l'interface d'Aria Portail : le socle (aria-interface) charge les polices et le thème, puis montre
// la vue de la fenêtre : celle de l'appli (App.svelte) dans la fenêtre principale, le bandeau de session dans la
// sienne, et les vues du socle dans les autres.
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { demarrer } from 'aria-interface';
import App from './App.svelte';
import Bandeau from './Bandeau.svelte';

export default demarrer(getCurrentWebview().label === 'bandeau' ? Bandeau : App);
