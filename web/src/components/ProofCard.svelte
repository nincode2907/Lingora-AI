<script>
  /**
   * «Bằng chứng tiến bộ»: cặp trước – sau lấy từ nhật ký học thật (mục từng trả lời sai mà nay nhớ đúng,
   * kèm ngày) và bằng chứng hằng tuần có sẵn (`/progress/evidence`: mục mới học tuần trước mà vẫn nhớ).
   * Chỉ dùng số đã lưu; không bịa ví dụ. Đoạn đọc do AI soạn nằm trong phần gập, có nhãn «soạn».
   */
  import OriginBadge from './OriginBadge.svelte';
  import { highlight } from '../evidence.js';
  import { proofView, weeklyEvidenceView } from '../growth-view.js';

  let { proof = [], evidence = null } = $props();

  const real = $derived((proof ?? []).map(proofView));
  const weekly = $derived((evidence?.item_evidence ?? []).slice(0, 3).map(weeklyEvidenceView));
  const pairs = $derived(real.length ? real : weekly);
  const source = $derived(real.length ? 'Từ nhật ký học của sếp' : 'Mục sếp mới học tuần trước mà vẫn nhớ');
  const passage = $derived(evidence?.status === 'ready' && evidence?.passage ? evidence.passage : null);
</script>

<section class="card" aria-labelledby="proof-title">
  <div class="row between head">
    <h2 id="proof-title">Bằng chứng tiến bộ</h2>
    {#if pairs.length}<span class="muted small">{source}</span>{/if}
  </div>

  {#if pairs.length}
    <div class="pairs">
      {#each pairs as p (p.key)}
        <article class="pair">
          <strong class="ja word">{p.text}</strong>
          <div class="ba">
            <div class="side before">
              <span class="tag">Trước{p.beforeDay ? ` · ${p.beforeDay}` : ''}</span>
              <span>{p.before}</span>
            </div>
            <span class="arrow" aria-hidden="true">→</span>
            <div class="side after">
              <span class="tag">Sau{p.afterDay ? ` · ${p.afterDay}` : ''}</span>
              <span>{p.after}</span>
              {#if p.stable}<span class="badge ok">ghi nhớ ổn định</span>{/if}
              {#if p.note}<span class="muted small">{p.note}</span>{/if}
            </div>
          </div>
        </article>
      {/each}
    </div>
  {:else if evidence?.status === 'pending'}
    <p class="muted small">Lingora Coach đang soạn bằng chứng tuần này ở nền. Quay lại sau.</p>
  {:else}
    <p class="muted small empty-note">
      Bằng chứng đầu tiên sẽ hiện khi sếp trả lời đúng ba lượt liền một mục từng sai, hoặc khi có mục đầu tiên ghi nhớ ổn định. Chỉ số thật từ lịch sử học, không có ví dụ dựng sẵn.
    </p>
  {/if}

  {#if passage}
    <details class="passage">
      <summary>Đọc thử đoạn văn chỉ gồm những gì sếp vừa học <OriginBadge origin="ai" /></summary>
      <p class="ja text">
        {#each highlight(passage.body, evidence.items) as part, i (i)}{#if part.mark}<mark>{part.text}</mark>{:else}{part.text}{/if}{/each}
      </p>
      {#if passage.translation_vi}<p class="muted small">{passage.translation_vi}</p>{/if}
      <p class="faint small">{evidence.note}</p>
    </details>
  {/if}
</section>

<style>
  .head {
    margin-bottom: 10px;
  }
  .head h2 {
    margin: 0;
  }
  .pairs {
    display: grid;
    gap: 12px;
  }
  .pair {
    display: grid;
    gap: 8px;
    padding: 14px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    border: 1px solid var(--line);
    animation: lg-rise var(--dur) var(--ease-out) backwards;
  }
  .word {
    font-size: var(--fs-2xl);
    line-height: 1.1;
  }
  .ba {
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: stretch;
    gap: 8px;
  }
  .side {
    display: grid;
    align-content: start;
    gap: 4px;
    padding: 10px 12px;
    border-radius: 10px;
    font-size: var(--fs-sm);
    line-height: 1.35;
  }
  .before {
    background: var(--warn-soft);
    color: #6b4306;
  }
  .after {
    background: var(--theme-soft);
    color: var(--theme-ink);
  }
  .tag {
    font-size: var(--fs-xs);
    font-weight: 750;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    opacity: 0.85;
  }
  .arrow {
    align-self: center;
    color: var(--theme);
    font-weight: 700;
  }
  .after .badge {
    justify-self: start;
  }
  .empty-note {
    margin: 0;
    padding: 12px 14px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
  }
  .passage {
    margin-top: 14px;
  }
  .passage summary {
    cursor: pointer;
    min-height: 40px;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 10px;
    font-size: var(--fs-sm);
    font-weight: 650;
    color: var(--muted);
  }
  .text {
    font-size: var(--fs-lg);
    line-height: 1.8;
  }
  mark {
    background: color-mix(in srgb, var(--accent) 30%, #fff);
    border-radius: 4px;
    padding: 0 2px;
  }
  @media (max-width: 420px) {
    .ba {
      grid-template-columns: 1fr;
    }
    .arrow {
      transform: rotate(90deg);
      justify-self: center;
    }
  }
</style>
