<script>
  /**
   * Buổi 5 phút (Lingora Quick): bấm một lần là vào học ngay một gói câu soạn sẵn (không chờ AI,
   * không đồng hồ đếm ngược). Hết gói hiện thành quả và hai lựa chọn, cả hai đều tính là thành công.
   */
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api } from '../api.js';
  import { QuickSession, OUTCOME_DONE, OUTCOME_MORE, quickMinutesLabel, quickProgress, quickTimeLeft, moreLabel } from '../quick-session.js';
  import ExerciseCard from '../components/ExerciseCard.svelte';
  import ProbeBox from '../components/ProbeBox.svelte';
  import StudyHead from '../components/StudyHead.svelte';
  import StudySkeleton from '../components/StudySkeleton.svelte';
  import StudyDone from '../components/StudyDone.svelte';
  import SessionWrap from '../components/SessionWrap.svelte';
  import { quickDone } from '../home-finish.js';
  import LessonIntro from '../components/LessonIntro.svelte';
  import GuidedPractice from '../components/GuidedPractice.svelte';
  import LearnedSummary from '../components/LearnedSummary.svelte';

  function snapshot(s) {
    return {
      cards: s.cards,
      current: s.current,
      loading: s.loading,
      busy: s.busy,
      error: s.error,
      loadFailed: s.loadFailed,
      notice: s.notice,
      nudge: s.nudge,
      countedMs: s.countedMs,
      flipped: s.flipped,
      feedback: s.feedback,
      reviewed: s.reviewed,
      total: s.total,
      target: s.target,
      msPerCard: s.msPerCard,
      shortReason: s.shortReason,
      fillNote: s.fillNote,
      done: s.done,
      summary: s.summary,
      vsYesterday: s.vsYesterday,
      probeSession: s.probeSession,
      hints: s.hints,
      intro: s.intro,
      guided: s.guidedView,
      log: { learned: [...s.log.learned], fixed: [...s.log.fixed] },
    };
  }

  const session = new QuickSession({ api, onChange: (s) => (view = snapshot(s)) });
  let view = $state.raw(snapshot(session));
  // Câu dò (nếu có) hỏi trước các thẻ; xong hoặc bỏ qua thì vào gói.
  let probeClosed = $state(false);
  const askProbe = $derived(!probeClosed && view.probeSession?.pending);

  // Số câu đã xong: câu đang hiện kết quả (máy chủ đã chấm) tính là xong.
  const answered = $derived(view.total - view.cards.length + (view.feedback ? 1 : 0));

  const timeLeft = $derived(quickTimeLeft(view.total - answered, view.countedMs, view.msPerCard) || 'sắp xong');
  const percent = $derived(quickProgress(answered, view.total, view.countedMs));

  // Lúc buổi bắt đầu: màn kết thúc chỉ lấy nhận xét của Coach tạo từ lúc này.
  let startedAt = $state(new Date().toISOString());

  async function finish(outcome) {
    if (outcome === OUTCOME_MORE) startedAt = new Date().toISOString();
    aheadMsg = '';
    const ok = await session.finish(outcome);
    if (ok && outcome === OUTCOME_MORE) probeClosed = false;
    if (ok && outcome === OUTCOME_DONE) location.hash = '#/';
  }

  // Học trước phần kế tiếp của lộ trình (chỉ hiện khi buổi tới chỉ còn củng cố), rồi vào buổi mới
  // và giữ câu của máy chủ (đã học trước bằng bao nhiêu ngày học) ở đầu buổi đó.
  let aheadBusy = $state(false);
  let aheadNote = $state('');
  let aheadMsg = $state('');
  async function learnAhead() {
    aheadBusy = true;
    aheadNote = '';
    try {
      const r = await api.planExtra();
      if (r.added > 0) {
        await finish(OUTCOME_MORE);
        aheadMsg = r.message || '';
      } else {
        aheadNote = r.message || 'Hiện chưa có thêm mục mới phù hợp.';
      }
    } catch (e) {
      aheadNote = e.message;
    } finally {
      aheadBusy = false;
    }
  }

  // Số câu đã trả lời (dự phòng khi chưa lấy được tổng kết của máy chủ).
  const fin = $derived(quickDone(view.summary, view.reviewed));

  onMount(() => session.load());
  // Đồng hồ trang giới thiệu chỉ chạy khi app đang hiện (C1).
  onMount(() => {
    const vis = () => session.setHidden(document.visibilityState === 'hidden');
    document.addEventListener('visibilitychange', vis);
    return () => document.removeEventListener('visibilitychange', vis);
  });
</script>

