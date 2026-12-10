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
  // Chữ dài (cụm từ, mẫu ngữ pháp) thì hạ cỡ để không tràn thẻ trên điện thoại.
  const frontText = $derived(grammar?.pattern ?? kanji?.literal ?? word?.written ?? '');
  const long = $derived([...frontText].length > 4);
  // Mặt sau nhắc lại từ đã hỏi (mặt trước đã ẩn đi sau khi lật).
  const recap = $derived(
    word && (card.skill === 'meaning' || card.skill === 'reading')
      ? kanaOnly || card.skill === 'reading'
        ? word.written
        : `${word.written} · ${word.reading}`
      : '',
  );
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

<div class="scene">
  <div class="flip" class:flipped>
    <!-- Mặt trước: cả thẻ là một nút lật. -->
    <div
      class="face front card raised"
      role="button"
      tabindex={flipped ? -1 : 0}
      inert={flipped}
      aria-label="Bấm để lật thẻ"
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
        {#if card.state === 'new'}<span class="badge ok">Mới</span>{/if}
      </div>

      <div class="center">
        {#if grammar}
          <div class="written pattern ja" class:long>{grammar.pattern}</div>
        {:else if kanji}
          <div class="written ja">{kanji.literal}</div>
        {:else if card.skill === 'recall'}
          <div class="recall-meaning">{meanings.join('; ')}</div>
          {#if !vi}<div class="muted small">Nghĩa tiếng Anh, tạm</div>{/if}
        {:else}
          {#if card.skill === 'meaning' && !kanaOnly}
            <div class="reading ja">{word.reading}</div>
          {/if}
          <div class="written ja" class:long>{word.written}</div>
        {/if}
        <p class="prompt muted">{prompt}</p>
      </div>

      <div class="hint faint small">
        <span class="touch">Chạm vào thẻ để xem đáp án</span>
        <span class="keys"><kbd>Space</kbd> để lật thẻ</span>
      </div>
    </div>

    <!-- Mặt sau: đáp án. Chưa lật thì không nhận chạm hay phím Tab (inert). -->
    <div class="face back card raised" inert={!flipped} aria-hidden={!flipped}>
      <div class="meta">
        <span class="badge">{SKILL_LABEL[card.skill] ?? card.skill}</span>
        {#if word?.jlpt_level}<span class="badge">N{word.jlpt_level}</span>{/if}
        {#if grammar?.level}<span class="badge">N{grammar.level}</span>{/if}
        <span class="badge ok">Đáp án</span>
      </div>

      <div class="answer">
        {#if recap}<div class="recap ja muted">{recap}</div>{/if}
        {#if grammar}
          <div class="head-word ja">{grammar.pattern}</div>
          <div class="gmeaning">
            {#if grammarVi}
              {grammarVi.value.join('; ')} <OriginBadge origin={grammarVi.origin} aiLabel="AI soạn" />
            {:else if grammar.meaning_en}
              {grammar.meaning_en} <span class="muted small">(tiếng Anh, tạm)</span>
            {/if}
          </div>
          <!-- Giải thích sai thì sửa ngay tại đây; AI soạn lại cũng không ghi đè bản đã sửa. -->
          <div class="detail edit-wrap">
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
          </div>
          {#if grammar.explanation_alt?.value}
            <div class="detail mnemonic">
              <div class="label muted small">Cách giảng khác</div>
              {grammar.explanation_alt.value}
            </div>
          {/if}
          <a class="more small" href={href('grammar', String(grammar.id))}>Xem mẫu này</a>
        {:else if kanji}
          <div class="head-word ja">{kanji.literal}</div>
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
            <div class="gmeaning">{kanjiVi.value.join('; ')} <OriginBadge origin={kanjiVi.origin} /></div>
          {:else if kanji.meanings.length}
            <div class="gmeaning">{kanji.meanings.join('; ')} <span class="muted small">(tiếng Anh, tạm)</span></div>
          {/if}
          <div class="muted small ja readings">
            {#if kanji.on.length}On: {kanji.on.join('、')}{/if}
            {#if kanji.kun.length}&nbsp;· Kun: {kanji.kun.join('、')}{/if}
          </div>
          {#if kanji.mnemonic?.value}
            <div class="detail mnemonic">
              <div class="label muted small">
                Mẹo nhớ {kanji.mnemonic.origin === 'ai' ? `do ${brand.features.coach} nghĩ ra, không phải nguồn gốc thật của chữ` : ''}
              </div>
              {kanji.mnemonic.value}
            </div>
          {/if}
          <a class="more small" href={href('kanji', kanji.literal)}>Xem chữ này</a>
        {:else}
          {#if card.skill === 'recall'}
            <div class="head-word ja">{word.written}</div>
            {#if !kanaOnly}<div class="answer-reading ja">{word.reading}</div>{/if}
          {:else if card.skill === 'reading' || kanaOnly}
            <div class="answer-reading ja">{word.reading}</div>
          {/if}
          <!-- Nghĩa sai thì sửa ngay tại đây, không phải rời lượt ôn. -->
          <div class="edit-wrap main-meaning">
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
          </div>
          {#if !vi && card.skill !== 'recall'}
            {#if word.meanings.length}
              <div class="detail">
                <div class="label muted small">Nghĩa tiếng Anh (JMdict, tạm)</div>
                <ol class="meanings">
                  {#each word.meanings as m, i (i)}
                    <li>{m}</li>
                  {/each}
                </ol>
              </div>
            {:else}
              <p class="muted">Chưa có nghĩa trong dữ liệu.</p>
            {/if}
          {/if}
          {#if word.han_viet?.value}
            <div class="fact small">
              <span class="muted">Hán Việt</span>
              <strong class="hv">{word.han_viet.value}</strong>
              <OriginBadge origin={word.han_viet.origin} />
            </div>
          {/if}
          {#if warning}
            <div class="warning small">⚠ {warning.value}</div>
          {/if}
          {#if example}
            <div class="detail example">
              <div class="ja">{example.text}</div>
              {#if example.translation_vi}<div class="muted small">{example.translation_vi.value}</div>{/if}
            </div>
          {/if}
          {#if word.kanji.length}
            <div class="fact">
              <span class="muted small">Chữ Hán trong từ</span>
              <div class="chips">
                {#each word.kanji as k (k)}
                  <a class="chip ja" href={href('kanji', k)}>{k}</a>
                {/each}
              </div>
            </div>
          {/if}
        {/if}
      </div>
    </div>
  </div>
</div>

<style>
  /* Lật thật: hai mặt xếp chồng trong cùng một ô lưới (thẻ cao bằng mặt cao hơn, không giật chiều
     cao khi lật), xoay quanh trục dọc. Giảm chuyển động thì app.css làm phép xoay thành tức thì. */
  .scene {
    perspective: 1600px;
  }
  .flip {
    display: grid;
    transform-style: preserve-3d;
    transition: transform var(--dur-slow) var(--ease-out);
  }
  .flip.flipped {
    transform: rotateY(180deg);
  }
  .face {
    grid-area: 1 / 1;
    display: grid;
    align-content: start;
    gap: 14px;
    min-height: 340px;
    backface-visibility: hidden;
    -webkit-backface-visibility: hidden;
  }
  @media (min-width: 768px) {
    .face {
      min-height: 380px;
      padding: 26px 28px;
    }
  }
  .back {
    transform: rotateY(180deg);
  }

  .meta {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  /* ---- Mặt trước ---- */
  .front {
    grid-template-rows: auto 1fr auto;
    cursor: pointer;
    user-select: none;
    -webkit-user-select: none;
    transition: border-color var(--dur-fast);
  }
  @media (hover: hover) {
    .front:hover {
      border-color: var(--theme);
    }
  }
  .front:focus-visible {
    outline-offset: 3px;
  }
  .center {
    display: grid;
    justify-items: center;
    align-content: center;
    gap: 4px;
    padding: 8px 0;
    text-align: center;
  }
  .reading {
    font-size: var(--fs-lg);
    color: var(--muted);
    letter-spacing: 0.04em;
  }
  .written {
    font-size: clamp(3.25rem, 14vw, 5rem);
    font-weight: 600;
    line-height: 1.15;
    word-break: keep-all;
    text-wrap: balance;
  }
  .written.long {
    font-size: clamp(2.25rem, 9vw, 3rem);
  }
  .recall-meaning {
    font-size: var(--fs-2xl);
    font-weight: 650;
    line-height: 1.3;
  }
  .prompt {
    margin: 10px 0 0;
    max-width: 34ch;
  }
  .hint {
    text-align: center;
  }
  /* Chạm trên điện thoại, phím tắt trên máy có chuột. */
  .keys {
    display: none;
  }
  @media (hover: hover) and (pointer: fine) {
    .touch {
      display: none;
    }
    .keys {
      display: inline;
    }
  }
  kbd {
    display: inline-block;
    min-width: 1.7em;
    padding: 1px 7px;
    border: 1px solid var(--line-strong);
    border-bottom-width: 2px;
    border-radius: 6px;
    background: var(--surface-2);
    color: var(--muted);
    font: inherit;
    font-size: var(--fs-xs);
    font-weight: 600;
    text-align: center;
  }

  /* ---- Mặt sau ---- */
  .answer {
    display: grid;
    gap: 12px;
    align-content: start;
    -webkit-user-select: text;
    user-select: text;
  }
  .recap {
    font-size: var(--fs-md);
  }
  .head-word {
    text-align: center;
    font-size: clamp(2.5rem, 10vw, 3.5rem);
    font-weight: 600;
    line-height: 1.15;
  }
  .answer-reading {
    text-align: center;
    font-size: clamp(2rem, 8vw, 2.6rem);
    font-weight: 600;
    color: var(--theme);
    line-height: 1.2;
  }
  .gmeaning {
    text-align: center;
    font-size: var(--fs-xl);
    font-weight: 650;
    line-height: 1.3;
  }
  .hanviet {
    text-align: center;
    font-size: var(--fs-xl);
    font-weight: 750;
    color: var(--theme);
    text-transform: uppercase;
    letter-spacing: 0.02em;
  }
  .readings {
    text-align: center;
  }
  .hv {
    font-weight: 700;
    color: var(--theme);
    text-transform: uppercase;
  }

  /* Nghĩa chính: nghĩa tiếng Việt to nhất trong phần đáp án (trường sửa tay do EditableField dựng). */
  .main-meaning :global(.value) {
    font-size: var(--fs-xl);
    font-weight: 650;
    line-height: 1.3;
  }

  .detail {
    padding: 12px 14px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    border: 1px solid var(--line);
  }
  .fact {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 10px;
  }
  .meanings {
    margin: 4px 0 0;
    padding-left: 22px;
  }
  .label {
    margin-bottom: 2px;
  }
  .warning {
    background: var(--warn-soft);
    color: var(--warn);
    border-radius: var(--radius-sm);
    padding: 10px 14px;
  }
  .mnemonic,
  .example {
    line-height: 1.55;
  }
  .more {
    justify-self: center;
    display: inline-flex;
    align-items: center;
    min-height: 44px;
    font-weight: 600;
    text-decoration: none;
  }
</style>
