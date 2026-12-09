<script>
  import { href } from '../router.js';

  /** card: một phần tử của /api/review/queue; flipped: đã lật chưa; onflip: bấm để lật. */
  let { card, flipped, onflip } = $props();

  const word = $derived(card.word);
  const kanaOnly = $derived(word.written === word.reading);
  const prompt = $derived(
    card.skill !== 'reading'
      ? 'Từ này nghĩa là gì?'
      : kanaOnly
        ? 'Đọc to từ này (viết bằng kana), rồi lật để kiểm tra.'
        : 'Từ này đọc thế nào?',
  );
</script>

<div
  class="flip card"
  class:flipped
  role="button"
  tabindex="0"
  aria-label={flipped ? 'Mặt sau của thẻ' : 'Bấm để lật thẻ'}
  onclick={() => !flipped && onflip()}
  onkeydown={(e) => {
    if (!flipped && (e.key === 'Enter' || e.key === ' ')) {
      e.preventDefault();
      onflip();
    }
  }}
>
  <div class="meta">
    <span class="badge">{card.skill === 'reading' ? 'Đọc được' : 'Hiểu nghĩa'}</span>
    {#if word.jlpt_level}<span class="badge">N{word.jlpt_level}</span>{/if}
    {#if card.state === 'new'}<span class="badge">Từ mới</span>{/if}
  </div>

  <div class="front">
    {#if card.skill === 'meaning' && !kanaOnly}
      <div class="reading ja">{word.reading}</div>
    {/if}
    <div class="written ja">{word.written}</div>
    {#if !flipped}
      <p class="muted">{prompt}</p>
      <p class="muted small">Chạm vào thẻ để xem đáp án</p>
    {/if}
  </div>

  {#if flipped}
    <div class="back">
      {#if card.skill === 'reading' || kanaOnly}
        <div class="answer-reading ja">{word.reading}</div>
      {/if}
      <div class="label muted small">Nghĩa (tiếng Anh, tạm)</div>
      {#if word.meanings.length}
        <ol class="meanings">
          {#each word.meanings as m, i (i)}
            <li>{m}</li>
          {/each}
        </ol>
      {:else}
        <p class="muted">Chưa có nghĩa trong dữ liệu.</p>
      {/if}
      {#if word.kanji.length}
        <div class="label muted small">Chữ Hán trong từ</div>
        <div class="chips">
          {#each word.kanji as k (k)}
            <a class="chip ja" href={href('kanji', k)} onclick={(e) => e.stopPropagation()}>{k}</a>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .flip {
    min-height: 300px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    cursor: pointer;
    user-select: none;
  }
  .flip.flipped {
    cursor: default;
    user-select: text;
  }
  .meta {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .front {
    text-align: center;
    padding: 12px 0;
  }
  .reading {
    font-size: 1.1rem;
    color: var(--muted);
  }
  .written {
    font-size: 3rem;
    font-weight: 600;
    line-height: 1.2;
    word-break: keep-all;
  }
  .back {
    border-top: 1px dashed var(--line);
    padding-top: 12px;
    display: grid;
    gap: 8px;
  }
  .answer-reading {
    font-size: 1.8rem;
    text-align: center;
    color: var(--theme);
  }
  .meanings {
    margin: 0;
    padding-left: 22px;
    font-size: 1.05rem;
  }
  .label {
    margin-top: 4px;
  }
</style>
