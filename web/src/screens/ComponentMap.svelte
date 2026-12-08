<script>
  import { onMount } from 'svelte';
  import { api } from '../api.js';
  import { href } from '../router.js';

  let { ch } = $props();

  let data = $state(null);
  let error = $state('');
  let loading = $state(false);

  async function load(all) {
    loading = true;
    error = '';
    try {
      data = await api.component(ch, all);
    } catch (e) {
      error = e.message;
    } finally {
      loading = false;
    }
  }

  onMount(() => load(false));
</script>

<p class="back"><button class="btn link" onclick={() => history.back()}>← Quay lại</button></p>

{#if error}
  <p class="error">{error}</p>
{:else if !data}
  <p class="muted">Đang tải…</p>
{:else}
  <section class="head">
    <div class="comp ja">{data.component}</div>
    <div>
      <h1>Bản đồ thành phần {data.component}</h1>
      <p class="muted small">
        {data.total} chữ chứa thành phần này.
        {#if !data.showing_all}
          Đang hiện {data.cells.length} chữ jōyō hoặc có trong từ JLPT.
        {/if}
      </p>
      {#if data.has_kanji_page}
        <a class="small" href={href('kanji', data.component)}>Xem màn hình chữ {data.component}</a>
      {/if}
    </div>
  </section>

  <div class="grid">
    {#each data.cells as c (c.ch)}
      <a class="cell" class:dim={!c.priority} href={href('kanji', c.ch)}>
        <span class="ch ja">{c.ch}</span>
        <span class="hv">{c.han_viet[0] ?? '—'}</span>
        <span class="mean">{c.meaning ?? ''}</span>
      </a>
    {/each}
  </div>

  {#if !data.showing_all && data.total > data.cells.length}
    <button class="btn block more" disabled={loading} onclick={() => load(true)}>
      Xem tất cả ({data.total} chữ)
    </button>
  {/if}
{/if}

<style>
  .back {
    margin: 0 0 8px;
  }
  .head {
    display: flex;
    gap: 14px;
    align-items: center;
    margin-bottom: 12px;
  }
  .head h1 {
    font-size: 1.2rem;
    margin: 0 0 4px;
  }
  .head p {
    margin: 0 0 4px;
  }
  .comp {
    font-size: 3.5rem;
    line-height: 1;
    min-width: 72px;
    text-align: center;
    background: var(--card);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    padding: 8px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(84px, 1fr));
    gap: 8px;
  }
  .cell {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    padding: 8px 4px;
    background: var(--card);
    border: 1px solid var(--line);
    border-radius: 12px;
    text-decoration: none;
    color: var(--text);
    min-height: 96px;
    overflow: hidden;
  }
  .cell.dim {
    opacity: 0.7;
  }
  .ch {
    font-size: 2rem;
    line-height: 1.1;
  }
  .hv {
    font-size: 0.8rem;
    font-weight: 700;
    color: var(--theme);
    text-transform: uppercase;
  }
  .mean {
    font-size: 0.7rem;
    color: var(--muted);
    text-align: center;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .more {
    margin-top: 14px;
  }
</style>
