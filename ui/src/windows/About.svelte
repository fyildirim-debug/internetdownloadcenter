<script lang="ts">
  // Hakkında penceresi.
  import { onMount } from 'svelte';
  import ToolIcon from '../lib/icons/ToolIcon.svelte';
  import { api, autoFit, closeWindow, EV, hashParams, on, setTitle } from '../lib/api';
  import { t } from '../lib/i18n/index.svelte';
  import type { AppInfo, UpdateInfo } from '../lib/types';

  let info = $state<AppInfo | null>(null);
  let up = $state<UpdateInfo | null>(null);
  let checking = $state(false);
  let checkFailed = $state(false);

  async function checkNow() {
    checking = true;
    checkFailed = false;
    try {
      up = await api.checkAppUpdate();
      checkFailed = up == null;
    } catch {
      checkFailed = true;
    } finally {
      checking = false;
    }
  }

  async function installNow() {
    try {
      await api.installAppUpdate();
    } catch (e) {
      if (up) up = { ...up, state: 'error', error: String(e) };
    }
  }

  onMount(() => autoFit(460, 200));
  onMount(() => {
    let off: (() => void) | undefined;
    on<UpdateInfo>(EV.update, (u) => (up = u)).then((f) => (off = f));
    return () => off?.();
  });
  onMount(async () => {
    setTitle(t('about.title'));
    info = await api.appInfo();
    up = await api.updateStatus().catch(() => null);
    if (hashParams().get('update') === '1') checkNow();
  });
</script>

<svelte:window onkeydown={(e) => (e.key === 'Escape' || e.key === 'Enter') && closeWindow()} />

<div class="window about">
  <div class="banner">
    <ToolIcon name="app" size={64} />
    <div>
      <div class="name">{t('app.name')}</div>
      <div class="ver">{t('about.version', { v: info?.version ?? '' })} — {info?.os ?? ''}</div>
    </div>
  </div>
  <p>{t('about.desc')}</p>
  <p class="dim">{t('about.author')}<br />{t('about.license')}<br />{t('about.credits')}</p>
  {#if info}<p class="small dim selectable">{info.dataDir}</p>{/if}
  <div class="update">
    {#if checking}
      <span>{t('about.upChecking')}</span>
    {:else if up && up.newer}
      {#if up.state === 'downloading'}
        <span>{t('about.upDownloading', { p: Math.round((up.progress ?? 0) * 100) })}</span>
      {:else if up.state === 'installing'}
        <span>{t('about.upInstalling')}</span>
      {:else}
        <span class="new">{t('about.upNew', { v: up.latest })}</span>
        {#if up.kind !== 'unknown'}
          <button class="primary small" onclick={installNow}>{t('about.upInstall')}</button>
        {:else}
          <a href={up.url} target="_blank" rel="noreferrer">{t('about.upPage')}</a>
        {/if}
      {/if}
    {:else if up && !up.newer}
      <span class="ok">{t('about.upLatest')}</span>
      <button class="small" onclick={checkNow}>{t('menu.help.update')}</button>
    {:else}
      {#if checkFailed}<span class="dim">{t('about.upFailed')}</span>{/if}
      <button class="small" onclick={checkNow}>{t('menu.help.update')}</button>
    {/if}
  </div>
  {#if up && up.state === 'error' && up.error}<p class="small err">{t('about.upError', { e: up.error })}</p>{/if}
  {#if up && up.newer && up.kind === 'unknown'}<p class="small dim">{t('about.upManual')}</p>{/if}
  <div class="grow"></div>
  <div class="buttons">
    <div class="left"><a href="https://github.com/fyildirim-debug/internetdownloadcenter" target="_blank" rel="noreferrer">github.com/fyildirim-debug/internetdownloadcenter</a></div>
    <button class="primary" onclick={closeWindow}>{t('common.ok')}</button>
  </div>
</div>

<style>
  .about {
    padding: 0 0 10px;
  }
  .about > :not(.banner) {
    margin-left: 16px;
    margin-right: 16px;
  }
  .banner {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 16px;
    background: linear-gradient(135deg, #0b4f9c, #2a83e0 60%, #5fb0ff);
    color: #fff;
  }
  .update {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 26px;
  }
  .update .new {
    font-weight: 600;
    color: #1565c0;
  }
  .update .ok {
    color: #2e7d32;
  }
  .err {
    color: #c62828;
  }
  .name {
    font-size: 18px;
    font-weight: 600;
  }
  .ver {
    opacity: 0.9;
    margin-top: 2px;
  }
  p {
    margin: 0;
    line-height: 1.5;
  }
</style>
