<script>
  /**
   * Buổi 5 phút (Lingora Quick): bấm một lần là vào học ngay một gói câu soạn sẵn (không chờ AI,
   * không đồng hồ đếm ngược). Hết gói hiện thành quả và hai lựa chọn, cả hai đều tính là thành công.
   */
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api } from '../api.js';
  import { QuickSession, OUTCOME_DONE, OUTCOME_MORE } from '../quick-session.js';
  import ExerciseCard from '../components/ExerciseCard.svelte';
  import ProbeBox from '../components/ProbeBox.svelte';

  function snapshot(s) {
    return {
      cards: s.cards,
      current: s.current,
      loading: s.loading,
      busy: s.busy,
      error: s.error,
      loadFailed: s.loadFailed,
      notice: s.notice,
      flipped: s.flipped,
      feedback: s.feedback,
      reviewed: s.reviewed,
      total: s.total,
      done: s.done,
      summary: s.summary,
      vsYesterday: s.vsYesterday,
      probeSession: s.probeSession,
    };
  }

  const session = new QuickSession({ api, onChange: (s) => (view = snapshot(s)) });
  let view = $state.raw(snapshot(session));
  // Câu dò (nếu có) hỏi trước các thẻ; xong hoặc bỏ qua thì vào gói.
  let probeClosed = $state(false);
  const askProbe = $derived(!probeClosed && view.probeSession?.pending);

  async function finish(outcome) {
    const ok = await session.finish(outcome);
    if (ok && outcome === OUTCOME_MORE) probeClosed = false;
    if (ok && outcome === OUTCOME_DONE) location.hash = '#/';
  }

  onMount(() => session.load());
</script>

<p class="head muted small">{brand.features.quick} · 5 phút</p>

{#if view.error}
  <p class="error">{view.error}</p>
{/if}
{#if view.notice}
  <p class="muted small">{view.notice}</p>
{/if}

{#if view.loading && !view.current && !view.done}
  <p class="muted">Đang soạn gói câu…</p>
{:else if view.loadFailed && !view.current}
  <section class="card done">
    <h1>Chưa mở được buổi học</h1>
    <p class="muted">Kiểm tra kết nối tới máy chủ rồi thử lại.</p>
    <button class="btn primary block" onclick={() => session.load()} disabled={view.loading}>Thử lại</button>
    <a class="btn link" href="#/">Về màn hình chính</a>
  </section>
{:else if askProbe}
  <ProbeBox probeSession={view.probeSession} ondone={() => (probeClosed = true)} />
{:else if view.current}
  <div class="bar" aria-hidden="true">
    <div class="fill" style:width="{view.total ? Math.round((100 * (view.total - view.cards.length)) / view.total) : 0}%"></div>
  </div>
  <p class="progress muted small">Câu {view.total - view.cards.length + 1}/{view.total}</p>
  <ExerciseCard {view} {session} />
{:else if view.done}
  <section class="card done">
    {#if view.total === 0}
      <h1>Hiện chưa có gì để học</h1>
      <p class="muted">Không có thẻ đến hạn và chưa có mục mới. Thêm một bài ở mục «Bài học».</p>
      <a class="btn primary block" href="#/lessons">Mở Bài học</a>
      <button class="btn block" disabled={view.busy} onclick={() => finish(OUTCOME_DONE)}>Xong hôm nay</button>
    {:else}
      <h1>Xong 5 phút</h1>
      {#if view.summary}
        <div class="stats">
          <div><strong>{view.summary.cards_reviewed}</strong><span class="muted small">thẻ đã ôn</span></div>
          <div><strong>{view.summary.new_items}</strong><span class="muted small">mục mới</span></div>
          <div><strong>{view.summary.minutes}</strong><span class="muted small">phút</span></div>
        </div>
      {:else}
        <p class="muted">Đã trả lời {view.reviewed} câu.</p>
      {/if}
      {#if view.vsYesterday}
        <p class="vs" data-testid="vs-yesterday">{view.vsYesterday.text}</p>
      {/if}
      <button class="btn primary block" disabled={view.busy} onclick={() => finish(OUTCOME_MORE)}>Học thêm 5 phút</button>
      <button class="btn block" disabled={view.busy} onclick={() => finish(OUTCOME_DONE)}>Xong hôm nay</button>
    {/if}
  </section>
{/if}

<style>
  .head {
    margin: 0 0 6px;
    text-align: center;
    font-weight: 600;
  }
  .bar {
    height: 6px;
    border-radius: 999px;
    background: var(--line);
    overflow: hidden;
  }
  .fill {
    height: 100%;
    background: var(--accent);
    transition: width 0.2s;
  }
  .progress {
    margin: 6px 0 8px;
    text-align: right;
  }
  .done {
    text-align: center;
    display: grid;
    gap: 12px;
  }
  .done h1 {
    font-size: 1.4rem;
    margin: 0;
  }
  .stats {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 8px;
  }
  .vs {
    margin: 0;
    color: var(--muted);
  }
  .stats strong {
    display: block;
    font-size: 1.8rem;
    color: var(--theme);
  }
</style>
