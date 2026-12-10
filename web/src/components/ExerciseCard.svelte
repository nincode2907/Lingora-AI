<script>
  /**
   * Câu đang hiện của một lượt ôn hoặc buổi 5 phút: dựng đúng component theo dạng bài máy chủ chọn
   * (thẻ lật, chọn nghĩa, gõ cách đọc; thẻ ngữ pháp: chọn đáp án, điền chỗ trống, sắp xếp câu,
   * ghép cặp) kèm các nút trả lời. `view` là bản chụp trạng thái của
   * ReviewSession, `session` là chính phiên đó.
   */
  import { exerciseType } from '../review-session.js';
  import FlipCard from './FlipCard.svelte';
  import ChoiceCard from './ChoiceCard.svelte';
  import KanaInput from './KanaInput.svelte';
  import GrammarCard from './GrammarCard.svelte';
  import EditableField from './EditableField.svelte';
  import OverrideBar from './OverrideBar.svelte';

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
  const isGrammar = $derived(!!card?.grammar);
  // Chỉ «điền chỗ trống» và «sắp xếp câu» lưu được câu trả lời thành đáp án hợp lệ.
  const canSave = $derived(type === 'cloze' || type === 'ordering');
  const fb = $derived(view.feedback);

  // Câu trả lời của bài ngữ pháp → hàm tương ứng của phiên ôn.
  function answerGrammar(r) {
    if ('choice' in r) session.choose(r.choice);
    else if ('typed' in r) session.fill(r.typed);
    else if ('order' in r) session.arrange(r.order);
    else if ('pairs' in r) session.match(r.pairs);
  }

  function setItem(kind) {
    if (!card || view.busy) return;
    const name = card.word?.written ?? card.kanji?.literal ?? card.grammar?.pattern ?? '';
    const what = isKanji ? 'chữ' : isGrammar ? 'mẫu' : 'từ';
    if (kind === 'drop' && !confirm(`Bỏ ${what} «${name}»? Mục này sẽ không hiện lại.`)) return;
    session.setItem(kind);
  }

  function onKey(e) {
    if (!card || view.busy || e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;
    // Focus đang ở thanh điều hướng, hoặc bảng «Thêm» đang mở: phím thuộc về điều hướng, không chấm hay lật thẻ.
    if (e.target.closest?.('nav') || document.getElementById('more-sheet')) return;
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
    <!-- Thẻ mới hiện lên nhẹ; phím tắt vẫn nhận ngay trong lúc hiệu ứng chạy. -->
    <div class="rise">
      {#if isGrammar && type !== 'flip'}
        <GrammarCard {card} feedback={view.feedback} busy={view.busy} onanswer={answerGrammar} />
      {:else if type === 'choice'}
        <ChoiceCard {card} feedback={view.feedback} busy={view.busy} onchoose={(o) => session.choose(o)} />
      {:else if type === 'kana_input'}
        <KanaInput {card} feedback={view.feedback} busy={view.busy} onsubmit={(t) => session.type(t)} />
      {:else}
        <FlipCard
          {card}
          flipped={view.flipped}
          onflip={() => session.flip()}
          onmeaningsaved={(v, id) => session.updateMeaning(id, v)}
        />
      {/if}
    </div>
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
        onsaved={(v, id) => session.updateMeaning(id, v)}
      />
    </div>
  {/if}

  <!-- Chấm sai oan thì sửa ngay: ghi thêm bản sửa (lượt gốc giữ nguyên), lịch ôn xếp như đã trả lời «Được». -->
  <OverrideBar {fb} busy={view.busy} {canSave} oncount={(save) => session.countCorrect(save)} />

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
          {isKanji ? 'Bỏ chữ này' : isGrammar ? 'Bỏ mẫu này' : 'Bỏ từ này'}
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
    animation: lg-fade var(--dur) var(--ease) backwards;
  }
  .grade {
    padding: 0 4px;
    min-width: 0;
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
