<script>
  import { onMount } from 'svelte';
  import { api } from '../api.js';
  import FlipCard from '../components/FlipCard.svelte';

  const GRADES = [
    { rating: 'again', label: 'Quên', key: '1' },
    { rating: 'hard', label: 'Khó', key: '2' },
    { rating: 'good', label: 'Được', key: '3' },
    { rating: 'easy', label: 'Dễ', key: '4' },
  ];

  let cards = $state([]);
  let loading = $state(true);
  let busy = $state(false);
  let error = $state('');
  // Lần tải gần nhất thất bại: không được báo «đã ôn hết», vì chưa biết hàng đợi thật.
  let loadFailed = $state(false);
  // Báo nhẹ khi thẻ bị gỡ vì từ đã bị bỏ hoặc đánh dấu «đã biết» ở thiết bị khác.
  let notice = $state('');
  let nextDue = $state(null);
  let flipped = $state(false);
  let reviewed = $state(0);

  // Lúc thẻ hiện lên: ghi kèm lượt trả lời (thời gian trả lời tính từ đây tới lúc bấm mức).
  let shownAt = '';
  let shownPerf = 0;

  const current = $derived(cards[0] ?? null);

  function startCard() {
    flipped = false;
    shownAt = new Date().toISOString();
    shownPerf = performance.now();
  }

  async function load() {
    loading = true;
    error = '';
    try {
      const q = await api.queue();
      cards = q.cards;
      nextDue = q.next_due;
      loadFailed = false;
      startCard();
    } catch (e) {
      error = e.message;
      loadFailed = true;
    } finally {
      loading = false;
    }
  }

  async function next() {
    if (cards.length === 0) await load();
    else startCard();
  }

  async function grade(rating) {
    if (!current || busy || !flipped) return;
    busy = true;
    error = '';
    notice = '';
    const responseMs = Math.max(0, Math.round(performance.now() - shownPerf));
    try {
      await api.answer(current.card_id, {
        rating,
        response_ms: responseMs,
        shown_at: shownAt,
        exercise_type: 'flip',
      });
      reviewed += 1;
      cards = cards.slice(1);
      await next();
    } catch (e) {
      if (e.status === 409 || e.status === 404) {
        // Máy chủ không nhận lượt này (từ đã bị bỏ / đã biết ở thiết bị khác, hoặc thẻ không còn):
        // gỡ mọi thẻ của từ đó khỏi danh sách đang giữ rồi tải lại hàng đợi từ máy chủ.
        const itemId = current.item_id;
        notice = e.message;
        cards = cards.filter((c) => c.item_id !== itemId);
        await load();
      } else {
        error = e.message;
      }
    } finally {
      busy = false;
    }
  }

  async function setItem(kind) {
    if (!current || busy) return;
    const word = current.word;
    if (kind === 'drop' && !confirm(`Bỏ từ «${word.written}»? Từ này sẽ không hiện lại.`)) return;
    busy = true;
    error = '';
    notice = '';
    try {
      if (kind === 'drop') await api.drop(current.item_id);
      else await api.known(current.item_id);
      const itemId = current.item_id;
      cards = cards.filter((c) => c.item_id !== itemId);
      await next();
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }

  function onKey(e) {
    if (!current || busy || e.target instanceof HTMLInputElement) return;
    if (!flipped && (e.key === ' ' || e.key === 'Enter')) {
      e.preventDefault();
      flipped = true;
      return;
    }
    const g = flipped && GRADES.find((x) => x.key === e.key);
    if (g) grade(g.rating);
  }

  function formatTime(iso) {
    const d = new Date(iso);
    return d.toLocaleString('vi-VN', { hour: '2-digit', minute: '2-digit', day: '2-digit', month: '2-digit' });
  }

  onMount(load);
</script>

<svelte:window onkeydown={onKey} />

{#if error}
  <p class="error">{error}</p>
{/if}
{#if notice}
  <p class="muted small">{notice}</p>
{/if}

{#if loading && !current}
  <p class="muted">Đang tải thẻ…</p>
{:else if loadFailed && !current}
  <section class="card done">
    <h1>Chưa tải được thẻ ôn</h1>
    <p class="muted">Chưa biết còn thẻ nào đến hạn. Kiểm tra kết nối rồi thử lại.</p>
    <button class="btn block" onclick={load} disabled={loading}>Thử lại</button>
    <a class="btn link" href="#/">Về màn hình chính</a>
  </section>
{:else if current}
  <p class="progress muted small">
    Còn {cards.length} thẻ trong lượt này{#if reviewed} · đã ôn {reviewed}{/if}
  </p>

  <FlipCard card={current} {flipped} onflip={() => (flipped = true)} />

  <div class="actions">
    {#if flipped}
      <div class="grades">
        {#each GRADES as g (g.rating)}
          <button class="btn grade {g.rating}" disabled={busy} onclick={() => grade(g.rating)}>
            {g.label}
          </button>
        {/each}
      </div>
    {:else}
      <button class="btn primary block" onclick={() => (flipped = true)}>Lật thẻ</button>
    {/if}
    <div class="secondary">
      <button class="btn link" disabled={busy} onclick={() => setItem('known')}>Đã biết</button>
      <button class="btn link" disabled={busy} onclick={() => setItem('drop')}>Bỏ từ này</button>
    </div>
  </div>
{:else}
  <section class="card done">
    <h1>Đã ôn hết thẻ đến hạn</h1>
    {#if reviewed}<p>Lượt này đã ôn {reviewed} thẻ.</p>{/if}
    {#if nextDue}
      <p class="muted">Thẻ kế tiếp đến hạn lúc {formatTime(nextDue)}.</p>
    {:else}
      <p class="muted">Chưa có thẻ nào hẹn ôn lại.</p>
    {/if}
    <button class="btn block" onclick={load} disabled={loading}>Kiểm tra lại</button>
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
