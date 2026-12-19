<script lang="ts">
  // Basit hash yönlendirici: her Tauri penceresi `index.html#/<tür>?<parametreler>` açar.
  import { onMount, type Component } from 'svelte';
  import { t } from './lib/i18n/index.svelte';
  import { initApp, app, applyTheme } from './lib/state.svelte';
  import { isTauri } from './lib/api';
  import Main from './windows/Main.svelte';

  const loaders: Record<string, () => Promise<{ default: Component }>> = {
    progress: () => import('./windows/Progress.svelte'),
    fileinfo: () => import('./windows/FileInfo.svelte'),
    complete: () => import('./windows/Complete.svelte'),
    addurl: () => import('./windows/AddUrl.svelte'),
    options: () => import('./windows/Options.svelte'),
    scheduler: () => import('./windows/Scheduler.svelte'),
    batch: () => import('./windows/Batch.svelte'),
    grabber: () => import('./windows/Grabber.svelte'),
    media: () => import('./windows/Media.svelte'),
    about: () => import('./windows/About.svelte'),
    wizard: () => import('./windows/Wizard.svelte'),
    properties: () => import('./windows/Properties.svelte'),
    links: () => import('./windows/Links.svelte'),
  };

  function routeOf(): string {
    const h = location.hash.replace(/^#\/?/, '');
    return h.split('?')[0] || 'main';
  }

  applyTheme((window as Window & { __IDC_THEME__?: string }).__IDC_THEME__ ?? 'system');
  let failed = $state(false);
  let slow = $state(false);
  $effect(() => {
    if (failed || (app.ready && View)) return;
    slow = false;
    const timer = setTimeout(() => { slow = true; }, 8000);
    return () => clearTimeout(timer);
  });
  let route = $state(routeOf());
  let View = $state<Component | null>(null);
  // Hash değişince bileşeni yeniden kurmak için anahtar.
  let key = $state(location.hash);

  async function load() {
    failed = false;
    route = routeOf();
    key = location.hash;
    if (route === 'main' || !loaders[route]) {
      View = Main;
    } else {
      View = (await loaders[route]()).default;
    }
  }

  function showError(error: unknown) {
    failed = true;
    console.error(error);
  }

  function openRoute() {
    void load().catch(showError);
  }

  onMount(() => {
    void initApp().catch(showError);
    openRoute();
    window.addEventListener('hashchange', openRoute);
    // Tauri'de tarayıcı bağlam menüsünü kapat (giriş alanları hariç).
    const ctx = (e: MouseEvent) => {
      if (isTauri && !(e.target as HTMLElement).closest('input, textarea')) e.preventDefault();
    };
    window.addEventListener('contextmenu', ctx);
    return () => {
      window.removeEventListener('hashchange', openRoute);
      window.removeEventListener('contextmenu', ctx);
    };
  });
</script>

{#if failed}
  <div class="startup" role="alert">
    {t('app.loadFailed')}
    <button onclick={() => location.reload()}>{t('app.retry')}</button>
  </div>
{:else if app.ready && View}
  {#key key}
    <View />
  {/key}
{:else}
  <div class="startup" role="status">
    {t('common.loading')}
    {#if slow}<button onclick={() => location.reload()}>{t('app.retry')}</button>{/if}
  </div>
{/if}

<style>
  .startup {
    display: flex;
    height: 100%;
    align-items: center;
    justify-content: center;
    gap: 12px;
    color: var(--text-dim);
  }
</style>
