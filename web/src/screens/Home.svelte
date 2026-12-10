<script>
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api, peek } from '../api.js';
  import { href } from '../router.js';
  import OriginBadge from '../components/OriginBadge.svelte';
  import { surveyUnfinished } from '../onboarding.js';
  import { clampPercent, dayLevel, goalHint, LEVELS } from '../daily-goal.js';

  // Số liệu lần trước (nếu có) hiện ngay, rồi vẫn tải bản mới; chưa có gì thì hiện khung chờ.
  const cached = {
    summary: peek('/summary') ?? null,
    today: peek('/today') ?? null,
    suggestions: peek('/kanji/suggestions')?.suggestions ?? null,
  };
  let summary = $state(cached.summary);
  let today = $state(cached.today);
  let suggestions = $state(cached.suggestions);
  let error = $state('');
  let lookup = $state('');
  let extraBusy = $state(false);
  let extraNote = $state('');

  // Có số cũ thì không chạy lại hiệu ứng hiện ra khi số mới về.
  const cachedSummary = cached.summary !== null;
  const cachedToday = cached.today !== null;
  const cachedSugg = cached.suggestions !== null;

  onMount(async () => {
    // Ba lệnh tải song song; gợi ý kanji không bắt buộc nên lỗi của nó bị bỏ qua.
    const [s, t, k] = await Promise.allSettled([api.summary(), api.today(), api.kanjiSuggestions()]);
    if (s.status === 'fulfilled') summary = s.value;
    else error = s.reason.message;
    if (t.status === 'fulfilled') today = t.value;
    else error = t.reason.message;
    suggestions = k.status === 'fulfilled' ? k.value.suggestions : (suggestions ?? []);
  });

  // «Học thêm»: thêm một lô thẻ mới cho hôm nay; ngày dự kiến đạt mục tiêu tính lại ở màn lộ trình.
  async function learnMore() {
    extraBusy = true;
    extraNote = '';
    try {
      const r = await api.planExtra();
      extraNote = r.message || (r.added > 0 ? `Đã thêm ${r.added} mục mới cho hôm nay.` : 'Hiện chưa có thêm mục mới phù hợp.');
      const [t, s] = await Promise.allSettled([api.today(), api.summary()]);
      if (t.status === 'fulfilled') today = t.value;
      else error = t.reason.message;
      if (s.status === 'fulfilled') summary = s.value;
      else extraNote = s.reason.message;
    } catch (e) {
      extraNote = e.message;
    } finally {
      extraBusy = false;
    }
  }

  // Nhãn «Học thêm» theo mức đã ghi ở máy chủ (đã trả lời thêm sau khi đạt mục tiêu), không theo việc
  // đã bấm nút: bấm xong mà chưa học thẻ nào thì vẫn là «Đạt mục tiêu».
  const level = $derived(today ? dayLevel(today.levels, today.extra === true) : 'none');
  const percent = $derived(today ? clampPercent(today.fill_percent) : 0);
  const surveyOpen = $derived(surveyUnfinished(today));
  // Hành động chính: khảo sát dở > có thẻ đến hạn thì ôn > còn lại là buổi 5 phút.
  const mainAction = $derived(surveyOpen ? 'survey' : summary && summary.due_now > 0 ? 'review' : 'quick');

  const dateLabel = (() => {
    const s = new Intl.DateTimeFormat('vi-VN', { weekday: 'long', day: 'numeric', month: 'numeric' }).format(new Date());
    return s.charAt(0).toUpperCase() + s.slice(1);
  })();

  // Dòng phụ của khối: nối các phần có, ngăn bằng dấu chấm giữa.
  function blockMeta(b) {
    const parts = [`${b.done_count}/${b.total}`];
    if (!b.done) parts.push(`khoảng ${b.minutes} phút`);
    if (!b.required) parts.push('không bắt buộc');
    return parts.join(' · ');
  }

  function openKanji(event) {
    event.preventDefault();
    const ch = [...lookup.trim()][0];
    if (ch) location.hash = href('kanji', ch);
  }
</script>

<div class="page-head">
  <div>
    <h1>Hôm nay</h1>
    <p>{dateLabel}</p>
  </div>
</div>

