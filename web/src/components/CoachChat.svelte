<script>
  /**
   * Tấm Chat với Coach, mở được ở mọi màn (nút trong App.svelte). Điện thoại: tấm trượt lên gần hết
   * màn; laptop: cột bên phải. Câu hỏi gửi kèm màn đang mở và mục đang xem (coach-chat.js), nên sếp
   * không phải kể lại ngữ cảnh.
   *
   * Lời đáp không chỉ là chữ: Coach chọn trong bộ khối cố định (ChatBlock), kèm thẻ đề xuất chờ sếp
   * duyệt, phương pháp học đã dùng (ScienceIndicator) và căn cứ bấm xem được. Coach không tự đổi gì:
   * đổi nhịp học chỉ xảy ra khi sếp bấm “Áp dụng”.
   *
   * Mỗi lúc một câu đang chờ. Không có AI thì các câu gợi ý vẫn được app trả lời bằng số thật, có ghi rõ.
   */
  import { tick } from 'svelte';
  import { fade } from 'svelte/transition';
  import { cubicIn, quintOut } from 'svelte/easing';
  import brand from '../../../assets/brand/brand.json';
  import { api } from '../api.js';
  import CoachOrb from './CoachOrb.svelte';
  import ChatBlock from './ChatBlock.svelte';
  import ScienceIndicator from './ScienceIndicator.svelte';
  import {
    chatContext,
    pollDelay,
    POLL_LIMIT,
    isPending,
    paragraphs,
    sourceNote,
    paceProposalText,
    canSend,
    proposalState,
  } from '../coach-chat.js';

  let { route, onclose } = $props();

  // Mở: tấm trượt lên từ cạnh dưới (điện thoại) hay từ cạnh phải (màn rộng); đóng: trượt ra nhanh hơn.
  // Tôn trọng giảm chuyển động. `|global` để vẫn chạy khi App gỡ cả component.
  const media = (q) => typeof matchMedia === 'function' && matchMedia(q).matches;
  const still = () => media('(prefers-reduced-motion: reduce)');
  function sheet(_node, { leaving = false } = {}) {
    const side = media('(min-width: 768px)');
    return {
      duration: still() ? 0 : leaving ? 200 : 360,
      easing: leaving ? cubicIn : quintOut,
      css: (_t, u) => (side ? `transform: translateX(${u * 100}%)` : `transform: translateY(${u * 100}%)`),
    };
  }
  const scrimFade = (node, opts) => fade(node, { ...opts, duration: still() ? 0 : opts?.duration ?? 240 });

  const name = brand.features.coach;
  const ctx = $derived(chatContext(route));

  let turns = $state([]);
  let suggestions = $state([]);
  let aiEnabled = $state(true);
  let maxChars = $state(400);
  let threadId = $state(null);
  let text = $state('');
  let loading = $state(true);
  let error = $state('');
  let listEl = $state();
  let inputEl = $state();
  let panel = $state();
  // Trạng thái thẻ đề xuất theo lượt: '' | 'working' | 'applied' | 'accepted' | 'rejected' | 'later' | lỗi.
  let decided = $state({});
  let timer = null;
  let alive = true;

  const busy = $derived(turns.some(isPending));
  const sendable = $derived(canSend(text, { busy, max: maxChars }));

  async function scrollDown() {
    await tick();
    listEl?.scrollTo({ top: listEl.scrollHeight });
  }

  async function load(keepThread) {
    try {
      const d = await api.chatThread(ctx, keepThread ? threadId : undefined);
      if (!alive) return;
      suggestions = d.suggestions ?? [];
      aiEnabled = d.ai_enabled !== false;
      maxChars = d.max_question_chars ?? 400;
      if (keepThread && threadId == null) {
        // Cuộc trò chuyện mới chưa có lượt nào: giữ trống, chỉ lấy câu gợi ý.
      } else {
        turns = d.turns ?? [];
        threadId = d.thread_id ?? null;
      }
      error = '';
      const waiting = turns.find(isPending);
      if (waiting) poll(waiting.id, 0);
      scrollDown();
    } catch (e) {
      error = e.message;
    } finally {
      loading = false;
    }
  }

  function replaceTurn(t) {
    turns = turns.map((x) => (x.id === t.id ? t : x));
  }

  function poll(id, attempt) {
    clearTimeout(timer);
    if (attempt >= POLL_LIMIT) return;
    timer = setTimeout(async () => {
      if (!alive) return;
      try {
        const { turn } = await api.chatTurn(id);
        if (!alive) return;
        replaceTurn(turn);
        if (isPending(turn)) poll(id, attempt + 1);
        else scrollDown();
      } catch {
        poll(id, attempt + 1);
      }
    }, pollDelay(attempt));
  }

  async function send(question, suggestion) {
    if (busy) return;
    error = '';
    try {
      const { turn } = await api.chatAsk({ question, suggestion, thread_id: threadId, ...ctx });
      threadId = turn.thread_id;
      turns = [...turns, turn];
      text = '';
      scrollDown();
      if (isPending(turn)) poll(turn.id, 0);
    } catch (e) {
      error = e.message;
    }
  }

  function submit(e) {
    e.preventDefault();
    if (sendable) send(text.trim(), null);
  }

  function onInputKey(e) {
    // Enter gửi, Shift+Enter xuống dòng; đang gõ tiếng Việt/Nhật (IME) thì Enter thuộc về bộ gõ.
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) submit(e);
  }

  function newThread() {
    clearTimeout(timer);
    threadId = null;
    turns = [];
    decided = {};
    inputEl?.focus();
  }

  async function applyPace(turn) {
    const p = turn.answer.proposal;
    decided = { ...decided, [turn.id]: 'working' };
    try {
      await api.applyPace(p.minutes, 'coach_chat');
      decided = { ...decided, [turn.id]: 'applied' };
    } catch (e) {
      decided = { ...decided, [turn.id]: e.message };
    }
  }

  async function decideMethod(turn, accept) {
    const p = turn.answer.proposal;
    decided = { ...decided, [turn.id]: 'working' };
    try {
      await (accept ? api.coachAccept(p.id) : api.coachReject(p.id));
      decided = { ...decided, [turn.id]: accept ? 'accepted' : 'rejected' };
    } catch (e) {
      decided = { ...decided, [turn.id]: e.message };
    }
  }

  function onKey(e) {
    // Phím gõ trong tấm chat không được lọt ra phím tắt của màn phía sau (Space, 1–4 ở màn ôn tập).
    e.stopPropagation();
    if (e.key === 'Escape') onclose?.();
  }

  $effect(() => {
    // Mở tấm (hoặc đổi màn khi tấm đang mở): tải cuộc trò chuyện gần nhất và câu gợi ý của màn này.
    ctx;
    load(threadId != null || turns.length > 0);
  });

  $effect(() => {
    alive = true;
    panel?.focus({ preventScroll: true });
    return () => {
      alive = false;
      clearTimeout(timer);
    };
  });

  const DONE = { applied: 'Đã áp dụng nhịp mới.', accepted: 'Đã nhận, bắt đầu từ hôm nay.', rejected: 'Đã bỏ qua đề xuất.', later: 'Để sau. Sếp áp dụng được ở Lộ trình bất cứ lúc nào.', closed: 'Đề xuất này đã khép lại.' };
