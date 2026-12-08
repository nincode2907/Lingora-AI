<script>
  import { onMount } from 'svelte';
  import { api } from '../api.js';
  import { ReviewSession } from '../review-session.js';
  import FlipCard from '../components/FlipCard.svelte';

  const GRADES = [
    { rating: 'again', label: 'Quên', key: '1' },
    { rating: 'hard', label: 'Khó', key: '2' },
    { rating: 'good', label: 'Được', key: '3' },
    { rating: 'easy', label: 'Dễ', key: '4' },
  ];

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
      reviewed: s.reviewed,
    };
  }

  const session = new ReviewSession({ api, onChange: (s) => (view = snapshot(s)) });
  let view = $state.raw(snapshot(session));

  function setItem(kind) {
    const word = view.current?.word;
    if (!word || view.busy) return;
    if (kind === 'drop' && !confirm(`Bỏ từ «${word.written}»? Từ này sẽ không hiện lại.`)) return;
    session.setItem(kind);
  }

  function onKey(e) {
    if (!view.current || view.busy || e.target instanceof HTMLInputElement) return;
    if (!view.flipped && (e.key === ' ' || e.key === 'Enter')) {
      e.preventDefault();
      session.flip();
      return;
    }
    const g = view.flipped && GRADES.find((x) => x.key === e.key);
    if (g) session.grade(g.rating);
  }

  function formatTime(iso) {
    const d = new Date(iso);
    return d.toLocaleString('vi-VN', { hour: '2-digit', minute: '2-digit', day: '2-digit', month: '2-digit' });
  }

  onMount(() => session.load());
</script>

<svelte:window onkeydown={onKey} />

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
{:else if view.current}
  <p class="progress muted small">
    Còn {view.cards.length} thẻ trong lượt này{#if view.reviewed} · đã ôn {view.reviewed}{/if}
  </p>

  <FlipCard card={view.current} flipped={view.flipped} onflip={() => session.flip()} />

  <div class="actions">
    {#if view.flipped}
      <div class="grades">
        {#each GRADES as g (g.rating)}
          <button class="btn grade {g.rating}" disabled={view.busy} onclick={() => session.grade(g.rating)}>
            {g.label}
          </button>
        {/each}
      </div>
    {:else}
      <button class="btn primary block" onclick={() => session.flip()}>Lật thẻ</button>
    {/if}
    <div class="secondary">
      <button class="btn link" disabled={view.busy} onclick={() => setItem('known')}>Đã biết</button>
      <button class="btn link" disabled={view.busy} onclick={() => setItem('drop')}>Bỏ từ này</button>
    </div>
  </div>
{:else}
  <section class="card done">
    <h1>Đã ôn hết thẻ đến hạn</h1>
    {#if view.reviewed}<p>Lượt này đã ôn {view.reviewed} thẻ.</p>{/if}
    {#if view.nextDue}
      <p class="muted">Thẻ kế tiếp đến hạn lúc {formatTime(view.nextDue)}.</p>
    {:else}
      <p class="muted">Chưa có thẻ nào hẹn ôn lại.</p>
    {/if}
    <button class="btn block" onclick={() => session.load()} disabled={view.loading}>Kiểm tra lại</button>
    <a class="btn link" href="#/">Về màn hình chính</a>
  </section>
{/if}

<style>
  .progress {
    margin: 0 0 8px;
  }
  .actions {
    margin-top: 14px;
    display: grid;
    gap: 8px;
  }
  .grades {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 8px;
  }
  .grade {
    padding: 0 4px;
  }
  .grade.again {
    color: var(--danger);
  }
  .grade.good {
    background: var(--theme);
    border-color: var(--theme);
    color: #fff;
  }
  .secondary {
    display: flex;
    justify-content: space-between;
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
