<script>
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api } from '../api.js';
  import { href } from '../router.js';

  let summary = $state(null);
  let error = $state('');
  let lookup = $state('');

  onMount(async () => {
    try {
      summary = await api.summary();
    } catch (e) {
      error = e.message;
    }
  });

  function openKanji(event) {
    event.preventDefault();
    const ch = [...lookup.trim()][0];
    if (ch) location.hash = href('kanji', ch);
  }
</script>

<section class="hero">
  <img src="/brand/icon-192.png" alt="" width="72" height="72" />
  <h1>{brand.appName}</h1>
  <p class="muted">{brand.slogan}</p>
</section>

{#if error}
  <p class="error">{error}</p>
{/if}

<section class="card today">
  {#if summary}
    <div class="stats">
      <div>
        <strong>{summary.due_now}</strong>
        <span class="muted small">thẻ đến hạn</span>
      </div>
      <div>
        <strong>{summary.new_today}/{summary.new_limit}</strong>
        <span class="muted small">từ mới hôm nay</span>
      </div>
      <div>
        <strong>{summary.new_available}</strong>
        <span class="muted small">từ N5 chưa học</span>
      </div>
    </div>
    {#if summary.n5_common_total === 0}
      <p class="muted small">
        Kho chưa có từ N5. Xem trang <a href="#/sources">Nguồn dữ liệu</a> để biết dữ liệu gốc đã nạp chưa.
      </p>
    {/if}
  {:else if !error}
    <p class="muted">Đang tải…</p>
  {/if}
  <a class="btn primary block" href="#/review">Bắt đầu ôn từ N5</a>
</section>

<h2>Tra chữ Hán</h2>
<form class="lookup" onsubmit={openKanji}>
  <input
    class="ja"
    bind:value={lookup}
    placeholder="Nhập một chữ, ví dụ 学"
    maxlength="4"
    autocomplete="off"
    aria-label="Chữ Hán cần tra"
  />
  <button class="btn" type="submit">Mở</button>
</form>

<p class="small">
  Bản đồ thành phần:
  {#each ['木', '亻', '口', '氵'] as part (part)}
    <a class="ja part" href={href('component', part)}>{part}</a>
  {/each}
</p>

<style>
  .hero {
    text-align: center;
    padding: 8px 0 16px;
  }
  .hero h1 {
    margin: 8px 0 4px;
    font-size: 1.6rem;
  }
  .hero p {
    margin: 0;
  }
  .hero img {
    border-radius: 18px;
  }
  .today {
    display: grid;
    gap: 14px;
  }
  .stats {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 8px;
    text-align: center;
  }
  .stats strong {
    display: block;
    font-size: 1.5rem;
  }
  .lookup {
    display: flex;
    gap: 8px;
  }
  .lookup input {
    flex: 1;
    min-height: 48px;
    padding: 0 12px;
    font-size: 1.2rem;
    border: 1px solid var(--line);
    border-radius: 12px;
  }
  .part {
    display: inline-block;
    margin: 0 6px;
    font-size: 1.3rem;
    text-decoration: none;
  }
</style>
