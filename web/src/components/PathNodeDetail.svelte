<script>
  /**
   * Chi tiết một nút trên đường đi: nhãn, số mục, tiến độ, vài mục xem trước, ngày dự kiến, một dòng
   * của Lingora Coach và, chỉ với nút đang ở, nút chính «Bắt đầu». Nút khác chỉ để xem (không khoá).
   * Dùng ở cột bên (màn rộng) và trong tấm trượt (điện thoại).
   */
  import brand from '../../../assets/brand/brand.json';
  import OriginBadge from './OriginBadge.svelte';
  import ScienceIndicator from './ScienceIndicator.svelte';
  import UnitPlanEdit from './UnitPlanEdit.svelte';
  import {
    chapterEyebrow,
    coachLine,
    dayRange,
    doneRatio,
    nodeCounts,
    unitStateRows,
    UNIT_PHASE_LABELS,
  } from '../path-view.js';

  let { node, chapter, perDay = 0 } = $props();

  const STATUS = { done: 'đã xong', current: 'đang ở đây', upcoming: 'sắp tới' };
  const when = $derived(dayRange(node.start, node.end));
</script>

<div class="detail">
  <div class="top">
    <span class="eyebrow">{chapterEyebrow(chapter)}</span>
    <span class="badge" class:ok={node.status === 'done' || node.status === 'current'}>{node.star ? 'cột mốc · ' : ''}{node.unit && node.status === 'done' ? UNIT_PHASE_LABELS[node.unit.phase].toLowerCase() : STATUS[node.status]}</span>
  </div>
  {#if node.unit}<p class="eyebrow unit-eyebrow">Unit {node.unit.seq}</p>{/if}
  <h3>{node.label}</h3>
  {#if node.unit}
    <p class="can-do"><strong>Sau Unit này:</strong> {node.unit.can_do}</p>
  {/if}
  {#if node.total > 0}
    <p class="counts">
      <strong>{node.total} mục</strong>
      {#if nodeCounts(node)}<span class="muted"> · {nodeCounts(node)}</span>{/if}
    </p>
    <div class="row-p">
      <div class="progress" style="--p: {doneRatio(node.done, node.total)}"></div>
      <span class="muted small">{node.done}/{node.total}</span>
    </div>
  {/if}

  {#if node.star}
    <p class="muted small">
      {node.chapter_end ? `Cuối chương N${chapter.level}: ôn lại những gì đã học trong cả chương.` : 'Ôn lại các chặng vừa học trước khi đi tiếp.'}
    </p>
  {:else if node.samples.length}
    <div>
      <p class="eyebrow">Xem trước</p>
      <ul class="chips">
        {#each node.samples as s, i (i)}<li class="ja">{s}</li>{/each}
        {#if node.total > node.samples.length}<li class="more muted">+{node.total - node.samples.length}</li>{/if}
      </ul>
    </div>
  {/if}

  <!-- Cấp hai (nhanxet Phần 3): lý do nhóm, bốn trạng thái, phương pháp, ngày dự kiến; mở khi sếp muốn xem. -->
  <details class="more-detail">
    <summary>Khám phá chặng học</summary>
    <div class="unit">
      {#if node.unit}
        <div class="unit-why">
          <p class="small"><strong>Vì sao em nhóm các mục này?</strong> {node.unit.why}</p>
          <p class="faint small"><OriginBadge origin="ai" /> {brand.features.coach} đặt tên và nhóm trong các mục app đã chọn; thứ tự giữa các Unit và lịch ôn do app giữ.</p>
        </div>
        <ul class="states" aria-label="Bốn trạng thái của Unit">
          {#each unitStateRows(node.unit) as r (r.key)}
            <li>
              <span class="small">{r.label}</span>
              <strong>{r.n}/{r.total}</strong>
              <div class="progress" style="--p: {doneRatio(r.n, r.total)}"></div>
              <span class="faint small">{r.note}</span>
            </li>
          {/each}
        </ul>
        <p class="faint small">Các số có thể giao nhau. Unit không khoá: mục chưa vững vẫn được ôn trong lúc sếp học tiếp.</p>
        <ScienceIndicator id="goal-chunking" situation="roadmap_unit" />
      {/if}
      {#if when && !node.star && node.status !== 'done'}
        <p class="muted small">Dự kiến học: {when}</p>
      {/if}
      <p class="coach small"><span class="who">{brand.features.coach}</span> {coachLine(node, perDay)}</p>
      {#if node.unit}<UnitPlanEdit seq={node.unit.seq} />{/if}
    </div>
  </details>

  {#if node.status === 'current'}
    <!-- Nút chính đã ở phần chặng đang học (nhanxet 12/12 mục 2); ở đây chỉ là lối phụ. -->
    <a class="btn soft block" href="#/">Vào bài học hôm nay</a>
  {/if}
</div>

<style>
  .unit {
    display: grid;
    gap: 10px;
    padding-top: 10px;
  }
  .can-do {
    margin: 0;
  }
  .more-detail summary {
    min-height: 44px;
    display: flex;
    align-items: center;
    font-weight: 600;
    color: var(--theme);
    cursor: pointer;
  }
  .unit p {
    margin: 0;
  }
  .unit-eyebrow {
    margin: 0;
  }
  .unit-why {
    display: grid;
    gap: 4px;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--theme-soft);
  }
  .states {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px 12px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .states li {
    display: grid;
    gap: 2px;
  }
  .detail {
    display: grid;
    gap: 12px;
    min-width: 0;
  }
  .detail > * {
    margin: 0;
  }
  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .top .eyebrow {
    margin: 0;
    color: var(--theme);
  }
  h3 {
    font-size: var(--fs-xl);
    line-height: 1.25;
    text-wrap: balance;
  }
  .row-p {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: 10px;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 4px 0 0;
    padding: 0;
    list-style: none;
  }
  .chips li {
    padding: 4px 10px;
    border-radius: 999px;
    background: var(--theme-soft);
    color: var(--theme-ink);
    font-size: var(--fs-md);
    font-weight: 600;
  }
  .chips li.more {
    background: none;
    padding-inline: 4px;
    font-family: inherit;
    font-weight: 500;
  }
  .coach {
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    border: 1px solid var(--line);
    color: var(--muted);
    line-height: 1.5;
  }
  .coach .who {
    display: block;
    margin-bottom: 2px;
    font-size: var(--fs-xs);
    font-weight: 700;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--theme);
  }
</style>
