<script>
  /**
   * Lộ trình (Lingora Path): mục tiêu, ngày dự kiến, độ phủ từng cấp, lỗ hổng, chặng, cột mốc gần
   * nhất, bài kế tiếp kèm lý do, đề xuất rà hằng tuần chờ duyệt và các bản lộ trình trước.
   * Mọi số do máy chủ tính bằng luật; màn hình chỉ hiển thị.
   */
  import { onMount } from 'svelte';
  import { api } from '../api.js';

  let data = $state(null);
  let reviews = $state([]);
  let error = $state('');
  let busyReview = $state(0);
  let loaded = $state(false);
  // Có mục tiêu mà lộ trình chưa chốt (khảo sát và bài dò còn dở).
  let surveyPending = $state(false);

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

  function fmt(day) {
    if (!day) return '—';
    const [y, m, d] = day.split('-');
    return `${d}/${m}/${y}`;
  }

  function when(ts) {
    return new Date(ts).toLocaleString('vi-VN', { dateStyle: 'medium', timeStyle: 'short' });
  }
</script>

<h1>Lộ trình</h1>

{#if error}<p class="error">{error}</p>{/if}

{#if !loaded}
  <p class="muted">Đang tải…</p>
{:else if !data && !error}
  <section class="card">
    {#if surveyPending}
      <p>Khảo sát chưa xong: lộ trình được lập sau bài dò.</p>
      <a class="btn primary block" href="#/onboarding">Làm tiếp khảo sát và bài dò</a>
    {:else}
      <p>Chưa có mục tiêu nên chưa có lộ trình.</p>
      <a class="btn primary block" href="#/onboarding">Làm khảo sát</a>
    {/if}
  </section>
{:else if data}
  <!-- Laptop: các thẻ xếp hai cột. -->
  <div class="cols">
    <section class="card">
      <h2>Mục tiêu</h2>
      <p><strong>{data.goal_label}</strong> · {data.goal.minutes_per_day} phút/ngày</p>
      {#if data.skipped_labels.length}
        <p class="muted small">Tạm bỏ: {data.skipped_labels.join(', ')}</p>
      {/if}
      {#each data.warnings as w (w)}<p class="warn">{w}</p>{/each}
      <a class="btn block" href="#/onboarding">Đổi mục tiêu hoặc thời gian học</a>
    </section>

    <section class="card">
      <h2>Ngày dự kiến đạt mục tiêu</h2>
      <p class="big">{fmt(data.eta.date)}</p>
      <p class="muted small">{data.eta.note}</p>
      {#if data.eta.fits_exam === false}
        <p class="warn">Theo nhịp hiện tại, chưa kịp đến ngày thi.</p>
      {/if}
      <p class="muted small">
        Nhịp: {data.pace.per_day.toFixed(1)} mục mới/ngày ({data.pace.basis === 'observed'
          ? 'theo 7 ngày học gần nhất'
          : 'theo kế hoạch, chưa đủ 7 ngày học thật'}).
      </p>
      <p class="muted small">
        Danh sách JLPT là của cộng đồng nên tổng số mục «đáng học» có thể lệch; ngày này là ước tính.
      </p>
      {#each data.notes as n (n)}<p class="muted small">{n}</p>{/each}
    </section>

    {#if data.milestone}
      <section class="card">
        <h2>Cột mốc gần nhất</h2>
        <p><strong>{data.milestone.title}</strong></p>
        <p class="muted small">
          {data.milestone.stage} · hạn {fmt(data.milestone.due)} (còn {data.milestone.days} ngày) ·
          {data.milestone.words} từ, {data.milestone.grammar} mẫu, {data.milestone.kanji} chữ Hán
        </p>
      </section>
    {/if}

    <section class="card">
      <h2>Các chặng</h2>
      {#if data.stages.length}
        <ol class="stages">
          {#each data.stages as s (s.index)}
            <li class:current={s.current} class:done={s.done}>
              <strong>{s.name}</strong>{#if s.current} <span class="badge">đang ở đây</span>{/if}
              <div class="muted small">{fmt(s.start)} → {fmt(s.end)}</div>
              <div class="muted small">
                Từ {s.words_done}/{s.words_total} · Mẫu {s.grammar_done}/{s.grammar_total} · Chữ Hán
                {s.kanji_done}/{s.kanji_total}
              </div>
            </li>
          {/each}
        </ol>
      {:else}
        <p class="muted">Chưa có chặng: không còn mục mới trong phạm vi mục tiêu.</p>
      {/if}
    </section>

    <section class="card">
      <h2>Độ phủ từng cấp</h2>
      <div class="table-wrap">
        <table>
          <thead>
            <tr><th>Cấp</th><th class="num">Từ</th><th class="num">Mẫu ngữ pháp</th></tr>
          </thead>
          <tbody>
            {#each data.coverage as c (c.level)}
              <tr>
                <td>N{c.level}</td>
                <td class="num">{c.words_percent}% <span class="muted small">({c.words.known + c.words.solid}/{c.words.total})</span></td>
                <td class="num">
                  {#if c.grammar.total === 0}—{:else}{c.grammar_percent}%
                    <span class="muted small">({c.grammar.known + c.grammar.solid}/{c.grammar.total})</span>{/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      <p class="muted small">Chữ Hán vững: {data.kanji_solid}.</p>
      {#if !data.grammar_available}
        <p class="muted small">Chưa có mẫu ngữ pháp trong kho nên cột ngữ pháp để trống.</p>
      {/if}
    </section>

    <section class="card">
      <h2>Lỗ hổng</h2>
      {#if data.gaps.length}
        <ul class="list">
          {#each data.gaps.slice(0, 20) as g (g.item_id)}
            <li>
              <span class="ja">{g.text}</span>
              <span class="muted small">
                {g.level ? `N${g.level}` : ''} · {g.source === 'placement' ? 'bài dò đầu vào' : 'câu dò'} ·
                {g.status === 'learning' ? 'đang lấp' : 'chưa học'}
              </span>
            </li>
          {/each}
        </ul>
        {#if data.gaps.length > 20}<p class="muted small">…và {data.gaps.length - 20} mục nữa.</p>{/if}
      {:else}
        <p class="muted">Chưa có lỗ hổng.</p>
      {/if}
    </section>

    <section class="card">
      <h2>Bài kế tiếp</h2>
      {#if data.next_items.length}
        <p class="muted small">
          Theo số mục mới mỗi ngày hiện tại ({data.quota.words} từ, {data.quota.grammar} mẫu, {data.quota.kanji} chữ Hán).
        </p>
        <ul class="list">
          {#each data.next_items as n (n.item_id)}
            <li>
              <span class="ja">{n.text}</span>
              <span class="muted small">{fmt(n.day)} · {n.level ? `N${n.level}` : ''} · {n.reason}</span>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="muted">Chưa có bài mới phù hợp.</p>
      {/if}
      {#if data.blocked.length}
        <h3>Chưa học được vì thiếu mẫu cần biết trước</h3>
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

    {#if pending.length}
      <section class="card">
        <h2>Đề xuất rà hằng tuần</h2>
        <p class="muted small">AI chỉ đề xuất; chỉ khi bạn duyệt thì mới áp dụng.</p>
        {#each pending as r (r.id)}
          <div class="review">
            <p>{r.summary_vi}</p>
            <p class="muted small">
              {#if r.current_minutes !== null}{r.current_minutes} → {/if}{r.minutes_per_day} phút/ngày · {r.reason_vi}
            </p>
            <div class="two">
              <button class="btn primary" type="button" disabled={busyReview === r.id} onclick={() => decide(r.id, true)}>Duyệt</button>
              <button class="btn" type="button" disabled={busyReview === r.id} onclick={() => decide(r.id, false)}>Từ chối</button>
            </div>
          </div>
        {/each}
      </section>
    {/if}

    <section class="card">
      <h2>Các bản lộ trình</h2>
      <p class="muted small">Mỗi lần đổi mục tiêu hoặc thời gian học có một bản mới; bản trước vẫn ở đây.</p>
      <ol class="versions">
        {#each data.versions as v, i (v.id)}
          <li>
            <strong>{i === 0 ? 'Hiện hành' : when(v.created_at)}</strong>
            {#if i === 0}<span class="muted small"> · {when(v.created_at)}</span>{/if}
            <div class="small">{v.goal_label} · {v.minutes_per_day} phút/ngày · dự kiến {fmt(v.eta)}</div>
            <div class="muted small">Lý do: {v.reason}</div>
            {#if v.next_items.length}
              <div class="muted small ja">Bài kế tiếp lúc đó: {v.next_items.slice(0, 5).join('、')}</div>
            {/if}
          </li>
        {/each}
      </ol>
    </section>
  </div>

  <p><a class="btn block" href="#/progress">Xem tiến bộ</a></p>
{/if}

<style>
  .card {
    margin-bottom: 12px;
  }
  .big {
    font-size: 1.8rem;
    font-weight: 700;
    margin: 4px 0;
    color: var(--theme);
  }
  .warn {
    padding: 8px 10px;
    border-radius: 10px;
    background: #fff6e0;
    color: #7a5200;
  }
  .stages,
  .versions {
    margin: 0;
    padding-left: 20px;
    display: grid;
    gap: 10px;
  }
  .stages li.done {
    opacity: 0.6;
  }
  .stages li.current {
    border-left: 3px solid var(--theme);
    padding-left: 8px;
    margin-left: -11px;
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 6px;
  }
  .review {
    display: grid;
    gap: 6px;
    border-top: 1px solid var(--line);
    padding-top: 8px;
  }
  .two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
</style>
