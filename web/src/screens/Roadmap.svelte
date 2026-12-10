<script>
  /**
   * Lộ trình (Lingora Path): mục tiêu, ngày dự kiến, độ phủ từng cấp, lỗ hổng, chặng, cột mốc gần
   * nhất, bài kế tiếp kèm lý do, đề xuất rà hằng tuần chờ duyệt và các bản lộ trình trước.
   * Mọi số do máy chủ tính bằng luật; màn hình chỉ hiển thị.
   */
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api, peek } from '../api.js';
  import { localToday } from '../onboarding.js';
  import { countdownText, daysUntil, fullDay, ratio, stageRatio } from '../dash-view.js';

  // Có số cũ trong bộ nhớ thì hiện ngay, không phát lại hiệu ứng vào màn.
  const cached = peek('/roadmap');
  const rv = cached ? '' : 'reveal';

  let data = $state(cached?.roadmap ?? null);
  let reviews = $state(cached?.reviews ?? []);
  let error = $state('');
  let busyReview = $state(0);
  let loaded = $state(Boolean(cached));
  // Có mục tiêu mà lộ trình chưa chốt (khảo sát và bài dò còn dở).
  let surveyPending = $state(Boolean(cached?.survey_pending));

  async function load() {
    try {
      const r = await api.roadmap();
      data = r.roadmap;
      reviews = r.reviews ?? [];
      surveyPending = Boolean(r.survey_pending);
    } catch (e) {
      error = e.message;
    } finally {
      loaded = true;
    }
  }
  onMount(load);

  const pending = $derived(reviews.filter((r) => r.status === 'pending'));
  const examDays = $derived(data?.goal?.exam_date ? daysUntil(data.goal.exam_date, localToday()) : null);
  // Độ phủ của cấp đang nhắm tới (chỉ khi mục tiêu là thi JLPT).
  const target = $derived(data?.goal?.target_level ? data.coverage.find((c) => c.level === data.goal.target_level) : null);

  async function decide(id, approve) {
    busyReview = id;
    error = '';
    try {
      if (approve) await api.approveReview(id);
      else await api.rejectReview(id);
      await load();
    } catch (e) {
      if (e.code === 'review_outdated') {
        // Máy chủ đã đánh dấu đề xuất «cũ»: tải lại để nó rời khỏi danh sách chờ duyệt.
        await load();
        error = 'Đề xuất này đã cũ vì mục tiêu đã đổi.';
      } else {
        error = e.message;
      }
    } finally {
      busyReview = 0;
    }
  }

  const KIND_LABELS = { word: 'Từ', kanji: 'Chữ Hán', grammar: 'Mẫu' };

  function when(ts) {
    return new Date(ts).toLocaleString('vi-VN', { dateStyle: 'medium', timeStyle: 'short' });
  }
</script>

