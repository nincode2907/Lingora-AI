<script>
  /**
   * «Chọn nghĩa»: hiện từ, sếp chọn một trong các nghĩa (máy chủ soạn phương án từ nghĩa đã lưu và
   * chấm). Có kết quả thì tô phương án đúng và phương án đã chọn.
   */
  import { plainQuotes } from '../text-decode.js';
  import AnswerOption from './AnswerOption.svelte';
  import ResultBanner from './ResultBanner.svelte';
  import AiNote from './AiNote.svelte';
  import HintLadder from './HintLadder.svelte';
  import { markChoices } from '../choice-mark.js';
  import { hotkeyLabel } from '../answer-keys.js';

  let { card, feedback = null, busy = false, onchoose, ladder = null } = $props();

  // Phương án đã loại bằng gợi ý.
  const eliminated = $derived(new Set((ladder?.shown ?? []).map((h) => h.eliminate).filter(Boolean)));

  // Thẻ kanji cũng có câu «chọn nghĩa» (máy chủ dựng từ nghĩa tiếng Việt đã lưu của chữ).
  const kanji = $derived(card.kanji ?? null);
  const word = $derived(
    card.word ?? { written: kanji?.literal ?? '', reading: kanji?.literal ?? '', jlpt_level: kanji?.jlpt_level ?? null },
  );
  const kanaOnly = $derived(word.written === word.reading);
  const long = $derived([...word.written].length > 4);
  // Ghi chú đã lưu của từ (cảnh báo Hán Việt dễ nhầm): chỉ hiện khi trả lời sai và thật sự có nội dung.
  const note = $derived(word.han_viet_warning?.value ? word.han_viet_warning : null);
  // Nghĩa tiếng Việt của chữ Hán do AI soạn thì ghi nguồn sau khi trả lời.
  const kanjiAi = $derived(kanji?.meanings_vi?.origin === 'ai');
  // Tô đúng/sai từng phương án; sai mà không phương án nào khớp đáp án thì `missing` hiện thành dòng riêng.
  const marked = $derived(markChoices(card.exercise.options, feedback));
</script>

<div class="card raised choice" class:ok={feedback?.correct} class:bad={feedback && !feedback.correct}>
  <div class="meta">
    <span class="badge">Chọn nghĩa</span>
    {#if word.jlpt_level}<span class="badge">N{word.jlpt_level}</span>{/if}
    {#if card.early}<span class="badge warn" title="Thẻ chưa đến hạn, ôn sớm để buổi học đủ 5 phút">Ôn sớm</span>{/if}
  </div>
  <div class="front">
    {#if !kanaOnly}<div class="reading ja">{word.reading}</div>{/if}
    <div class="written ja" class:long>{word.written}</div>
    <p class="muted">{kanji ? 'Chữ này nghĩa là gì?' : 'Từ này nghĩa là gì?'}</p>
  </div>
  <div class="options">
    {#each card.exercise.options as opt, i (i)}
      <AnswerOption
        right={marked.marks[i] === 'right'}
        wrong={marked.marks[i] === 'wrong'}
        dim={marked.marks[i] === 'dim'}
        eliminated={!feedback && eliminated.has(opt)}
        disabled={busy || !!feedback}
        hotkey={feedback ? '' : hotkeyLabel(i)}
        onclick={() => onchoose(opt)}
      >
        {plainQuotes(opt)}
      </AnswerOption>
    {/each}
  </div>
  {#if ladder}<HintLadder {ladder} />{/if}
  {#if feedback && kanjiAi}<AiNote fields={['nghĩa tiếng Việt của chữ']} />{/if}
  <!-- Phương án đã có ✓ / ✕ nên chỉ một dòng kết quả; chỉ nhắc đáp án khi không phương án nào khớp. -->
  {#if feedback}
    {#if feedback.correct}
      <ResultBanner ok title="Đúng rồi." />
    {:else}
      {#if marked.missing}
        <ResultBanner title={feedback.gaveUp ? 'Đáp án đã hiện.' : 'Chưa đúng.'}>Đáp án đúng: <strong>{marked.missing}</strong></ResultBanner>
      {:else}
        <ResultBanner title={feedback.gaveUp ? 'Đáp án đã hiện.' : 'Chưa đúng.'} />
      {/if}
      {#if note}
        <div class="note">
          <span class="ic" aria-hidden="true">⚠</span>
          <span class="txt">{note.value}</span>
        </div>
        <AiNote fields={note.origin === 'ai' ? ['cảnh báo Hán Việt'] : []} />
      {/if}
    {/if}
  {/if}
</div>

<style>
  .choice {
    display: grid;
    gap: 14px;
    transition: border-color var(--dur), box-shadow var(--dur);
  }
  .choice.ok {
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--theme) 40%, transparent), var(--shadow);
  }
  .choice.bad {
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
    padding: 10px 0 6px;
    text-align: center;
  }
  .reading {
    color: var(--muted);
    font-size: var(--fs-lg);
    letter-spacing: 0.04em;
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
    margin: 6px 0 0;
  }
  .options {
    display: grid;
    gap: 8px;
  }
  .note .ic {
    flex: none;
  }
  .note .txt {
    min-width: 0;
  }
  .note {
    display: flex;
    align-items: baseline;
    gap: 8px;
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    background: var(--warn-soft);
    color: var(--warn);
    font-size: var(--fs-sm);
  }
</style>