{#if error}
  <p class="error">{error}</p>
{/if}

<!-- Laptop: cột chính là kế hoạch hôm nay; cột phụ là chữ Hán gợi ý và tra chữ. -->
<div class="layout-main-side">
  <div class="stack-lg">
    <!-- Thẻ chính: mục tiêu, tiến độ và đúng một hành động nổi nhất. -->
    {#if today}
      <section class="card raised hero" class:reveal={!cachedToday} aria-label="Mục tiêu hôm nay">
        <div class="row between">
          <p class="eyebrow">Mục tiêu hôm nay</p>
          <span class="badge" class:ok={level === 'goal' || level === 'extra'}>
            {#if level === 'goal' || level === 'extra'}✓{/if}
            {LEVELS[level].label}
          </span>
        </div>
        <h2 class="goal">{today.goal_label || 'Học đều mỗi ngày'}</h2>

        <div class="meter">
          <div
            class="progress"
            style="--p: {percent / 100}"
            role="progressbar"
            aria-label="Tiến độ hôm nay"
            aria-valuemin="0"
            aria-valuemax="100"
            aria-valuenow={percent}
          ></div>
          <span class="pct">{percent}%</span>
        </div>
        <p class="muted small hint">{goalHint(today)}</p>

        <div class="actions">
          {#if mainAction === 'survey'}
            <a class="btn primary lg" href="#/onboarding">
              {today.has_goal ? 'Làm tiếp khảo sát' : 'Làm khảo sát để có lộ trình'}
            </a>
            <a class="btn soft lg" href="#/quick" title={brand.features.quick}>Bắt đầu 5 phút</a>
          {:else if mainAction === 'review'}
            <a class="btn primary lg" href="#/review">Ôn {summary.due_now} thẻ đến hạn</a>
            <a class="btn soft lg" href="#/quick" title={brand.features.quick}>Bắt đầu 5 phút</a>
          {:else}
            <a class="btn primary lg" href="#/quick" title={brand.features.quick}>Bắt đầu 5 phút</a>
          {/if}
          {#if today.has_goal && !today.survey_pending}
            <button class="btn lg" type="button" disabled={extraBusy} onclick={learnMore}>Học thêm</button>
          {/if}
        </div>
        {#if extraNote}<p class="muted small note" role="status">{extraNote}</p>{/if}
      </section>
    {:else if !error}
      <div class="card raised hero" aria-hidden="true">
        <div class="skeleton sk-line" style="width: 30%"></div>
        <div class="skeleton sk-title" style="width: 70%; height: 28px"></div>
        <div class="skeleton" style="height: 10px; border-radius: 999px; margin: 18px 0 14px"></div>
        <div class="skeleton sk-line" style="width: 55%"></div>
        <div class="skeleton" style="height: 56px; width: 200px; border-radius: 14px; margin-top: 16px"></div>
      </div>
    {/if}

    <!-- Số liệu nhanh. -->
    {#if summary}
      <div>
        <div class="stats">
          <div class="stat" class:reveal={!cachedSummary} style="--i: 1">
            <strong>{summary.due_now}</strong>
            <span>thẻ đến hạn</span>
          </div>
          <div class="stat" class:reveal={!cachedSummary} style="--i: 2">
            <strong>{summary.new_today}/{summary.new_limit}</strong>
            <span>từ mới hôm nay</span>
          </div>
          <div class="stat" class:reveal={!cachedSummary} style="--i: 3">
            <strong>{summary.new_available}</strong>
            <span>từ N5 chưa học</span>
          </div>
        </div>
        {#if summary.n5_common_total === 0}
          <p class="muted small empty-note">
            Kho chưa có từ N5. Xem trang <a href="#/sources">Nguồn dữ liệu</a> để biết dữ liệu gốc đã nạp chưa.
          </p>
        {/if}
      </div>
    {:else if !error}
      <div class="stats" aria-hidden="true">
        {#each [0, 1, 2] as n (n)}<div class="skeleton stat-sk"></div>{/each}
      </div>
    {/if}

    {#if today}
      {#each today.warnings as w (w)}
        <p class="notice" class:reveal={!cachedToday}>{w}</p>
      {/each}

      {#if today.blocks.length}
        <section aria-label="Kế hoạch hôm nay">
          <div class="section-head first">
            <h2>Kế hoạch hôm nay</h2>
            <span class="muted small">{today.blocks.filter((b) => b.done).length}/{today.blocks.length} khối xong</span>
          </div>
          <ul class="blocks">
            {#each today.blocks as b, i (b.key)}
              <li class:reveal={!cachedToday} style="--i: {i + 2}">
                <a class="card link block-row" class:done={b.done} href={b.link}>
                  <span class="tick" aria-hidden="true">{#if b.done}✓{/if}</span>
                  <span class="block-text">
                    <span class="title">{b.title}</span>
                    <span class="muted small">{blockMeta(b)}</span>
                  </span>
                  <span class="chev" aria-hidden="true">›</span>
                </a>
              </li>
            {/each}
          </ul>
        </section>
      {/if}

      {#if today.why.length || today.picks.length}
        <details class="card why" class:reveal={!cachedToday} style="--i: 4">
          <summary>Vì sao hôm nay học những bài này</summary>
          <ul class="reasons">
            {#each today.why as line (line)}<li>{line}</li>{/each}
          </ul>
          {#if today.picks.length}
            <ul class="list picks">
              {#each today.picks as p (p.item_id)}
                <li>
                  <span class="ja pick-text">{p.text}</span>
                  <span class="muted small">{p.reason}</span>
                </li>
              {/each}
            </ul>
          {/if}
        </details>
      {/if}
    {/if}
  </div>

  <aside class="stack-lg side" aria-label="Chữ Hán">
    {#if suggestions === null}
      <section aria-hidden="true">
        <div class="section-head first"><h2>Chữ Hán gợi ý học tiếp</h2></div>
        <div class="stack">
          {#each [0, 1, 2, 3] as n (n)}<div class="skeleton sugg-sk"></div>{/each}
        </div>
      </section>
    {:else if suggestions.length}
      <section>
        <div class="section-head first">
          <h2>Chữ Hán gợi ý học tiếp</h2>
        </div>
        <p class="muted small sugg-hint">Theo nhóm chung thành phần với chữ đã học; bấm vào chữ rồi chọn «Luyện tập chữ này».</p>
        <ul class="sugg">
          {#each suggestions.slice(0, 5) as g, i (g.ch)}
            <li class:reveal={!cachedSugg} style="--i: {i + 1}">
              <a class="card link sugg-row" href={href('kanji', g.ch)}>
                <span class="ja kanji">{g.ch}</span>
                <span class="sugg-text">
                  <span class="sugg-line">
                    {#if g.han_viet.length}
                      <strong class="hv">{g.han_viet.join(', ')}</strong>
                      <OriginBadge origin={g.han_viet_origin} aiLabel="AI điền" />
                    {/if}
                    {#if g.meaning}<span class={g.han_viet.length ? 'muted sep' : 'mean'}>{g.meaning}</span>{/if}
                  </span>
                  <span class="muted small reason" title={g.reason}>{g.reason}</span>
                </span>
              </a>
            </li>
          {/each}
        </ul>
      </section>
    {/if}

    <section class="card lookup-card" class:reveal={!cachedSugg} style="--i: 3">
      <h2>Tra chữ Hán</h2>
      <form class="lookup" onsubmit={openKanji}>
        <input
          class="input ja"
          bind:value={lookup}
          placeholder="Nhập một chữ, ví dụ 学"
          maxlength="4"
          autocomplete="off"
          aria-label="Chữ Hán cần tra"
        />
        <button class="btn primary" type="submit">Mở</button>
      </form>
      <div class="parts">
        <span class="muted small">Bản đồ thành phần</span>
        <span class="chips">
          {#each ['木', '亻', '口', '氵'] as part (part)}
            <a class="chip ja" href={href('component', part)}>{part}</a>
          {/each}
        </span>
      </div>
    </section>
  </aside>
</div>

<style>
  /* Thẻ chính: nền nhạt ngả xanh để nổi hơn các thẻ trắng bên dưới. */
  .hero {
    background: linear-gradient(160deg, var(--theme-soft), var(--card) 70%);
    display: grid;
    gap: 6px;
  }
  .hero .eyebrow {
    margin: 0;
  }
  .goal {
    margin: 0;
    font-size: var(--fs-xl);
    letter-spacing: -0.02em;
  }
  .meter {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-top: 14px;
  }
  .meter .progress {
    flex: 1;
    height: 10px;
  }
  .pct {
    min-width: 3ch;
    text-align: right;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    color: var(--theme-ink);
  }
  .hint,
  .note {
    margin: 0;
  }
  .hero .actions {
    margin-top: 14px;
  }
  @media (max-width: 479.98px) {
    /* Điện thoại hẹp: nút chính chiếm trọn hàng, các nút phụ chia đều hàng dưới. */
    .hero .actions > .btn.primary {
      flex: 1 1 100%;
    }
    .hero .actions > .btn:not(.primary) {
      flex: 1 1 0;
      padding: 0 10px;
      font-size: var(--fs-md);
      white-space: nowrap;
    }
  }

  .stat-sk {
    height: 66px;
    border-radius: var(--radius-sm);
  }
  .stats {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }
  .empty-note {
    margin: 10px 0 0;
  }

  .section-head.first {
    margin-top: 0;
  }

  /* Khối kế hoạch: mỗi khối là một hàng bấm được. */
  .blocks,
  .sugg {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 10px;
  }
  a.block-row {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 64px;
    padding: 12px 14px;
  }
  .tick {
    flex: none;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    border: 2px solid var(--line-strong);
    color: #fff;
    font-size: var(--fs-sm);
    font-weight: 700;
  }
  .block-row.done .tick {
    background: var(--theme);
    border-color: var(--theme);
    animation: lg-scale-in var(--dur) var(--ease-out) backwards;
  }
  .block-row.done .title {
    color: var(--muted);
  }
  .block-text {
    flex: 1;
    min-width: 0;
    display: grid;
  }
  .title {
    font-weight: 650;
  }
  .chev {
    flex: none;
    color: var(--faint);
    font-size: 1.5rem;
    line-height: 1;
    transition:
      transform var(--dur-fast) var(--ease),
      color var(--dur-fast);
  }
  @media (hover: hover) {
    .block-row:hover .chev {
      transform: translateX(3px);
      color: var(--theme);
    }
  }

  /* «Vì sao»: gập lại, mở ra mới thấy lý do và các mục được chọn. */
  .why summary {
    cursor: pointer;
    font-weight: 650;
    min-height: 24px;
  }
  .why[open] summary {
    margin-bottom: 8px;
  }
  .reasons {
    margin: 0 0 8px;
    padding-left: 18px;
  }
  .picks {
    margin-top: 8px;
    max-height: 340px;
    overflow-y: auto;
  }
  .picks > li {
    display: grid;
    grid-template-columns: minmax(3.5em, auto) 1fr;
    gap: 4px 12px;
    align-items: baseline;
    padding: 10px 0;
  }
  .pick-text {
    font-size: var(--fs-lg);
    font-weight: 600;
  }

  /* Cột phụ: chữ Hán gợi ý, gọn hơn hàng kế hoạch. */
  .sugg-hint {
    margin: 0 0 10px;
  }
  .sugg-sk {
    height: 62px;
    border-radius: var(--radius);
  }
  a.sugg-row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 12px;
  }
  .reason {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .kanji {
    flex: none;
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    border-radius: 12px;
    background: var(--theme-soft);
    color: var(--theme-ink);
    font-size: 1.6rem;
  }
  .sugg-text {
    min-width: 0;
    display: grid;
  }
  .sugg-line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    column-gap: 8px;
  }
  /* Dấu chấm ngăn chỉ có khi đứng sau âm Hán Việt. */
  .sep::before {
    content: '·';
    margin-right: 8px;
  }
  .mean {
    font-weight: 650;
  }
  .hv {
    color: var(--theme);
    text-transform: uppercase;
  }

  .lookup-card h2 {
    margin: 0 0 12px;
    font-size: var(--fs-md);
  }
  .lookup {
    display: flex;
    gap: 8px;
  }
  .lookup input {
    flex: 1;
    min-width: 0;
    font-size: 1.2rem;
  }
  .parts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px 12px;
    margin-top: 14px;
    padding-top: 14px;
    border-top: 1px solid var(--line);
  }

  @media (min-width: 1024px) {
    .side {
      position: sticky;
      top: calc(var(--topbar-h) + 24px);
    }
  }
</style>
