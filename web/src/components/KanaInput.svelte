<script>
  import FillBadge from './FillBadge.svelte';
  /**
   * «Gõ cách đọc bằng kana»: hiện chữ viết, sếp gõ cách đọc; máy chủ chấm (katakana và khoảng trắng
   * không tính là sai). Chưa có bộ đổi romaji: cần bàn phím tiếng Nhật (kana).
   */
  import { deskFocus } from '../desk-focus.js';
  import { hasLatin } from '../kana.js';
  import ResultBanner from './ResultBanner.svelte';
  import HintLadder from './HintLadder.svelte';

  let { card, feedback = null, busy = false, onsubmit, ladder = null } = $props();

  let typed = $state('');
  const word = $derived(card.word);
  const latin = $derived(hasLatin(typed));
  const long = $derived([...word.written].length > 4);
  // Nghĩa để biết đang hỏi từ nào khi một chữ viết có nhiều cách đọc (今日: きょう «hôm nay»,
  // こんにち «ngày nay»).
  const vi = $derived(word.meanings_vi?.value?.length ? word.meanings_vi.value : null);
  const alsoRead = $derived((word.also_read ?? []).join('、'));
  const meaning = $derived((vi ?? word.meanings ?? []).slice(0, 2).join('; '));

  function submit(e) {
    e.preventDefault();
    if (!typed.trim() || feedback || busy) return;
    onsubmit(typed);
  }
</script>

<div class="card raised kana" class:ok={feedback?.correct} class:bad={feedback && !feedback.correct}>
  <div class="meta">
    <span class="badge">Gõ cách đọc</span>
    {#if word.jlpt_level}<span class="badge">N{word.jlpt_level}</span>{/if}
    <FillBadge {card} />
  </div>
  <div class="front">
    <div class="written ja" class:long>{word.written}</div>
    {#if meaning}
      <p class="meaning">“{meaning}”{#if !vi}<span class="muted small"> (tiếng Anh, tạm)</span>{/if}</p>
    {/if}
    <!-- Chữ này có nhiều từ: câu đã lưu cho biết đang hỏi từ nào (chữ thường, không kèm cách đọc). -->
    {#if card.exercise?.homograph?.sentence && !feedback}
      <p class="ja context" data-testid="kana-context">{card.exercise.homograph.sentence}</p>
    {/if}
    <p class="muted small">Gõ cách đọc bằng hiragana hoặc katakana</p>
  </div>
  <form onsubmit={submit}>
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
      use:deskFocus={busy || !!feedback}
    />
    {#if latin && !feedback}
      <p class="notice small">Ô này chỉ nhận kana: bật bàn phím tiếng Nhật (kana) để gõ.</p>
    {/if}
    {#if !feedback}
      <button class="btn primary lg block" type="submit" disabled={busy || !typed.trim()}>Kiểm tra</button>
    {/if}
  </form>
  {#if feedback && alsoRead}
    <p class="muted small also">Cũng đọc là <span class="ja">{alsoRead}</span></p>
  {/if}
  {#if ladder}<HintLadder {ladder} />{/if}
  <!-- Đúng: một dòng (ô nhập đã hiện chữ vừa gõ). Sai: cách đọc đúng hiện rõ đúng một lần. -->
  {#if feedback}
    {#if feedback.correct && (feedback.given ?? '').trim() === feedback.expected}
      <ResultBanner ok title="Đúng rồi." />
    {:else if feedback.correct}
      <!-- Đúng nhưng viết khác (katakana, khoảng trắng): ghi cách đọc chuẩn. -->
      <ResultBanner ok title="Đúng rồi.">
        <span class="ja">{feedback.expected}</span>
      </ResultBanner>
    {:else}
      <ResultBanner title={feedback.gaveUp ? 'Đáp án đã hiện.' : 'Chưa đúng.'}>
        <span class="small muted">Cách đọc đúng</span><br />
        <span class="ja">{feedback.expected}</span>
      </ResultBanner>
    {/if}
  {/if}
</div>

<style>
  .kana {
    display: grid;
    gap: 14px;
  }
  .kana.ok {
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--theme) 40%, transparent), var(--shadow);
  }
  .kana.bad {
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--danger) 35%, transparent), var(--shadow);
  }
  .meta {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .front {
    display: grid;
    justify-items: center;
    gap: 2px;
    padding: 10px 0 4px;
    text-align: center;
  }
  .written {
    font-size: clamp(2.75rem, 12vw, 4rem);
    font-weight: 600;
    line-height: 1.15;
    word-break: keep-all;
    text-wrap: balance;
  }
  .written.long {
    font-size: clamp(2rem, 8vw, 2.6rem);
  }
  .front p {
    margin: 4px 0 0;
  }
  .front .context {
    font-size: var(--fs-lg);
  }
  .also {
    margin: 0;
    text-align: center;
  }
  .front .meaning {
    font-size: var(--fs-lg);
    font-weight: 600;
  }
  form {
    display: grid;
    gap: 10px;
  }
  input {
    width: 100%;
    min-height: 60px;
    padding: 0 14px;
    font-size: 1.6rem;
    border: 2px solid var(--line-strong);
    border-radius: 14px;
    text-align: center;
    background: var(--surface-2);
    transition:
      border-color var(--dur-fast),
      background-color var(--dur-fast),
      box-shadow var(--dur-fast);
  }
  input:focus {
    outline: none;
    border-color: var(--theme);
    background: var(--card);
    box-shadow: 0 0 0 4px color-mix(in srgb, var(--theme) 16%, transparent);
  }
  input::placeholder {
    font-size: 1.1rem;
    color: var(--faint);
  }
  input:disabled {
    opacity: 1;
  }
  input.right {
    border-color: var(--theme);
    background: var(--theme-soft);
    color: var(--theme-ink);
    animation: lg-pop var(--dur-slow) var(--ease-spring);
  }
  input.wrong {
    border-color: var(--danger);
    background: var(--danger-soft);
    color: var(--danger);
    animation: lg-shake var(--dur-slow) var(--ease);
  }
  form p {
    margin: 0;
  }
</style>
