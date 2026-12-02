<script>
  import { fade, fly, scale } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import { app, setSetting } from '../lib/state.svelte.js';
  import { prettyKey } from '../lib/i18n.js';

  const t = $derived(app.t);
  const themes = [
    ['system', 'themeSystem', 'linear-gradient(90deg,#101014 50%,#f4f4f8 50%)'],
    ['dark', 'themeDark', '#16161d'],
    ['light', 'themeLight', '#f4f4f8'],
    ['aurora', 'themeAurora', 'linear-gradient(135deg,#061317,#2ee6c5)'],
    ['ember', 'themeEmber', 'linear-gradient(135deg,#120b09,#ff7a3d)'],
    ['sakura', 'themeSakura', 'linear-gradient(135deg,#fff5f8,#ff5c93)'],
  ];
  const kbd = (k) => `<span class="kbd">${prettyKey(k)}</span>`;
</script>

<div class="scrim" transition:fade={{ duration: 250 }}>
  <div class="card" in:scale={{ duration: 480, start: 0.92, easing: cubicOut }} out:scale={{ duration: 200, start: 0.96 }}>
    <div class="logo" in:fly={{ y: 12, duration: 500, delay: 120 }}><img src="/logo.svg" alt="" width="76" height="76" /></div>
    <h2 in:fly={{ y: 10, duration: 450, delay: 180 }}>{t('welcomeTitle')}</h2>
    <p class="muted" in:fly={{ y: 10, duration: 450, delay: 230 }}>{t('welcomeText')}</p>
    <ul>
      {#each [t('welcomeStep1', { clip: kbd(app.settings.hotkeyClip) }), t('welcomeStep2', { shot: kbd(app.settings.hotkeyScreenshot) }), t('welcomeStep3')] as step, i}
        <li in:fly={{ x: -14, duration: 420, delay: 300 + i * 80, easing: cubicOut }}><span class="n">{i + 1}</span><span>{@html step}</span></li>
      {/each}
    </ul>
    <div class="pick" in:fade={{ duration: 400, delay: 560 }}>
      <span class="faint">{t('pickTheme')}</span>
      <div class="sw">
        {#each themes as [id, key, bg]}
          <button class:on={app.settings.theme === id} title={t(key)} style="background:{bg}" onclick={() => setSetting({ theme: id })}></button>
        {/each}
      </div>
    </div>
    <button class="btn primary go" in:fly={{ y: 10, duration: 400, delay: 640 }} onclick={() => setSetting({ onboarded: true })}>{t('getStarted')}</button>
  </div>
</div>

<style>
  .scrim { position: fixed; inset: 0; z-index: 250; background: var(--scrim); backdrop-filter: blur(10px); display: grid; place-items: center; }
  .card {
    width: 480px; max-width: calc(100vw - 40px); padding: 34px 34px 28px; border-radius: 24px; background: var(--surface);
    border: 1px solid var(--border-2); box-shadow: var(--shadow-lg); text-align: center; position: relative; overflow: hidden;
  }
  .card::before { content: ''; position: absolute; inset: -40% -20% auto; height: 260px; background: radial-gradient(closest-side, var(--glow-1), transparent); pointer-events: none; }
  .logo { display: flex; justify-content: center; }
  .logo img { filter: drop-shadow(0 14px 28px rgb(0 0 0 / 0.35)); }
  h2 { margin: 16px 0 6px; font-size: 24px; letter-spacing: -0.3px; }
  p { margin: 0 auto 20px; max-width: 380px; }
  ul { list-style: none; margin: 0 0 22px; padding: 0; display: flex; flex-direction: column; gap: 8px; text-align: left; }
  li { display: flex; align-items: center; gap: 12px; padding: 10px 12px; border-radius: 12px; background: var(--surface-2); border: 1px solid var(--border); }
  .n { width: 24px; height: 24px; border-radius: 8px; display: grid; place-items: center; background: var(--grad); color: var(--on-accent); font-weight: 800; font-size: 12px; flex: none; }
  .pick { display: flex; align-items: center; justify-content: space-between; margin-bottom: 20px; }
  .sw { display: flex; gap: 8px; }
  .sw button { width: 28px; height: 28px; border-radius: 50%; border: 2px solid var(--border-2); transition: transform 220ms var(--spring); }
  .sw button:hover { transform: scale(1.15); }
  .sw button.on { box-shadow: 0 0 0 2px var(--surface), 0 0 0 4px var(--accent); }
  .go { width: 100%; height: 44px; font-size: 15px; }
</style>