</script>

<button class="scrim" type="button" tabindex="-1" aria-label="Đóng trò chuyện" onclick={() => onclose?.()} in:scrimFade|global out:scrimFade|global={{ duration: 180 }}></button>
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section class="chat" id="coach-chat" in:sheet|global out:sheet|global={{ leaving: true }} role="dialog" aria-modal="true" aria-label="Trò chuyện với {name}" tabindex="-1" bind:this={panel} onkeydown={onKey}>
  <header>
    <CoachOrb state={busy ? 'analyzing' : aiEnabled ? 'ready' : 'offline'} size={32} decorative />
    <div class="who">
      <strong>{name}</strong>
      <small>{aiEnabled ? 'Trả lời bằng số liệu của app' : 'Chưa kết nối AI: app trả lời các câu gợi ý'}</small>
    </div>
    {#if turns.length}
      <button type="button" class="ghost" onclick={newThread} disabled={busy}>Cuộc mới</button>
    {/if}
    <button type="button" class="ghost close" aria-label="Đóng" onclick={() => onclose?.()}>×</button>
  </header>

  <div class="list" bind:this={listEl} aria-live="polite">
    {#if loading}
      <div class="skeleton sk-block" style="height: 64px"></div>
    {:else if !turns.length}
      <p class="hello">
        Sếp hỏi em về kế hoạch hôm nay, nhịp học, lộ trình hoặc một điểm kiến thức đang xem. Em chỉ trả lời bằng số
        liệu app tính được và nói rõ căn cứ.
      </p>
    {/if}

    {#each turns as t (t.id)}
      <div class="q"><p>{t.question}</p></div>
      {#if isPending(t)}
        <div class="a pending">
          <CoachOrb state="analyzing" size={22} decorative />
          <span>Em đang xem số liệu…</span>
        </div>
      {:else if t.answer}
        {@const a = t.answer}
        {@const state = decided[t.id] ?? proposalState(t.answer?.proposal)}
        <article class="a">
          <!-- Ba lớp tách nhau: lời của Coach (bong bóng), thẻ số liệu do giao diện tự dựng, rồi căn cứ. -->
          <p class="a-who"><CoachOrb state="idle" size={18} decorative /> {name}</p>
          <div class="msg">
            {#each paragraphs(a.text) as para, i (i)}<p>{para}</p>{/each}
          </div>

          {#if a.blocks?.length}
            <div class="ui">
              {#each a.blocks as b (b.id)}<ChatBlock block={b} />{/each}
            </div>
          {/if}

          {#if a.proposal}
            <div class="proposal">
              <span class="eyebrow">Đề xuất chờ sếp duyệt</span>
              {#if a.proposal.type === 'pace'}
                <strong>{paceProposalText(a.proposal)}</strong>
                {#if a.proposal.warning}<p class="warn">{a.proposal.warning}</p>{/if}
              {:else}
                <strong>Thử trong {a.proposal.days} ngày</strong>
                <p>{a.proposal.text}</p>
              {/if}
              {#if DONE[state]}
                <p class="done">{DONE[state]}</p>
              {:else}
                {#if state && state !== 'working'}<p class="warn" role="alert">{state}</p>{/if}
                <div class="row">
                  {#if a.proposal.type === 'pace'}
                    <button type="button" class="primary" disabled={state === 'working'} onclick={() => applyPace(t)}>Áp dụng</button>
                    <button type="button" class="quiet" disabled={state === 'working'} onclick={() => (decided = { ...decided, [t.id]: 'later' })}>Để sau</button>
                  {:else}
                    <button type="button" class="primary" disabled={state === 'working'} onclick={() => decideMethod(t, true)}>Đồng ý thử</button>
                    <button type="button" class="quiet" disabled={state === 'working'} onclick={() => decideMethod(t, false)}>Bỏ qua</button>
                  {/if}
                </div>
              {/if}
            </div>
          {/if}

          {#if a.next}<p class="next"><span aria-hidden="true">→</span> {a.next}</p>{/if}

          {#if a.methods?.length}
            <ScienceIndicator ids={a.methods.map((m) => m.id)} situation="coach_advice" reason="Lời tư vấn này dựa trên phương pháp học dưới đây." />
          {/if}

          {#if a.evidence?.length || a.insight_saved || sourceNote(t)}<div class="sources">
          {#if a.evidence?.length}
            <details class="evidence">
              <summary>Căn cứ ({a.evidence.length})</summary>
              <dl>
                {#each a.evidence as e (e.key)}
                  <div><dt>{e.label}</dt><dd>{e.value}</dd></div>
                {/each}
              </dl>
            </details>
          {/if}
          {#if a.insight_saved}<p class="meta">Em đã ghi lại một nhận định từ câu trả lời này (xem ở màn {name}).</p>{/if}
          {#if sourceNote(t)}<p class="meta">{sourceNote(t)}</p>{/if}
          </div>{/if}
        </article>
      {/if}
    {/each}
  </div>

  <footer>
    {#if error}<p class="warn" role="alert">{error}</p>{/if}
    {#if suggestions.length && !busy}
      <div class="chips" role="group" aria-label="Câu gợi ý">
        {#each suggestions as s (s.id)}
          <button type="button" onclick={() => send(s.text, s.id)}>{s.text}</button>
        {/each}
      </div>
    {/if}
    <form onsubmit={submit}>
      <label class="sr-only" for="coach-chat-input">Câu hỏi cho {name}</label>
      <textarea
        id="coach-chat-input"
        rows="1"
        maxlength={maxChars}
        placeholder={busy ? 'Em đang trả lời câu trước…' : 'Hỏi Coach…'}
        bind:value={text}
        bind:this={inputEl}
        onkeydown={onInputKey}
        disabled={busy}
      ></textarea>
      <button type="submit" class="send" disabled={!sendable} aria-label="Gửi">
        <svg viewBox="0 0 20 20" width="18" height="18" aria-hidden="true"><path d="M3 10h13M11 5l5 5-5 5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" /></svg>
      </button>
    </form>
  </footer>
</section>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 40;
    border: 0;
    background: rgba(20, 43, 37, 0.32);
  }
  .chat {
    position: fixed;
    z-index: 41;
    left: 0;
    right: 0;
    bottom: 0;
    height: min(88dvh, 760px);
    display: grid;
    grid-template-rows: auto 1fr auto;
    /* Nền sáng như một cuộc trò chuyện; bong bóng và thẻ số liệu tách khỏi nền bằng màu và viền. */
    background: var(--card);
    border-radius: var(--radius-lg) var(--radius-lg) 0 0;
    box-shadow: var(--shadow-lg);
    outline: none;
  }
  @media (min-width: 768px) {
    .chat {
      left: auto;
      top: 0;
      height: auto;
      /* 400–480px trên máy tính: đủ chỗ cho thẻ số liệu mà không che hết màn. */
      width: min(clamp(400px, 34vw, 480px), 100vw);
      border-radius: var(--radius-lg) 0 0 var(--radius-lg);
    }
  }
  header {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 12px 12px 10px 16px;
    border-bottom: 1px solid var(--line);
  }
  .who {
    display: grid;
    min-width: 0;
    flex: 1;
    line-height: 1.25;
  }
  .who small {
    color: var(--muted);
    font-size: var(--fs-xs);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ghost {
    min-height: 44px;
    min-width: 44px;
    padding: 0 10px;
    border: 0;
    border-radius: 12px;
    background: transparent;
    color: var(--theme-ink);
    font: inherit;
    font-size: var(--fs-sm);
    font-weight: 650;
  }
  .ghost.close {
    font-size: 1.5rem;
    color: var(--muted);
    line-height: 1;
  }
  .ghost:disabled {
    opacity: 0.5;
  }
  .list {
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 14px max(14px, env(safe-area-inset-right)) 14px max(14px, env(safe-area-inset-left));
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .hello {
    margin: 0;
    color: var(--muted);
    font-size: var(--fs-sm);
  }
  .q {
    align-self: flex-end;
    max-width: 86%;
    padding: 9px 13px;
    border-radius: 16px 16px 4px 16px;
    background: var(--theme);
    color: #fff;
  }
  .q p {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .a {
    display: grid;
    gap: 10px;
    min-width: 0;
  }
  .a p {
    margin: 0;
    line-height: 1.55;
    overflow-wrap: anywhere;
  }
  .a-who {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--muted);
    font-size: var(--fs-xs);
    font-weight: 650;
  }
  .msg {
    justify-self: start;
    max-width: 94%;
    display: grid;
    gap: 8px;
    padding: 10px 13px;
    border-radius: 4px 16px 16px 16px;
    background: var(--surface-2);
    border: 1px solid var(--line);
  }
  .ui {
    display: grid;
    gap: 8px;
  }
  .sources {
    display: grid;
    gap: 4px;
    padding-top: 6px;
    border-top: 1px dashed var(--line);
  }
  .a.pending {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--muted);
    font-size: var(--fs-sm);
  }
  .next {
    padding: 9px 12px;
    border-radius: var(--radius-sm);
    background: var(--theme-soft);
    color: var(--theme-ink);
    font-weight: 600;
  }
  .proposal {
    display: grid;
    gap: 6px;
    padding: 12px;
    border: 1px solid var(--line-strong);
    border-left: 3px solid var(--theme);
    border-radius: var(--radius);
    background: var(--card);
  }
  .eyebrow {
    font-size: var(--fs-xs);
    color: var(--muted);
    font-weight: 650;
  }
  .row {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    margin-top: 4px;
  }
  .primary,
  .quiet {
    min-height: 44px;
    padding: 0 16px;
    border-radius: 12px;
    font: inherit;
    font-weight: 650;
  }
  .primary {
    border: 0;
    background: var(--theme);
    color: #fff;
  }
  .quiet {
    border: 1px solid var(--line-strong);
    background: transparent;
    color: var(--text);
  }
  .primary:disabled,
  .quiet:disabled {
    opacity: 0.55;
  }
  .warn {
    margin: 0;
    color: var(--warn);
    font-size: var(--fs-sm);
  }
  .done {
    color: var(--theme-ink);
    font-weight: 600;
  }
  .evidence {
    font-size: var(--fs-sm);
  }
  .evidence summary {
    min-height: 36px;
    display: inline-flex;
    align-items: center;
    color: var(--muted);
    cursor: pointer;
  }
  .evidence dl {
    margin: 4px 0 0;
    display: grid;
    gap: 6px;
  }
  .evidence dl div {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    padding-bottom: 6px;
    border-bottom: 1px solid var(--line);
  }
  .evidence dt {
    color: var(--muted);
  }
  .evidence dd {
    margin: 0;
    font-weight: 650;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .meta {
    color: var(--faint);
    font-size: var(--fs-xs);
  }
  footer {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
    padding: 10px max(12px, env(safe-area-inset-right)) calc(10px + env(safe-area-inset-bottom)) max(12px, env(safe-area-inset-left));
    border-top: 1px solid var(--line);
    background: var(--card);
  }
  .chips {
    display: flex;
    flex-wrap: nowrap;
    gap: 6px;
    overflow-x: auto;
    scrollbar-width: none;
    padding-bottom: 2px;
  }
  .chips button {
    flex: none;
    min-height: 40px;
    padding: 0 12px;
    border: 1px solid var(--line-strong);
    border-radius: 999px;
    background: var(--surface-2);
    color: var(--text);
    font: inherit;
    font-size: var(--fs-sm);
    white-space: nowrap;
  }
  form {
    display: flex;
    align-items: flex-end;
    gap: 8px;
  }
  textarea {
    flex: 1;
    min-height: 44px;
    max-height: 120px;
    padding: 10px 12px;
    border: 1px solid var(--line-strong);
    border-radius: 14px;
    background: var(--bg);
    color: var(--text);
    font: inherit;
    /* 16px để Safari trên iPhone không tự phóng to khi chạm vào ô. */
    font-size: 1rem;
    resize: none;
    field-sizing: content;
  }
  .send {
    flex: none;
    width: 44px;
    height: 44px;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: 14px;
    background: var(--theme);
    color: #fff;
  }
  .send:disabled {
    background: var(--line-strong);
  }
  .ghost:focus-visible,
  .primary:focus-visible,
  .quiet:focus-visible,
  .send:focus-visible,
  .chips button:focus-visible,
  textarea:focus-visible,
  .evidence summary:focus-visible {
    outline: 2px solid var(--theme);
    outline-offset: 2px;
  }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
