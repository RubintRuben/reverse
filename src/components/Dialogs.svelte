<script>
  import Dialog from './ui/Dialog.svelte';
  import { app } from '../lib/state.svelte.js';
  import { doRename, doDelete } from '../lib/actions.js';

  const d = $derived(app.dialog);
  let input = $state();
  $effect(() => {
    if (d?.type === 'rename' && input) {
      input.focus();
      input.select();
    }
  });
  const close = () => (app.dialog = null);
  async function confirm() {
    const cur = app.dialog;
    close();
    if (cur.type === 'rename' && cur.value.trim()) await doRename(cur.item, cur.value.trim());
    if (cur.type === 'delete') {
      await doDelete(cur.ids);
      cur.after?.();
    }
  }
</script>

{#if d?.type === 'rename'}
  <Dialog title={app.t('rename')} onclose={close}>
    <input class="input" bind:this={input} bind:value={app.dialog.value} onkeydown={(e) => e.key === 'Enter' && confirm()} />
    {#snippet actions()}
      <button class="btn ghost" onclick={close}>{app.t('cancel')}</button>
      <button class="btn primary" onclick={confirm}>{app.t('rename')}</button>
    {/snippet}
  </Dialog>
{:else if d?.type === 'delete'}
  <Dialog title={app.t('delete')} onclose={close}>
    {app.t('deleteConfirm', { n: d.ids.length })}
    {#snippet actions()}
      <button class="btn ghost" onclick={close}>{app.t('cancel')}</button>
      <button class="btn danger solid" onclick={confirm}>{app.t('delete')}</button>
    {/snippet}
  </Dialog>
{/if}
