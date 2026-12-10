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
  import StudyHead from '../components/StudyHead.svelte';
  import StudySkeleton from '../components/StudySkeleton.svelte';
  import StudyDone from '../components/StudyDone.svelte';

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

  // Số câu đã xong: câu đang hiện kết quả (máy chủ đã chấm) tính là xong.
  const answered = $derived(view.total - view.cards.length + (view.feedback ? 1 : 0));

  async function finish(outcome) {
    const ok = await session.finish(outcome);
    if (ok && outcome === OUTCOME_MORE) probeClosed = false;
    if (ok && outcome === OUTCOME_DONE) location.hash = '#/';
  }

  onMount(() => session.load());
</script>

{#if view.error}
  <p class="error reveal">{view.error}</p>
{/if}
{#if view.notice}
  <p class="notice small reveal">{view.notice}</p>
{/if}

{#if view.loading && !view.current && !view.done}
  <StudySkeleton label="Đang soạn gói câu" />
{:else if view.loadFailed && !view.current}
  <section class="card raised empty reveal">
    <h1>Chưa mở được buổi học</h1>
    <p>Kiểm tra kết nối tới máy chủ rồi thử lại.</p>
    <button class="btn primary" onclick={() => session.load()} disabled={view.loading}>Thử lại</button>
    <a class="btn link" href="#/">Về màn hình chính</a>
  </section>
{:else if askProbe}
  <ProbeBox probeSession={view.probeSession} ondone={() => (probeClosed = true)} />
{:else if view.current}
  <StudyHead
    label="{brand.features.quick} · 5 phút"
    count="Câu {Math.min(view.total, answered + 1)}/{view.total}"
    done={answered}
    total={view.total}
  />
  <ExerciseCard {view} {session} />
{:else if view.done}
  {#if view.total === 0}
    <section class="card raised empty reveal">
      <div class="empty-icon" aria-hidden="true">✓</div>
      <h1>Hiện chưa có gì để học</h1>
      <p>Không có thẻ đến hạn và chưa có mục mới. Thêm một bài ở mục «Bài học».</p>
      <a class="btn primary" href="#/lessons">Mở Bài học</a>
      <button class="btn link" disabled={view.busy} onclick={() => finish(OUTCOME_DONE)}>Xong hôm nay</button>
    </section>
  {:else}
    <StudyDone title="Xong 5 phút">
      {#if view.summary}
        <div class="stats">
          <div class="stat"><strong>{view.summary.cards_reviewed}</strong><span>thẻ đã ôn</span></div>
          <div class="stat"><strong>{view.summary.new_items}</strong><span>mục mới</span></div>
          <div class="stat"><strong>{view.summary.minutes}</strong><span>phút</span></div>
        </div>
      {:else}
        <p class="muted">Đã trả lời {view.reviewed} câu.</p>
      {/if}
      {#if view.vsYesterday}
        <p class="muted" data-testid="vs-yesterday">{view.vsYesterday.text}</p>
      {/if}
      {#snippet actions()}
        <button class="btn primary lg block" disabled={view.busy} onclick={() => finish(OUTCOME_MORE)}>Học thêm 5 phút</button>
        <button class="btn block" disabled={view.busy} onclick={() => finish(OUTCOME_DONE)}>Xong hôm nay</button>
      {/snippet}
    </StudyDone>
  {/if}
{/if}

<style>
  .stats {
    width: 100%;
    grid-template-columns: repeat(3, 1fr);
  }
  .stat {
    justify-items: center;
    padding: 14px 8px;
  }
  .stat strong {
    font-size: var(--fs-2xl);
    color: var(--theme-ink);
  }
  .empty h1 {
    font-size: var(--fs-xl);
    margin: 0;
  }
  .error,
  .notice {
    margin: 0 0 12px;
  }
</style>
