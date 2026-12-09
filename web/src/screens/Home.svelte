<script>
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api } from '../api.js';
  import { href } from '../router.js';
  import OriginBadge from '../components/OriginBadge.svelte';

  let summary = $state(null);
  let suggestions = $state([]);
  let error = $state('');
  let lookup = $state('');

  onMount(async () => {
    try {
      summary = await api.summary();
    } catch (e) {
      error = e.message;
    }
    try {
      suggestions = (await api.kanjiSuggestions()).suggestions;
    } catch {
      // Gợi ý kanji không bắt buộc cho màn hình chính.
    }
  });

  function openKanji(event) {
    event.preventDefault();
    const ch = [...lookup.trim()][0];
    if (ch) location.hash = href('kanji', ch);
  }
</script>

<a class="btn primary block quick" href="#/quick">
  <span>Bắt đầu 5 phút</span>
  <span class="small sub">{brand.features.quick}</span>
</a>

<section class="hero">
  <img src="/brand/icon-192.png" alt="" width="56" height="56" />
  <div>
    <h1>{brand.appName}</h1>
    <p class="muted">{brand.slogan}</p>
  </div>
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
  <div class="two">
    <a class="btn block" href="#/review">Ôn tập</a>
    <a class="btn block" href="#/lessons">Bài học</a>
    <a class="btn block" href="#/grammar">Ngữ pháp</a>
    <a class="btn block" href="#/reading">Đọc hiểu</a>
    <a class="btn block" href="#/documents">Tài liệu</a>
    <a class="btn block" href="#/profile">Hồ sơ</a>
  </div>
</section>

{#if suggestions.length}
  <h2>Chữ Hán gợi ý học tiếp</h2>
  <p class="muted small">Theo nhóm chung thành phần với chữ đã học; bấm vào chữ rồi chọn «Luyện tập chữ này».</p>
  <ul class="sugg">
    {#each suggestions.slice(0, 6) as g (g.ch)}
      <li>
        <a class="chip ja" href={href('kanji', g.ch)}>{g.ch}</a>
        <div>
          <div>
            {#if g.han_viet.length}<strong class="hv">{g.han_viet.join(', ')}</strong>
              <OriginBadge origin={g.han_viet_origin} aiLabel="AI điền" />{/if}
            {#if g.meaning}<span class="muted"> · {g.meaning}</span>{/if}
          </div>
          <div class="muted small">{g.reason}</div>
        </div>
      </li>
    {/each}
  </ul>
{/if}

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
  .quick {
    flex-direction: column;
    min-height: 72px;
    font-size: 1.25rem;
    gap: 2px;
    background: var(--theme);
  }
  .quick .sub {
    font-weight: 500;
    opacity: 0.85;
  }
  .hero {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 16px 0;
  }
  .hero h1 {
    margin: 0;
    font-size: 1.3rem;
  }
  .hero p {
    margin: 0;
  }
  .hero img {
    border-radius: 14px;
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
  .two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  .sugg {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 8px;
  }
  .sugg li {
    display: flex;
    gap: 12px;
    align-items: center;
    background: var(--card);
    border: 1px solid var(--line);
    border-radius: 12px;
    padding: 8px 10px;
  }
  .hv {
    color: var(--theme);
    text-transform: uppercase;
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
