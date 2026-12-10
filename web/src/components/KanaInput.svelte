<script>
  /**
   * «Gõ cách đọc bằng kana»: hiện chữ viết, sếp gõ cách đọc; máy chủ chấm (katakana và khoảng trắng
   * không tính là sai). Chưa có bộ đổi romaji: cần bàn phím tiếng Nhật (kana).
   */
  import { hasLatin } from '../kana.js';

  let { card, feedback = null, busy = false, onsubmit } = $props();

  let typed = $state('');
  const word = $derived(card.word);
  const latin = $derived(hasLatin(typed));
  // Nghĩa để biết đang hỏi từ nào khi một chữ viết có nhiều cách đọc (今日: きょう «hôm nay»,
  // こんにち «ngày nay»).
  const vi = $derived(word.meanings_vi?.value?.length ? word.meanings_vi.value : null);
  const meaning = $derived((vi ?? word.meanings ?? []).slice(0, 2).join('; '));

  function submit(e) {
    e.preventDefault();
    if (!typed.trim() || feedback || busy) return;
    onsubmit(typed);
  }
</script>

<div class="card kana">
  <div class="meta">
    <span class="badge">Gõ cách đọc</span>
    {#if word.jlpt_level}<span class="badge">N{word.jlpt_level}</span>{/if}
  </div>
  <div class="front">
    <div class="written ja">{word.written}</div>
    {#if meaning}
      <p class="meaning">«{meaning}»{#if !vi}<span class="muted small"> (tiếng Anh, tạm)</span>{/if}</p>
    {/if}
    <p class="muted">Gõ cách đọc của từ mang nghĩa này, bằng hiragana hoặc katakana</p>
  </div>
  <form onsubmit={submit}>
    <!-- svelte-ignore a11y_autofocus -->
    <input
      class="ja"
      bind:value={typed}
      lang="ja"
      autocomplete="off"
      autocapitalize="off"
      autocorrect="off"
      spellcheck="false"
      enterkeyhint="done"
      placeholder="ví dụ: がくせい"
      aria-label="Cách đọc"
      disabled={!!feedback}
      class:wrong={feedback && !feedback.correct}
      class:right={feedback?.correct}
      autofocus
    />
    {#if latin && !feedback}
      <p class="muted small">Ô này chỉ nhận kana: bật bàn phím tiếng Nhật (kana) để gõ.</p>
    {/if}
    {#if !feedback}
      <button class="btn primary block" type="submit" disabled={busy || !typed.trim()}>Kiểm tra</button>
    {/if}
  </form>
  {#if feedback}
    <p class="result" class:ok={feedback.correct}>
      {#if feedback.correct}
        Đúng: <span class="ja">{feedback.expected}</span>
      {:else}
        Chưa đúng. Cách đọc: <span class="ja">{feedback.expected}</span>
      {/if}
    </p>
  {/if}
</div>

<style>
  .kana {
    display: grid;
    gap: 12px;
  }
  .meta {
    display: flex;
    gap: 6px;
  }
  .front {
    text-align: center;
  }
  .written {
    font-size: 2.8rem;
    font-weight: 600;
  }
  .front p {
    margin: 4px 0 0;
  }
  .front .meaning {
    font-size: 1.1rem;
  }
  form {
    display: grid;
    gap: 8px;
  }
  input {
    min-height: 52px;
    padding: 0 14px;
    font-size: 1.4rem;
    border: 1px solid var(--line);
    border-radius: 12px;
    text-align: center;
    background: var(--card);
  }
  input.right {
    border-color: var(--theme);
    background: #e7f6f1;
    animation: lg-pop var(--dur-slow) var(--ease);
  }
  input.wrong {
    border-color: var(--danger);
    background: #fdeceb;
    animation: lg-shake var(--dur-slow) var(--ease);
  }
  .result {
    margin: 0;
    color: var(--danger);
    font-weight: 600;
    animation: lg-rise var(--dur) var(--ease) backwards;
    text-align: center;
    font-size: 1.1rem;
  }
  .result.ok {
    color: var(--theme);
  }
</style>