<header class="page-head">
  <div>
    <h1>Lộ trình</h1>
    <p>{brand.features.path}: chặng, cột mốc và ngày dự kiến tính từ mục tiêu của bạn.</p>
  </div>
  {#if data}
    <a class="btn sm" href="#/onboarding">Đổi mục tiêu</a>
  {/if}
</header>

{#if error}<p class="error">{error}</p>{/if}

{#if !loaded}
  <div class="stack-lg" aria-busy="true" aria-label="Đang tải">
    <div class="skeleton sk-block" style="height: 190px"></div>
    <div class="layout-main-side">
      <div class="skeleton sk-block" style="height: 380px"></div>
      <div class="stack-lg">
        <div class="skeleton sk-block" style="height: 130px"></div>
        <div class="skeleton sk-block" style="height: 200px"></div>
      </div>
    </div>
  </div>
{:else if !data && !error}
  <section class="card empty raised {rv}">
    <span class="empty-icon" aria-hidden="true">
      <svg width="28" height="28" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
        <circle cx="6" cy="18" r="2.2" /><circle cx="18" cy="6" r="2.2" />
        <path d="M8.2 18H15a3 3 0 0 0 0-6H9a3 3 0 0 1 0-6h6.8" />
      </svg>
    </span>
    {#if surveyPending}
      <h2>Khảo sát chưa xong</h2>
      <p>Lộ trình được lập sau bài dò. Làm tiếp để có chặng và ngày dự kiến.</p>
      <a class="btn primary" href="#/onboarding">Làm tiếp khảo sát và bài dò</a>
    {:else}
      <h2>Chưa có lộ trình</h2>
      <p>Cho {brand.features.path} biết mục tiêu và thời gian mỗi ngày, lộ trình sẽ được tính ngay trên máy.</p>
      <a class="btn primary" href="#/onboarding">Làm khảo sát</a>
    {/if}
  </section>
{:else if data}
  <div class="stack-lg">
    <!-- Tóm tắt mục tiêu: mục tiêu, ngày dự kiến, độ phủ cấp đang nhắm tới. -->
    <section class="card raised hero {rv}">
      <div class="hero-grid">
        <div class="goal">
          <p class="eyebrow">Mục tiêu</p>
          <h2>{data.goal_label}</h2>
          <div class="chips-line">
            <span class="badge ok">{data.goal.minutes_per_day} phút/ngày</span>
            {#if data.skipped_labels.length}<span class="badge">Tạm bỏ: {data.skipped_labels.join(', ')}</span>{/if}
          </div>
        </div>
        <div class="eta">
          <p class="eyebrow">Dự kiến đạt mục tiêu</p>
          {#if data.eta.date}
            <p class="num-xl">{fullDay(data.eta.date)}</p>
          {:else}
            <p class="num-xl unknown">Chưa ước được</p>
            <p class="muted small why-none">Xem lý do ở «Cách ước tính» bên dưới.</p>
          {/if}
          <div class="chips-line">
            {#if examDays !== null}
              <span class="badge {examDays < 0 ? '' : data.eta.fits_exam === false ? 'warn' : 'ok'}">Ngày thi {fullDay(data.goal.exam_date)} · {countdownText(examDays)}</span>
            {/if}
          </div>
        </div>
      </div>

      {#if target}
        <div class="cover">
          <div class="row between">
            <span class="small"><strong>Độ phủ từ vựng N{target.level}</strong></span>
            <span class="small muted">{target.words_percent}% · {target.words.known + target.words.solid}/{target.words.total} từ</span>
          </div>
          <div class="progress" style="--p: {ratio(target.words_percent)}"></div>
        </div>
      {/if}

      {#if data.eta.fits_exam === false && !data.warnings.length}
        <p class="notice small">Theo nhịp hiện tại, chưa kịp đến ngày thi.</p>
      {/if}
      {#each data.warnings as w (w)}<p class="notice small">{w}</p>{/each}

      <details class="how" open={!data.eta.date}>
        <summary>Cách ước tính</summary>
        <p class="muted small">{data.eta.note}</p>
        <p class="muted small">
          Nhịp: {data.pace.per_day.toFixed(1)} mục mới/ngày ({data.pace.basis === 'observed'
            ? 'theo 7 ngày học gần nhất'
            : 'theo kế hoạch, chưa đủ 7 ngày học thật'}). Danh sách JLPT là của cộng đồng nên tổng số mục «đáng học» có
          thể lệch; ngày này là ước tính.
        </p>
        {#each data.notes as n (n)}<p class="muted small">{n}</p>{/each}
      </details>
    </section>

    <div class="layout-main-side">
      <div class="stack-lg">
        {#if pending.length}
          <section class="card review-card {rv}" style="--i: 1">
            <div class="row between head-row">
              <h2>Đề xuất rà hằng tuần</h2>
              <span class="badge warn">{pending.length} chờ duyệt</span>
            </div>
            <p class="muted small">AI chỉ đề xuất; chỉ khi bạn duyệt thì mới áp dụng.</p>
            <ul class="list">
              {#each pending as r (r.id)}
                <li class="review">
                  <p><strong>{r.summary_vi}</strong></p>
                  <p class="muted small">
                    {#if r.current_minutes !== null}{r.current_minutes} → {/if}{r.minutes_per_day} phút/ngày · {r.reason_vi}
                  </p>
                  <div class="actions">
                    <button class="btn primary sm" type="button" disabled={busyReview === r.id} onclick={() => decide(r.id, true)}>Duyệt</button>
                    <button class="btn sm" type="button" disabled={busyReview === r.id} onclick={() => decide(r.id, false)}>Từ chối</button>
                  </div>
                </li>
              {/each}
            </ul>
          </section>
        {/if}

        <section class="card {rv}" style="--i: 2">
          <div class="row between head-row">
            <h2>Các chặng</h2>
            {#if data.stages.length}<span class="muted small">{data.stages.length} chặng</span>{/if}
          </div>
          {#if data.stages.length}
            <ol class="tl">
              {#each data.stages as s (s.index)}
                <li class:current={s.current} class:done={s.done}>
                  <span class="dot" aria-hidden="true">
                    {#if s.done}
                      <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M2.5 6.2 5 8.6l4.5-5" /></svg>
                    {/if}
                  </span>
                  <div class="body">
                    <div class="row between">
                      <span class="eyebrow">Chặng {s.index + 1}</span>
                      {#if s.current}<span class="badge ok">đang ở đây</span>{/if}
                    </div>
                    <strong>{s.name}</strong>
                    <div class="muted small">{fullDay(s.start)} → {fullDay(s.end)}</div>
                    {#if s.current || stageRatio(s) > 0}
                      <div class="progress thin" style="--p: {stageRatio(s)}"></div>
                      <div class="muted small counts">
                        <span>Từ {s.words_done}/{s.words_total}</span>
                        {#if s.grammar_total}<span>Mẫu {s.grammar_done}/{s.grammar_total}</span>{/if}
                        <span>Chữ Hán {s.kanji_done}/{s.kanji_total}</span>
                      </div>
                    {/if}
                  </div>
                </li>
              {/each}
            </ol>
          {:else}
            <p class="muted">Chưa có chặng: không còn mục mới trong phạm vi mục tiêu.</p>
          {/if}
        </section>

        <section class="card {rv}" style="--i: 3">
          <div class="row between head-row">
            <h2>Bài kế tiếp</h2>
            <span class="muted small">{data.quota.words} từ · {data.quota.grammar} mẫu · {data.quota.kanji} chữ Hán mỗi ngày</span>
          </div>
          {#if data.next_items.length}
            <ul class="list next">
              {#each data.next_items.slice(0, 6) as n (n.item_id)}
                <li>
                  <details class="why">
                    <summary>
                      <span class="ja word">{n.text}</span>
                      <span class="row tags">
                        <span class="badge">{KIND_LABELS[n.kind] ?? n.kind}</span>
                        {#if n.level}<span class="badge">N{n.level}</span>{/if}
                        <span class="muted small">{fullDay(n.day).slice(0, 5)}</span>
                      </span>
                    </summary>
                    <p class="muted small">{n.reason}</p>
                  </details>
                </li>
              {/each}
            </ul>
            {#if data.next_items.length > 6}<p class="muted small foot">…và {data.next_items.length - 6} mục nữa trong những ngày tới. Chạm một mục để xem vì sao nó được chọn.</p>{:else}<p class="muted small foot">Chạm một mục để xem vì sao nó được chọn.</p>{/if}
          {:else}
            <p class="muted">Chưa có bài mới phù hợp.</p>
          {/if}
          {#if data.blocked.length}
            <h3 class="sub">Chưa học được vì thiếu mẫu cần biết trước</h3>
            <ul class="list">
              {#each data.blocked.slice(0, 10) as b (b.item_id)}
                <li>
                  <span class="ja">{b.pattern}</span>
                  <span class="muted small">cần trước: {b.missing.join(', ')}</span>
                </li>
              {/each}
            </ul>
          {/if}
        </section>
      </div>

      <div class="stack-lg">
        {#if data.milestone}
          <section class="card milestone {rv}" style="--i: 1">
            <p class="eyebrow">Cột mốc gần nhất</p>
            <p class="m-title"><strong>{data.milestone.title}</strong></p>
            <div class="chips-line">
              <span class="badge ok">còn {data.milestone.days} ngày · {fullDay(data.milestone.due).slice(0, 5)}</span>
              <span class="badge">{data.milestone.stage}</span>
            </div>
            <p class="muted small m-sum">{data.milestone.words} từ · {data.milestone.grammar} mẫu · {data.milestone.kanji} chữ Hán</p>
          </section>
        {/if}

        <section class="card {rv}" style="--i: 2">
          <h2>Độ phủ từng cấp</h2>
          <ul class="cov">
            {#each data.coverage as c (c.level)}
              <li>
                <div class="row between">
                  <strong>N{c.level}</strong>
                  <span class="muted small">{c.words_percent}% · {c.words.known + c.words.solid}/{c.words.total} từ</span>
                </div>
                <div class="progress" style="--p: {ratio(c.words_percent)}"></div>
                {#if c.grammar.total > 0}
                  <div class="row between g">
                    <span class="muted small">Ngữ pháp</span>
                    <span class="muted small">{c.grammar_percent}% · {c.grammar.known + c.grammar.solid}/{c.grammar.total}</span>
                  </div>
                  <div class="progress" style="--p: {ratio(c.grammar_percent)}"></div>
                {/if}
              </li>
            {/each}
          </ul>
          <p class="muted small foot">Chữ Hán vững: {data.kanji_solid}.{#if !data.grammar_available} Chưa có mẫu ngữ pháp trong kho nên phần ngữ pháp để trống.{/if}</p>
        </section>

        <section class="card {rv}" style="--i: 3">
          <div class="row between head-row">
            <h2>Lỗ hổng</h2>
            {#if data.gaps.length}<span class="badge warn">{data.gaps.length}</span>{/if}
          </div>
          {#if data.gaps.length}
            <ul class="list gaps">
              {#each data.gaps.slice(0, 20) as g (g.item_id)}
                <li>
                  <span class="ja word">{g.text}</span>
                  <span class="muted small">
                    {g.level ? `N${g.level}` : ''} · {g.source === 'placement' ? 'bài dò đầu vào' : 'câu dò'} ·
                    {g.status === 'learning' ? 'đang lấp' : 'chưa học'}
                  </span>
                </li>
              {/each}
            </ul>
            {#if data.gaps.length > 20}<p class="muted small foot">…và {data.gaps.length - 20} mục nữa.</p>{/if}
          {:else}
            <p class="muted small">Chưa có lỗ hổng. Mục trả lời sai trong bài dò và câu dò sẽ hiện ở đây.</p>
          {/if}
        </section>

        <section class="card {rv}" style="--i: 4">
          <h2>Các bản lộ trình</h2>
          <ol class="ver">
            {#each data.versions.slice(0, 3) as v, i (v.id)}
              <li>
                <div class="row between">
                  <strong>{i === 0 ? 'Hiện hành' : when(v.created_at)}</strong>
                  {#if i === 0}<span class="muted small">{when(v.created_at)}</span>{/if}
                </div>
                <div class="small">{v.goal_label} · {v.minutes_per_day} phút/ngày · dự kiến {fullDay(v.eta)}</div>
                <div class="muted small">Lý do: {v.reason}</div>
              </li>
            {/each}
          </ol>
          {#if data.versions.length > 3}
            <details class="how">
              <summary>Xem thêm {data.versions.length - 3} bản trước</summary>
              <ol class="ver">
                {#each data.versions.slice(3) as v (v.id)}
                  <li>
                    <strong>{when(v.created_at)}</strong>
                    <div class="small">{v.goal_label} · {v.minutes_per_day} phút/ngày · dự kiến {fullDay(v.eta)}</div>
                    <div class="muted small">Lý do: {v.reason}</div>
                  </li>
                {/each}
              </ol>
            </details>
          {/if}
          <p class="muted small foot">Mỗi lần đổi mục tiêu hoặc thời gian học có một bản mới; bản trước vẫn ở đây.</p>
        </section>
      </div>
    </div>
  </div>
{/if}

<style>
  /* Ô lưới không co hẹp hơn nội dung (bảng rộng): bảng tự cuộn ngang trong .table-wrap. */
  .stack-lg > :global(*),
  .stack > :global(*) {
    min-width: 0;
  }

  .head-row {
    margin-bottom: 12px;
  }
  .head-row h2 {
    margin: 0;
  }
  .chips-line {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 10px;
  }
  .foot {
    margin: 12px 0 0;
  }

  /* Khối tóm tắt. */
  .hero-grid {
    display: grid;
    gap: 20px;
  }
  .goal h2 {
    margin: 0;
    font-size: var(--fs-xl);
  }
  .eta .num-xl {
    margin: 0;
    color: var(--theme);
  }
  .eta .num-xl.unknown {
    font-size: var(--fs-2xl);
    color: var(--muted);
  }
  .why-none {
    margin: 6px 0 0;
  }
  @media (min-width: 768px) {
    .hero-grid {
      grid-template-columns: minmax(0, 1.2fr) minmax(0, 1fr);
      gap: 32px;
      align-items: start;
    }
    .eta {
      padding-left: 32px;
      border-left: 1px solid var(--line);
    }
  }
  .cover {
    display: grid;
    gap: 8px;
    margin-top: 20px;
    padding-top: 18px;
    border-top: 1px solid var(--line);
  }
  .hero .notice {
    margin: 14px 0 0;
  }
  .how {
    margin-top: 14px;
  }
  .how summary {
    cursor: pointer;
    min-height: 32px;
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--muted);
  }
  .how p {
    margin: 6px 0 0;
  }

  /* Đề xuất chờ duyệt. */
  .review-card {
    border-color: color-mix(in srgb, var(--warn) 35%, var(--line));
    background: linear-gradient(180deg, var(--warn-soft), var(--card) 90px);
  }
  .review p {
    margin: 0 0 6px;
  }
  .review .actions {
    margin-top: 10px;
  }

  /* Các chặng: trục dọc, mỗi chặng một chấm. */
  .tl {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 6px;
    position: relative;
  }
  .tl li {
    position: relative;
    display: grid;
    grid-template-columns: 24px minmax(0, 1fr);
    gap: 12px;
    padding: 6px 0 12px;
    border-radius: var(--radius-sm);
  }
  .tl li::before {
    content: '';
    position: absolute;
    left: 11px;
    top: 28px;
    bottom: -12px;
    width: 2px;
    background: var(--line);
  }
  .tl li:last-child::before {
    display: none;
  }
  .tl li.done::before {
    background: var(--theme);
  }
  .dot {
    position: relative;
    z-index: 1;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    margin-top: 2px;
    border-radius: 50%;
    border: 2px solid var(--line-strong);
    background: var(--card);
  }
  li.done .dot {
    background: var(--theme);
    border-color: var(--theme);
  }
  li.current .dot {
    border-color: var(--theme);
    background: var(--theme);
    box-shadow: 0 0 0 5px color-mix(in srgb, var(--theme) 16%, transparent);
  }
  li.current .dot::after {
    content: '';
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: #fff;
  }
  .tl .body {
    display: grid;
    gap: 2px;
    min-width: 0;
  }
  .tl .body .eyebrow {
    margin: 0;
  }
  .tl .body strong {
    font-size: var(--fs-md);
  }
  .tl li.done .body strong {
    color: var(--muted);
  }
  .progress.thin {
    height: 6px;
    margin: 8px 0 4px;
  }
  .counts {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 14px;
  }

  /* Bài kế tiếp, lỗ hổng. */
  .word {
    font-size: var(--fs-lg);
    font-weight: 600;
  }
  .tags {
    gap: 6px;
  }
  .why summary {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-height: 32px;
    cursor: pointer;
    list-style: none;
  }
  .why summary::-webkit-details-marker {
    display: none;
  }
  .why p {
    margin: 6px 0 0;
  }
  .sub {
    margin: 20px 0 10px;
    font-size: var(--fs-sm);
    color: var(--muted);
  }
  .gaps li {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: 2px 12px;
  }

  /* Cột phụ. */
  .milestone {
    background: var(--theme-soft);
    border-color: color-mix(in srgb, var(--theme) 22%, var(--line));
  }
  .m-title {
    margin: 0;
    font-size: var(--fs-lg);
    line-height: 1.35;
  }
  .m-sum {
    margin: 10px 0 0;
  }
  .cov {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 16px;
  }
  .cov li {
    display: grid;
    gap: 6px;
  }
  .cov .g {
    margin-top: 4px;
  }
  .ver {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 14px;
  }
  .ver li {
    display: grid;
    gap: 1px;
    padding-left: 12px;
    border-left: 2px solid var(--line);
  }
  .ver li:first-child {
    border-left-color: var(--theme);
  }
  .how .ver {
    margin-top: 12px;
  }
</style>