<!-- Chế độ tập trung: điện thoại không có thanh tab, nên luôn có lối thoát rõ ràng. Mỗi câu trả lời
     đã được máy chủ lưu ngay khi trả lời, nên thoát giữa chừng không mất gì. Khi đang học đã có
     nút «Thoát» trong StudyHead; đây là bản dùng cho lúc chưa có StudyHead. -->
{#snippet exit()}
  <a class="exit" href="#/" title="Về màn hình chính. Các câu đã trả lời vẫn được lưu." aria-label="Thoát buổi học, về màn hình chính">
    <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true">
      <path d="M6 6l12 12M18 6L6 18" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" />
    </svg>
    <span>Thoát</span>
  </a>
{/snippet}

{#if view.error}
  <p class="error reveal">{view.error}</p>
{/if}
{#if view.notice}
  <p class="notice small reveal">{view.notice}</p>
{/if}

{#if view.loading && !view.current && !view.done}
  <div class="qbar">{@render exit()}</div>
  <StudySkeleton label="Đang soạn gói câu" />
{:else if view.loadFailed && !view.current}
  <section class="card raised empty reveal">
    <h1>Chưa mở được buổi học</h1>
    <p>Kiểm tra kết nối tới máy chủ rồi thử lại.</p>
    <button class="btn primary" onclick={() => session.load()} disabled={view.loading}>Thử lại</button>
    <a class="btn link" href="#/">Về màn hình chính</a>
  </section>
{:else if askProbe}
  <div class="qbar">{@render exit()}</div>
  <ProbeBox probeSession={view.probeSession} ondone={() => (probeClosed = true)} />
{:else if view.guided}
  <StudyHead
    label="{brand.features.quick} · luyện"
    count={timeLeft}
    done={percent}
    total={100}
  />
  <GuidedPractice
    guided={view.guided}
    busy={view.busy}
    onanswer={(r) => session.guidedAnswer(r)}
    onnext={() => session.guidedNext()}
    onskip={() => session.guidedSkip()}
  />
{:else if view.intro}
  <StudyHead
    label="{brand.features.quick} · kiến thức mới"
    count={timeLeft}
    done={percent}
    total={100}
  />
  <LessonIntro intro={view.intro} onnext={() => session.introNext()} onskip={() => session.introSkipAll()} />
{:else if view.current}
  <!-- StudyHead đã có nút «Thoát». -->
  <StudyHead
    label="{brand.features.quick} · {quickMinutesLabel(view.total, view.target, view.msPerCard)}"
    situation="quick"
    count={timeLeft}
    done={percent}
    total={100}
  />
  {#if view.shortReason && answered === 0}
    <p class="short muted small" data-testid="quick-short">{view.shortReason}</p>
  {/if}
  {#if aheadMsg && answered === 0}
    <p class="short muted small" data-testid="quick-ahead-added">{aheadMsg}</p>
  {:else if view.fillNote && answered === 0}
    <p class="short muted small" data-testid="quick-fill-note">{view.fillNote}</p>
  {/if}
  <ExerciseCard {view} {session} />
{:else if view.done}
  {#if view.total === 0}
    <section class="card raised empty reveal">
      <div class="empty-icon" aria-hidden="true">✓</div>
      <h1>Hiện chưa có gì để học</h1>
      <p>Không có thẻ đến hạn và chưa có mục mới. Thêm một bài ở mục “Bài học”.</p>
      <a class="btn primary" href="#/lessons">Mở Bài học</a>
      <button class="btn link" disabled={view.busy} onclick={() => finish(OUTCOME_DONE)}>Xong hôm nay</button>
    </section>
  {:else}
    <StudyDone title={fin.title} sub={fin.sub} stats={fin.stats} note="Dừng tại đây cũng là một thành công.">
      {#if view.vsYesterday}
        <p class="muted small" data-testid="vs-yesterday">{view.vsYesterday.text}</p>
      {/if}
      <LearnedSummary log={view.log} />
      <SessionWrap weak={view.summary?.weak ?? null} since={startedAt} />
      {#if view.summary?.ahead?.line}
        <p class="muted small" data-testid="quick-ahead">{view.summary.ahead.line}</p>
      {/if}
      {#snippet actions()}
        <button class="btn primary lg block" disabled={view.busy} onclick={() => finish(OUTCOME_DONE)}>
          {view.summary?.goal_reached === false ? 'Xong buổi học' : 'Xong hôm nay'}
        </button>
        <button class="btn block" disabled={view.busy || aheadBusy} onclick={() => finish(OUTCOME_MORE)}>
          {moreLabel(view.summary?.next)}
        </button>
        {#if view.summary?.next?.can_learn_ahead}
          <button class="btn block soft" disabled={view.busy || aheadBusy} onclick={learnAhead} data-testid="quick-learn-ahead">
            Học trước bài ngày mai
          </button>
        {/if}
        {#if view.summary?.next?.line}
          <p class="muted small next-line" data-testid="quick-next">{view.summary.next.line}</p>
        {/if}
        {#if aheadNote}<p class="muted small next-line" role="status">{aheadNote}</p>{/if}
      {/snippet}
    </StudyDone>
  {/if}
{/if}

<style>
  /* Lối thoát khi chưa có StudyHead (đang soạn gói, đang trả lời câu dò). */
  .qbar {
    margin: -6px 0 6px;
  }
  a.exit {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 44px;
    margin-left: -10px;
    padding: 0 12px 0 10px;
    border-radius: 12px;
    color: var(--muted);
    font-weight: 600;
    font-size: var(--fs-sm);
    text-decoration: none;
    touch-action: manipulation;
    transition:
      background-color var(--dur-fast),
      color var(--dur-fast),
      transform var(--dur-fast) var(--ease);
  }
  a.exit:active {
    transform: scale(0.96);
    background: var(--theme-soft);
  }
  @media (hover: hover) {
    a.exit:hover {
      background: var(--theme-soft);
      color: var(--theme-ink);
    }
  }
  .short {
    margin: -4px 0 10px;
  }
  .next-line {
    margin: 2px 0 0;
    text-align: center;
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
