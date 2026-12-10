<script>
  import brand from '../../../assets/brand/brand.json';
  import { href } from '../router.js';
  import EditableField from './EditableField.svelte';
  import OriginBadge from './OriginBadge.svelte';

  /**
   * Thẻ lật. card: một phần tử của hàng đợi ôn (`word` cho thẻ từ, `kanji` cho thẻ kanji);
   * flipped: đã lật chưa; onflip: bấm để lật; onmeaningsaved(value): sếp vừa sửa nghĩa tiếng Việt
   * ở mặt sau.
   *
   * Kỹ năng: meaning (nhìn từ nhớ nghĩa), reading (nhìn chữ nhớ cách đọc), recall (nhìn nghĩa nhớ
   * từ), kanji (nhìn chữ nhớ nghĩa và âm Hán Việt), usage (mẫu ngữ pháp: nhớ nghĩa và cách dùng;
   * dùng khi mẫu chưa có bài tập dựng sẵn).
   */
  let { card, flipped, onflip, onmeaningsaved = () => {} } = $props();

  const SKILL_LABEL = {
    meaning: 'Hiểu nghĩa',
    reading: 'Đọc được',
    recall: 'Nhìn nghĩa nhớ từ',
    kanji: 'Kanji',
    usage: 'Dùng trong câu',
  };

  const word = $derived(card.word ?? null);
  const kanji = $derived(card.kanji ?? null);
  const grammar = $derived(card.grammar ?? null);
  const grammarVi = $derived(grammar?.meanings_vi?.value?.length ? grammar.meanings_vi : null);
  const kanaOnly = $derived(word ? word.written === word.reading : false);
  const vi = $derived(word?.meanings_vi?.value?.length ? word.meanings_vi : null);
  const meanings = $derived(vi ? vi.value : (word?.meanings ?? []));
  const kanjiVi = $derived(kanji?.meanings_vi?.value?.length ? kanji.meanings_vi : null);
  const warning = $derived(word?.han_viet_warning?.value ? word.han_viet_warning : null);
  const example = $derived(word?.examples?.[0] ?? null);
  const prompt = $derived(
    card.skill === 'usage'
      ? 'Mẫu này nghĩa là gì, dùng khi nào? Nghĩ một câu ví dụ rồi lật thẻ.'
      : card.skill === 'kanji'
        ? 'Chữ này nghĩa là gì, âm Hán Việt là gì?'
        : card.skill === 'recall'
          ? 'Từ tiếng Nhật nào mang nghĩa này?'
          : card.skill !== 'reading'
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
    <span class="badge">{SKILL_LABEL[card.skill] ?? card.skill}</span>
    {#if word?.jlpt_level}<span class="badge">N{word.jlpt_level}</span>{/if}
    {#if grammar?.level}<span class="badge">N{grammar.level}</span>{/if}
    {#if card.state === 'new'}<span class="badge">Mới</span>{/if}
  </div>

  <div class="front">
    {#if grammar}
      <div class="written pattern ja">{grammar.pattern}</div>
    {:else if kanji}
      <div class="written ja">{kanji.literal}</div>
    {:else if card.skill === 'recall'}
      <div class="recall-meaning">{meanings.join('; ')}</div>
      {#if !vi}<div class="muted small">Nghĩa tiếng Anh, tạm</div>{/if}
    {:else}
      {#if card.skill === 'meaning' && !kanaOnly}
        <div class="reading ja">{word.reading}</div>
      {/if}
      <div class="written ja">{word.written}</div>
    {/if}
    {#if !flipped}
      <p class="muted">{prompt}</p>
      <p class="muted small">Chạm vào thẻ để xem đáp án</p>
    {/if}
  </div>

  {#if flipped}
    <div class="back">
      {#if grammar}
        <div class="gmeaning">
          {#if grammarVi}
            {grammarVi.value.join('; ')} <OriginBadge origin={grammarVi.origin} aiLabel="AI soạn" />
          {:else if grammar.meaning_en}
            {grammar.meaning_en} <span class="muted small">(tiếng Anh, tạm)</span>
          {/if}
        </div>
        <!-- Giải thích sai thì sửa ngay tại đây; AI soạn lại cũng không ghi đè bản đã sửa. -->
        <EditableField
          itemId={grammar.id}
          field="explanation_vi"
          label="Giải thích"
          multiline
          value={grammar.explanation_vi?.value ?? ''}
          origin={grammar.explanation_vi?.origin ?? ''}
          aiLabel="AI soạn"
          placeholder="Chưa có giải thích (AI soạn ở nền, hoặc tự viết)"
        />
        {#if grammar.explanation_alt?.value}
          <div class="mnemonic">
            <div class="label muted small">Cách giảng khác</div>
            {grammar.explanation_alt.value}
          </div>
        {/if}
        <a class="small" href={href('grammar', String(grammar.id))} onclick={(e) => e.stopPropagation()}>
          Xem mẫu này
        </a>
      {:else if kanji}
        <div class="hanviet">
          {#if kanji.han_viet.length}
            {kanji.han_viet.join(', ')}
            <OriginBadge origin={kanji.han_viet_origin} aiLabel="AI điền" />
          {:else if kanji.han_viet_origin}
            <span class="muted small">Không có âm Hán Việt</span>
            <OriginBadge origin={kanji.han_viet_origin} aiLabel="AI điền" />
          {:else}
            <span class="muted small">Âm Hán Việt: chưa có</span>
          {/if}
        </div>
        {#if kanjiVi}
          <div>{kanjiVi.value.join('; ')} <OriginBadge origin={kanjiVi.origin} /></div>
        {:else if kanji.meanings.length}
          <div>{kanji.meanings.join('; ')} <span class="muted small">(tiếng Anh, tạm)</span></div>
        {/if}
        <div class="muted small ja">
          {#if kanji.on.length}On: {kanji.on.join('、')}{/if}
          {#if kanji.kun.length}&nbsp;· Kun: {kanji.kun.join('、')}{/if}
        </div>
        {#if kanji.mnemonic?.value}
          <div class="mnemonic">
            <div class="label muted small">
              Mẹo nhớ {kanji.mnemonic.origin === 'ai' ? `do ${brand.features.coach} nghĩ ra, không phải nguồn gốc thật của chữ` : ''}
            </div>
            {kanji.mnemonic.value}
          </div>
        {/if}
        <a class="small" href={href('kanji', kanji.literal)} onclick={(e) => e.stopPropagation()}>Xem chữ này</a>
      {:else}
        {#if card.skill === 'recall'}
          <div class="answer-word ja">{word.written}</div>
          {#if !kanaOnly}<div class="answer-reading ja">{word.reading}</div>{/if}
        {:else if card.skill === 'reading' || kanaOnly}
          <div class="answer-reading ja">{word.reading}</div>
        {/if}
        <!-- Nghĩa sai thì sửa ngay tại đây, không phải rời lượt ôn. -->
        <EditableField
          itemId={word.id}
          field="meanings_vi"
          label="Nghĩa tiếng Việt"
          list
          value={vi?.value ?? []}
          origin={vi?.origin ?? ''}
          placeholder="Chưa có"
          onsaved={onmeaningsaved}
        />
        {#if !vi && card.skill !== 'recall'}
          {#if word.meanings.length}
            <div class="label muted small">Nghĩa tiếng Anh (JMdict, tạm)</div>
            <ol class="meanings">
              {#each word.meanings as m, i (i)}
                <li>{m}</li>
              {/each}
            </ol>
          {:else}
            <p class="muted">Chưa có nghĩa trong dữ liệu.</p>
          {/if}
        {/if}
        {#if word.han_viet?.value}
          <div class="small">
            Hán Việt: <strong class="hv">{word.han_viet.value}</strong>
            <OriginBadge origin={word.han_viet.origin} />
          </div>
        {/if}
        {#if warning}
          <div class="warning small">⚠ {warning.value}</div>
        {/if}
        {#if example}
          <div class="example">
            <div class="ja">{example.text}</div>
            {#if example.translation_vi}<div class="muted small">{example.translation_vi.value}</div>{/if}
          </div>
        {/if}
        {#if word.kanji.length}
          <div class="label muted small">Chữ Hán trong từ</div>
          <div class="chips">
            {#each word.kanji as k (k)}
              <a class="chip ja" href={href('kanji', k)} onclick={(e) => e.stopPropagation()}>{k}</a>
            {/each}
          </div>
        {/if}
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
    transition:
      transform var(--dur-fast) var(--ease),
      border-color var(--dur-fast);
  }
  .flip.flipped {
    cursor: default;
    user-select: text;
  }
  @media (hover: hover) {
    .flip:not(.flipped):hover {
      border-color: var(--theme);
    }
  }
  .flip:not(.flipped):active {
    transform: scale(0.99);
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
  .pattern {
    font-size: 2.2rem;
  }
  .gmeaning {
    font-size: 1.2rem;
    font-weight: 600;
  }
  .recall-meaning {
    font-size: 1.5rem;
    font-weight: 600;
  }
  .back {
    border-top: 1px dashed var(--line);
    padding-top: 12px;
    display: grid;
    gap: 8px;
    /* Lật thẻ: mặt sau hiện lên nhẹ thay vì bật ra ngay. */
    animation: lg-rise var(--dur) var(--ease) backwards;
  }
  .answer-word {
    font-size: 2.4rem;
    text-align: center;
    font-weight: 600;
  }
  .answer-reading {
    font-size: 1.8rem;
    text-align: center;
    color: var(--theme);
  }
  .hanviet,
  .hv {
    font-weight: 700;
    color: var(--theme);
    text-transform: uppercase;
  }
  .hanviet {
    font-size: 1.4rem;
    text-align: center;
  }
  .meanings {
    margin: 0;
    padding-left: 22px;
    font-size: 1.05rem;
  }
  .label {
    margin-top: 4px;
  }
  .warning {
    background: #fff4dc;
    border: 1px solid #f1d79c;
    border-radius: 10px;
    padding: 8px 10px;
  }
  .mnemonic,
  .example {
    background: var(--bg);
    border-radius: 10px;
    padding: 8px 10px;
  }
</style>
