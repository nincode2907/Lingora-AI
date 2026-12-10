<script>
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api } from '../api.js';
  import { href } from '../router.js';
  import OriginBadge from '../components/OriginBadge.svelte';
  import { surveyUnfinished } from '../onboarding.js';
  import { clampPercent, dayLevel, goalHint, LEVELS } from '../daily-goal.js';

  let summary = $state(null);
  let suggestions = $state([]);
  let error = $state('');
  let lookup = $state('');
  let today = $state(null);
  let extraBusy = $state(false);
  let extraNote = $state('');

  onMount(async () => {
    try {
      summary = await api.summary();
    } catch (e) {
      error = e.message;
    }
    await loadToday();
    try {
      suggestions = (await api.kanjiSuggestions()).suggestions;
    } catch {
      // Gợi ý kanji không bắt buộc cho màn hình chính.
    }
  });

  async function loadToday() {
    try {
      today = await api.today();
    } catch (e) {
      error = e.message;
    }
  }

  // «Học thêm»: thêm một lô thẻ mới cho hôm nay; ngày dự kiến đạt mục tiêu tính lại ở màn lộ trình.
  async function learnMore() {
    extraBusy = true;
    extraNote = '';
    try {
      const r = await api.planExtra();
      extraNote = r.message || (r.added > 0 ? `Đã thêm ${r.added} mục mới cho hôm nay.` : 'Hiện chưa có thêm mục mới phù hợp.');
      await loadToday();
      summary = await api.summary();
    } catch (e) {
      extraNote = e.message;
    } finally {
      extraBusy = false;
    }
  }

  // Nhãn «Học thêm» theo mức đã ghi ở máy chủ (đã trả lời thêm sau khi đạt mục tiêu), không theo việc
  // đã bấm nút: bấm xong mà chưa học thẻ nào thì vẫn là «Đạt mục tiêu».
  const level = $derived(today ? dayLevel(today.levels, today.extra === true) : 'none');

  const surveyOpen = $derived(surveyUnfinished(today));

  function openKanji(event) {
    event.preventDefault();
    const ch = [...lookup.trim()][0];
    if (ch) location.hash = href('kanji', ch);
  }
</script>

<section class="hero">
  <img src="/brand/icon-192.png" alt="" width="56" height="56" />
  <div>
    <h1>{brand.appName}</h1>
    <p class="muted">{brand.slogan}</p>
  </div>
</section>

{#if surveyOpen}
  <a class="btn primary block survey" href="#/onboarding">
    {today.has_goal ? 'Làm tiếp khảo sát' : 'Làm khảo sát để có lộ trình'}
  </a>
{/if}

<a class="btn primary block quick" href="#/quick">
  <span>Bắt đầu 5 phút</span>
  <span class="small sub">{brand.features.quick}</span>
</a>

{#if error}
  <p class="error">{error}</p>
{/if}

<!-- Laptop: mục tiêu, số liệu và lối tắt bên trái; chữ Hán gợi ý và tra chữ bên phải. -->
<div class="split">
  <div>
    {#if today}
      <section class="card goalbar" aria-label="Mục tiêu hôm nay">
        <div class="row">
          <strong>Mục tiêu hôm nay{#if today.goal_label} · {today.goal_label}{/if}</strong>
          <span class="badge tone-{LEVELS[level].tone}">{LEVELS[level].label}</span>
        </div>
        <div
          class="meter"
          role="progressbar"
          aria-valuemin="0"
          aria-valuemax="100"
          aria-valuenow={clampPercent(today.fill_percent)}
        >
          <div class="fill" style:width="{clampPercent(today.fill_percent)}%"></div>
        </div>
        <p class="muted small">{goalHint(today)}</p>

        {#if today.blocks.length}
          <ul class="blocks">
            {#each today.blocks as b (b.key)}
              <li class:done={b.done}>
                <a href={b.link}>
                  <span class="title">{b.done ? '✓ ' : ''}{b.title}</span>
                  <span class="muted small">
                    {b.done_count}/{b.total}{#if !b.done} · khoảng {b.minutes} phút{/if}{#if !b.required} · không bắt buộc{/if}
                  </span>
                </a>
              </li>
            {/each}
          </ul>
        {/if}

        {#each today.warnings as w (w)}
          <p class="warn">{w}</p>
        {/each}

        {#if today.why.length}
          <details class="why">
            <summary>Vì sao hôm nay học những bài này</summary>
            <ul>
              {#each today.why as line (line)}<li>{line}</li>{/each}
            </ul>
            {#if today.picks.length}
              <ul class="picks">
                {#each today.picks as p (p.item_id)}
                  <li><span class="ja">{p.text}</span> <span class="muted small">· {p.reason}</span></li>
                {/each}
              </ul>
            {/if}
          </details>
        {/if}

        {#if today.has_goal && !today.survey_pending}
          <button class="btn block" type="button" disabled={extraBusy} onclick={learnMore}>Học thêm</button>
          {#if extraNote}<p class="muted small">{extraNote}</p>{/if}
          <div class="two">
            <a class="btn block" href="#/roadmap">Lộ trình</a>
            <a class="btn block" href="#/progress">Tiến bộ</a>
          </div>
        {/if}
      </section>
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
  </div>

  <div>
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
  </div>
</div>

<style>
  .survey {
    margin-bottom: 12px;
  }
  .quick {
    flex-direction: column;
    min-height: 72px;
    font-size: 1.25rem;
    gap: 2px;
    background: var(--theme);
    margin-bottom: 16px;
  }
  .quick .sub {
    font-weight: 500;
    opacity: 0.85;
  }
  .goalbar {
    display: grid;
    gap: 10px;
    margin-bottom: 12px;
  }
  .row {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    align-items: center;
  }
  .meter {
    height: 10px;
    border-radius: 999px;
    background: var(--line);
    overflow: hidden;
  }
  .meter .fill {
    height: 100%;
    background: var(--accent);
    transition: width 0.3s;
  }
  .tone-goal,
  .tone-extra {
    color: var(--theme);
    border-color: var(--theme);
  }
  .blocks {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 6px;
  }
  .blocks a {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    min-height: 44px;
    padding: 10px 12px;
    border: 1px solid var(--line);
    border-radius: 10px;
    text-decoration: none;
    color: var(--text);
  }
  .blocks li.done a {
    opacity: 0.6;
  }
  .warn {
    margin: 0;
    padding: 8px 10px;
    border-radius: 10px;
    background: #fff6e0;
    color: #7a5200;
  }
  .why ul {
    margin: 6px 0;
    padding-left: 18px;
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
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 44px;
    min-height: 44px;
    font-size: 1.3rem;
    text-decoration: none;
  }
  .blocks a {
    transition: border-color var(--dur-fast);
  }
  @media (hover: hover) {
    .blocks a:hover {
      border-color: var(--theme);
    }
  }
  @media (min-width: 1024px) {
    .split > div > h2:first-child {
      margin-top: 0;
    }
  }
</style>
