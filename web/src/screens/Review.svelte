<script>
  import { onMount } from 'svelte';
  import { api } from '../api.js';
  import { ReviewSession } from '../review-session.js';
  import ExerciseCard from '../components/ExerciseCard.svelte';
  import ProbeBox from '../components/ProbeBox.svelte';
  import { ProbeSession } from '../probe-session.js';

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
      nextDue: s.nextDue,
      flipped: s.flipped,
      feedback: s.feedback,
      reviewed: s.reviewed,
      minutes: s.minutesStudied,
      probes: s.probes,
    };
  }

  const session = new ReviewSession({ api, onChange: (s) => (view = snapshot(s)) });
  let view = $state.raw(snapshot(session));
  // Câu dò xen vào lượt: hỏi lần lượt trước các thẻ; mỗi câu chỉ hỏi một lần trong lượt này.
  let probesDone = $state([]);
  const probe = $derived(view.probes?.find((p) => !probesDone.includes(p.id)) ?? null);
  const probeSession = $derived(probe ? new ProbeSession({ probe, api }) : null);

  function formatTime(iso) {
    const d = new Date(iso);
    return d.toLocaleString('vi-VN', { hour: '2-digit', minute: '2-digit', day: '2-digit', month: '2-digit' });
  }

  onMount(() => session.load());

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
  <p class="error">{view.error}</p>
{/if}
{#if view.notice}
  <p class="muted small">{view.notice}</p>
{/if}

{#if view.loading && !view.current}
  <p class="muted">Đang tải thẻ…</p>
{:else if view.loadFailed && !view.current}
  <section class="card done">
    <h1>Chưa tải được thẻ ôn</h1>
    <p class="muted">Chưa biết còn thẻ nào đến hạn. Kiểm tra kết nối rồi thử lại.</p>
    <button class="btn block" onclick={() => session.load()} disabled={view.loading}>Thử lại</button>
    <a class="btn link" href="#/">Về màn hình chính</a>
  </section>
{:else if probeSession}
  {#key probe.id}
    <ProbeBox {probeSession} ondone={() => (probesDone = [...probesDone, probe.id])} />
  {/key}
{:else if view.current}
  <p class="progress muted small">
    Còn {view.cards.length} thẻ trong lượt này{#if view.reviewed} · đã ôn {view.reviewed}{/if}
  </p>
  <ExerciseCard {view} {session} />
{:else}
  <section class="card done">
    <h1>Đã ôn hết thẻ đến hạn</h1>
    {#if view.reviewed}
      <p>Lượt này đã ôn {view.reviewed} thẻ trong khoảng {view.minutes} phút.</p>
      {#if vsYesterday}<p class="muted" data-testid="vs-yesterday">{vsYesterday.text}</p>{/if}
    {/if}
    {#if view.nextDue}
      <p class="muted">Thẻ kế tiếp đến hạn lúc {formatTime(view.nextDue)}.</p>
    {:else}
      <p class="muted">Chưa có thẻ nào hẹn ôn lại.</p>
    {/if}
    <button class="btn block" onclick={() => session.load()} disabled={view.loading}>Kiểm tra lại</button>
    <a class="btn link" href="#/lessons">Thêm bài học mới</a>
    <a class="btn link" href="#/">Về màn hình chính</a>
  </section>
{/if}

<style>
  .progress {
    margin: 0 0 8px;
  }
  .done {
    text-align: center;
    display: grid;
    gap: 10px;
  }
  .done h1 {
    font-size: 1.3rem;
    margin: 0;
  }
</style>
