<script>
  /**
   * Câu đang hiện của một lượt ôn hoặc buổi 5 phút: dựng đúng component theo dạng bài máy chủ chọn
   * (thẻ lật, chọn nghĩa, gõ cách đọc) kèm các nút trả lời. `view` là bản chụp trạng thái của
   * ReviewSession, `session` là chính phiên đó.
   */
  import { exerciseType } from '../review-session.js';
  import FlipCard from './FlipCard.svelte';
  import ChoiceCard from './ChoiceCard.svelte';
  import KanaInput from './KanaInput.svelte';
  import EditableField from './EditableField.svelte';

  let { view, session, allowItemActions = true } = $props();

  const GRADES = [
    { rating: 'again', label: 'Quên', key: '1' },
    { rating: 'hard', label: 'Khó', key: '2' },
    { rating: 'good', label: 'Được', key: '3' },
    { rating: 'easy', label: 'Dễ', key: '4' },
  ];

  const card = $derived(view.current);
  const type = $derived(exerciseType(card));
  const isKanji = $derived(card?.skill === 'kanji');

  function setItem(kind) {
    if (!card || view.busy) return;
    const name = card.word?.written ?? card.kanji?.literal ?? '';
    const what = isKanji ? 'chữ' : 'từ';
    if (kind === 'drop' && !confirm(`Bỏ ${what} «${name}»? Mục này sẽ không hiện lại.`)) return;
    session.setItem(kind);
  }

  function onKey(e) {
    if (!card || view.busy || e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;
    // Nút đang focus (như «Sửa») tự xử lý Enter và phím cách.
    if (view.feedback && (e.key === 'Enter' || e.key === ' ') && !(e.target instanceof HTMLButtonElement)) {
      e.preventDefault();
      session.next();
      return;
    }
    if (type !== 'flip') return;
    if (!view.flipped && (e.key === ' ' || e.key === 'Enter')) {
      e.preventDefault();
      session.flip();
      return;
    }
    const g = view.flipped && GRADES.find((x) => x.key === e.key);
    if (g) session.grade(g.rating);
  }
</script>

<svelte:window onkeydown={onKey} />

{#if card}
  {#key card.card_id}
    {#if type === 'choice'}
      <ChoiceCard {card} feedback={view.feedback} busy={view.busy} onchoose={(o) => session.choose(o)} />
    {:else if type === 'kana_input'}
      <KanaInput {card} feedback={view.feedback} busy={view.busy} onsubmit={(t) => session.type(t)} />
    {:else}
      <FlipCard
        {card}
        flipped={view.flipped}
        onflip={() => session.flip()}
        onmeaningsaved={(v) => session.updateMeaning(card.item_id, v)}
      />
    {/if}
  {/key}

  <!-- Sau khi trả lời, nghĩa sai thì sửa ngay tại đây (trước đó đáp án vẫn được giữ kín). -->
  {#if type !== 'flip' && view.feedback && card.word}
    <div class="edit-meaning">
      <EditableField
        itemId={card.word.id}
        field="meanings_vi"
        label="Nghĩa tiếng Việt"
        list
        value={card.word.meanings_vi?.value ?? []}
        origin={card.word.meanings_vi?.origin ?? ''}
        placeholder="Chưa có"
        onsaved={(v) => session.updateMeaning(card.item_id, v)}
      />
    </div>
  {/if}

  <div class="actions">
    {#if type === 'flip'}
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
    {:else if view.feedback}
      <button class="btn primary block" disabled={view.busy} onclick={() => session.next()}>Tiếp</button>
    {/if}
    {#if allowItemActions}
      <div class="secondary">
        <button class="btn link" disabled={view.busy} onclick={() => setItem('known')}>Đã biết</button>
        <button class="btn link" disabled={view.busy} onclick={() => setItem('drop')}>
          {isKanji ? 'Bỏ chữ này' : 'Bỏ từ này'}
        </button>
      </div>
    {/if}
  </div>
{/if}

<style>
  .edit-meaning {
    margin-top: 12px;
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
</style>
