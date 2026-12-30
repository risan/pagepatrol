import { createApp, type App as VueApp } from 'vue';
import App from '../App.vue';
import { router } from '../router';

let app: VueApp | undefined;

export async function openApp(path: string): Promise<void> {
  closeApp();
  const host = document.createElement('div');
  document.body.replaceChildren(host);
  app = createApp(App).use(router);
  await router.push(path);
  app.mount(host);
}

export function closeApp(): void {
  app?.unmount();
  app = undefined;
  document.body.replaceChildren();
}
