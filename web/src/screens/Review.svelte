<script>
  import { onMount } from 'svelte';
  import { api } from '../api.js';
  import { ReviewSession } from '../review-session.js';
  import ExerciseCard from '../components/ExerciseCard.svelte';
  import ProbeBox from '../components/ProbeBox.svelte';
  import StudyHead from '../components/StudyHead.svelte';
  import StudySkeleton from '../components/StudySkeleton.svelte';
  import StudyDone from '../components/StudyDone.svelte';
  import SessionWrap from '../components/SessionWrap.svelte';
  import { ProbeSession } from '../probe-session.js';
  import LessonIntro from '../components/LessonIntro.svelte';
  import GuidedPractice from '../components/GuidedPractice.svelte';
  import LearnedSummary from '../components/LearnedSummary.svelte';
  import { stageLabel } from '../lesson-intro.js';
  import { nextDueText } from '../study-extras.js';

  // Logic của lượt ôn nằm ở review-session.js (có test); màn hình chỉ hiển thị bản chụp trạng thái.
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
      extra: s.extra,
      extraNote: s.extraNote,
      nextDue: s.nextDue,
      flipped: s.flipped,
      feedback: s.feedback,
      reviewed: s.reviewed,
      minutes: s.minutesStudied,
      probes: s.probes,
      hints: s.hints,
      intro: s.intro,
      guided: s.guidedView,
      log: { learned: [...s.log.learned], fixed: [...s.log.fixed] },
    };
  }

  const session = new ReviewSession({ api, onChange: (s) => (view = snapshot(s)) });
  let view = $state.raw(snapshot(session));
  // Câu dò xen vào lượt: hỏi lần lượt trước các thẻ; mỗi câu chỉ hỏi một lần trong lượt này.
  let probesDone = $state([]);
  const probe = $derived(view.probes?.find((p) => !probesDone.includes(p.id)) ?? null);
  const probeSession = $derived(probe ? new ProbeSession({ probe, api }) : null);

  // Tiến độ lượt: thẻ chấm bằng máy chủ đã tính vào «đã ôn» khi còn hiện kết quả, nên trừ ra khi đếm thẻ còn lại.
  const remaining = $derived(Math.max(0, view.cards.length - (view.feedback ? 1 : 0)));
  const total = $derived(view.reviewed + remaining);

  onMount(() => session.load());
  // Đồng hồ trang giới thiệu chỉ chạy khi app đang hiện (C1).
  onMount(() => {
    const vis = () => session.setHidden(document.visibilityState === 'hidden');
    document.addEventListener('visibilitychange', vis);
    return () => document.removeEventListener('visibilitychange', vis);
  });

  // Lúc mở màn Ôn tập: màn kết thúc liệt kê mục cần củng cố từ các lượt trả lời sau lúc này.
  const startedAt = new Date().toISOString();
  let weak = $state(null);
  let weakLoaded = false;
  $effect(() => {
    if (view.current) {
      weakLoaded = false;
      return;
    }
    if (!view.loading && view.reviewed > 0 && !weakLoaded) {
      weakLoaded = true;
      api
        .weakSince(startedAt)
        .then((r) => (weak = r.items ?? []))
        .catch(() => {});
    }
  });

  // Tổng kết cuối lượt: so với hôm qua (lấy từ /progress, không bắt buộc).
  let vsYesterday = $state(null);
  let vsLoaded = false;
  $effect(() => {
    if (view.current) {
      vsLoaded = false;
      return;
    }
    if (!view.loading && view.reviewed > 0 && !vsLoaded) {
      vsLoaded = true;
      api
        .progress()
        .then((p) => (vsYesterday = p.progress?.vs_yesterday ?? null))
        .catch(() => {});
    }
  });
</script>

{#if view.error}
  <p class="error reveal">{view.error}</p>
{/if}
{#if view.notice}
  <p class="notice small reveal">{view.notice}</p>
{/if}

{#if view.loading && !view.current}
  <StudySkeleton label="Đang tải thẻ" />
{:else if view.loadFailed && !view.current}
  <section class="card raised empty reveal">
    <h1>Chưa tải được thẻ ôn</h1>
    <p>Chưa biết còn thẻ nào đến hạn. Kiểm tra kết nối rồi thử lại.</p>
    <button class="btn primary" onclick={() => session.load()} disabled={view.loading}>Thử lại</button>
    <a class="btn link" href="#/">Về màn hình chính</a>
  </section>
{:else if probeSession}
  {#key probe.id}
    <ProbeBox {probeSession} ondone={() => (probesDone = [...probesDone, probe.id])} />
  {/key}
{:else if view.guided}
  <StudyHead
    label="Kiến thức mới · luyện"
    count="{Math.min(total, view.reviewed + 1)}/{total}"
    done={view.reviewed}
    {total}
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
    label={stageLabel(view.intro.card, true)}
    count="{Math.min(total, view.reviewed + 1)}/{total}"
    done={view.reviewed}
    {total}
  />
  <LessonIntro intro={view.intro} onnext={() => session.introNext()} onskip={() => session.introSkipAll()} />
{:else if view.current}
  <StudyHead
    label={stageLabel(view.current)}
    situation="review"
    count="{Math.min(total, view.reviewed + (view.feedback ? 0 : 1))}/{total}"
    done={view.reviewed}
    {total}
  />
  <ExerciseCard {view} {session} />
{:else}
  <StudyDone title={view.log.learned.length ? 'Hôm nay sếp đã học được gì?' : view.reviewed ? (view.extra ? 'Đã xong buổi ôn' : 'Đã ôn hết thẻ đến hạn') : 'Không còn thẻ nào đến hạn'}>
    {#if view.reviewed}
      <LearnedSummary log={view.log} />
      <SessionWrap {weak} since={startedAt} />
      <p class="eyebrow act">Hoạt động của buổi</p>
      <div class="stats">
        <div class="stat"><strong>{view.reviewed}</strong><span>thẻ đã ôn</span></div>
        <div class="stat"><strong>{view.minutes}</strong><span>phút</span></div>
      </div>
      {#if vsYesterday}<p class="muted" data-testid="vs-yesterday">{vsYesterday.text}</p>{/if}
    {/if}
    {#if view.extraNote}
      <p class="muted" data-testid="review-extra">{view.extraNote}</p>
    {:else if view.nextDue}
      <p class="muted">{nextDueText(view.nextDue)}</p>
    {:else}
      <p class="muted">Chưa có thẻ nào hẹn ôn lại.</p>
    {/if}
    {#snippet actions()}
      {#if view.extra}
        <button class="btn primary lg block" onclick={() => session.load()} disabled={view.loading}>Ôn thêm {view.extra} thẻ</button>
        <a class="btn soft block" href="#/">Kết thúc</a>
      {:else}
        <a class="btn primary lg block" href="#/">Về màn hình chính</a>
        <a class="btn soft block" href="#/lessons">Thêm bài học mới</a>
        <button class="btn link" onclick={() => session.load()} disabled={view.loading}>Kiểm tra lại</button>
      {/if}
    {/snippet}
  </StudyDone>
{/if}

<style>
  .stats {
    width: 100%;
    max-width: 320px;
    grid-template-columns: repeat(2, 1fr);
  }
  .act {
    margin: 4px 0 -4px;
  }
  .stat {
    justify-items: center;
    padding: 14px;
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
