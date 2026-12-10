<script>
  /** Hồ sơ kỹ năng. Mốc 4 có «Đọc hiểu»: số lượt đã làm, tỉ lệ đúng 7 và 30 ngày, lần làm gần nhất. */
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api, peek } from '../api.js';
  import { ratio } from '../dash-view.js';

  // Có số cũ trong bộ nhớ thì hiện ngay, không phát lại hiệu ứng vào màn.
  const cached = peek('/profile/skills');
  const rv = cached ? '' : 'reveal';

  let skills = $state(cached ?? null);
  let error = $state('');

  onMount(async () => {
    try {
      skills = await api.profileSkills();
    } catch (e) {
      error = e.message;
    }
  });

  function when(ts) {
    if (!ts) return 'chưa làm';
    return new Date(ts).toLocaleString('vi-VN', { dateStyle: 'medium', timeStyle: 'short' });
  }
</script>

<header class="page-head">
  <div>
    <h1>Hồ sơ</h1>
    <p>Mục tiêu, lộ trình và kỹ năng của sếp.</p>
  </div>
</header>

<div class="stack-lg">
  <!-- Lối tắt: ba thẻ bấm được. -->
  <nav class="links {rv}" aria-label="Lối tắt">
    <a class="card link-card" href="#/onboarding">
      <span class="ic" aria-hidden="true">
        <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="8" /><circle cx="12" cy="12" r="3.5" /><path d="M12 2v3M12 19v3M2 12h3M19 12h3" /></svg>
      </span>
      <span class="tx"><strong>Đổi mục tiêu</strong><span class="muted small">Lộ trình tính lại, thành tựu giữ nguyên</span></span>
      <span class="go" aria-hidden="true">›</span>
    </a>
    <a class="card link-card" href="#/roadmap">
      <span class="ic" aria-hidden="true">
        <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="6" cy="18" r="2.2" /><circle cx="18" cy="6" r="2.2" /><path d="M8.2 18H15a3 3 0 0 0 0-6H9a3 3 0 0 1 0-6h6.8" /></svg>
      </span>
      <span class="tx"><strong>Xem lộ trình</strong><span class="muted small">{brand.features.path}: chặng và ngày dự kiến</span></span>
      <span class="go" aria-hidden="true">›</span>
    </a>
    <a class="card link-card" href="#/ai">
      <span class="ic" aria-hidden="true">
        <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3v3M12 18v3M3 12h3M18 12h3" /><rect x="7" y="7" width="10" height="10" rx="3" /></svg>
      </span>
      <span class="tx"><strong>{brand.features.coach}</strong><span class="muted small">Việc AI ở nền, kết nối, mô hình AI và mức suy luận</span></span>
      <span class="go" aria-hidden="true">›</span>
    </a>
  </nav>

  {#if error}<p class="error">{error}</p>{/if}

  {#if skills}
    <section class="card {rv}" style="--i: 2">
      <div class="row between head-row">
        <h2>Đọc hiểu</h2>
        <a class="btn soft sm" href="#/reading">Làm bài đọc</a>
      </div>
      <div class="stats two">
        <div class="stat"><strong>{skills.reading.attempts}</strong><span>lượt đã làm</span></div>
        <div class="stat"><strong class="when">{when(skills.reading.last_at)}</strong><span>lần làm gần nhất</span></div>
      </div>
      <div class="table-wrap">
        <table>
          <thead>
            <tr><th>Khoảng</th><th class="num">Lượt</th><th class="num">Câu đúng</th><th class="rate">Tỉ lệ</th></tr>
          </thead>
          <tbody>
            {#each skills.reading.recent as r (r.days)}
              <tr>
                <td>{r.days} ngày</td>
                <td class="num">{r.attempts}</td>
                <td class="num">{r.correct}/{r.total}</td>
                <td class="rate">
                  <span class="pct">{r.percent === null ? '—' : `${r.percent}%`}</span>
                  <span class="progress" style="--p: {r.percent === null ? 0 : ratio(r.percent)}"></span>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </section>
  {:else if !error}
    <div class="skeleton sk-block" style="height: 260px" aria-busy="true" aria-label="Đang tải"></div>
  {/if}
</div>

<style>
  /* Ô lưới không co hẹp hơn nội dung (bảng rộng): bảng tự cuộn ngang trong .table-wrap. */
  .stack-lg > :global(*),
  .stack > :global(*) {
    min-width: 0;
  }

  .links {
    display: grid;
    gap: 10px;
  }
  .link-card {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 14px 16px;
  }
  .ic {
    flex: none;
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    border-radius: 14px;
    background: var(--theme-soft);
    color: var(--theme);
  }
  .tx {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 1px;
  }
  .go {
    font-size: 1.6rem;
    line-height: 1;
    color: var(--faint);
    transition: transform var(--dur-fast) var(--ease);
  }
  @media (hover: hover) {
    .link-card:hover .go {
      transform: translateX(3px);
      color: var(--theme);
    }
  }
  .head-row {
    margin-bottom: 14px;
  }
  .head-row h2 {
    margin: 0;
  }
  .stats.two {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    margin-bottom: 14px;
  }
  .stats.two .stat strong {
    font-size: var(--fs-2xl);
  }
  .stats.two .stat strong.when {
    font-size: var(--fs-md);
    line-height: 1.6;
  }
  .rate {
    min-width: 120px;
  }
  .rate .pct {
    display: block;
    margin-bottom: 4px;
    text-align: right;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  .rate .progress {
    height: 6px;
  }
  th.rate {
    text-align: right;
  }
</style>
