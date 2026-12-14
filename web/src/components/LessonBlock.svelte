<script>
  /**
   * Bài giảng có cấu trúc của một mẫu ngữ pháp: dựng từng khối thuộc bộ 9 khối cố định (máy chủ đã
   * kiểm khuôn). AI chỉ trả dữ liệu; giao diện ở đây tự dựng, không có HTML do AI viết.
   *
   * Props: lesson ({ skill, objective_vi, blocks, methods }), selfId (id mẫu đang mở, để đánh dấu
   * trong bảng so sánh), alt (đây là cách giảng khác Coach soạn khi cách trước chưa hiệu quả).
   * Phương pháp khoa học (ScienceIndicator) lấy từ `lesson.methods`: máy chủ suy từ khối thật có
   * trong bài, nên chỉ hiện khi phương pháp thật sự được áp dụng.
   */
  import { patternName } from '../grammar-view.js';
  import { href } from '../router.js';
  import ScienceIndicator from './ScienceIndicator.svelte';
  import {
    BLOCK_TITLES,
    LOGIC_ROLES,
    knownBlocks,
    comparisonRows,
    directionRows,
    timelineRows,
    exampleParts,
    skillLine,
    formulaPart,
  } from '../lesson-view.js';

  let { lesson, selfId, alt = false } = $props();

  const blocks = $derived(knownBlocks(lesson));
</script>

<div class="lesson">
  {#if lesson.objective_vi}
    <p class="objective"><span class="tag">Mục tiêu</span> {lesson.objective_vi}</p>
  {/if}
  {#if skillLine(lesson, alt)}<p class="skill muted small">{skillLine(lesson, alt)}</p>{/if}

  {#each blocks as b, i (i)}
    <section class="blk blk-{b.type}" aria-label={BLOCK_TITLES[b.type]}>
      {#if b.type !== 'core'}<h3>{BLOCK_TITLES[b.type]}</h3>{/if}

      {#if b.type === 'core'}
        <p class="core">{b.text_vi}</p>
      {:else if b.type === 'formula'}
        {#each b.rows as r, j (j)}
          <div class="formula">
            <div class="chips">
              {#each r.parts as p, k (k)}
                <!-- Dấu + đi liền chip sau để khi xuống dòng không treo ở cuối dòng. -->
                <span class="seg">{#if k > 0}<span class="plus" aria-hidden="true">+</span>{/if}<span class="chip ja">{formulaPart(p)}</span></span>
              {/each}
            </div>
            {#if r.meaning_vi}<span class="muted small">{r.meaning_vi}</span>{/if}
          </div>
        {/each}
      {:else if b.type === 'examples'}
        <ol class="examples">
          {#each b.items as ex, j (j)}
            {@const parts = exampleParts(ex)}
            <li>
              {#if ex.use_vi}<span class="use">{ex.use_vi}</span>{/if}
              {#if parts}
                <div class="anatomy ja" lang="ja">
                  {#each parts as p, k (k)}
                    <span class="part"><span class="pt">{p.text}</span><span class="role">{p.role_vi}</span></span>
                  {/each}
                </div>
              {:else}
                <p class="ja sentence" lang="ja">{ex.ja}</p>
              {/if}
              <p class="vi">{ex.vi}</p>
            </li>
          {/each}
        </ol>
      {:else if b.type === 'comparison'}
        <p class="point"><span class="muted small">Phân biệt theo:</span> {b.point_vi}</p>
        <div class="table-wrap">
          <table>
            <thead><tr><th scope="col">Mẫu</th><th scope="col">Sắc thái chính</th></tr></thead>
            <tbody>
              {#each comparisonRows(b, selfId) as r (r.id)}
                <tr class:self={r.self}>
                  <th scope="row" class="ja">
                    {#if r.self}{patternName(r.pattern)}{:else}<a href={href('grammar', String(r.id))}>{patternName(r.pattern)}</a>{/if}
                  </th>
                  <td>
                    {r.use}
                    {#if r.example}<div class="ja ex small">{r.example}</div>{/if}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {:else if b.type === 'pitfall'}
        <p class="wrong ja"><span class="mk" aria-label="Sai">✕</span> {b.wrong_ja}</p>
        <p class="right ja"><span class="mk" aria-label="Đúng">✓</span> {b.right_ja}</p>
        <p class="why">{b.why_vi}</p>
      {:else if b.type === 'direction'}
        <ul class="arrows">
          {#each directionRows(b) as a, j (j)}
            <li>
              <span class="node">{a.from}</span>
              <span class="edge"><span class="verb ja">{a.verb}</span><span class="line" aria-hidden="true"></span></span>
              <span class="node">{a.to}</span>
              {#if a.note}<span class="note muted small">{a.note}</span>{/if}
            </li>
          {/each}
        </ul>
        <p class="muted small">{b.viewpoint_vi}</p>
      {:else if b.type === 'timeline'}
        <ol class="timeline" style="--n: {b.events.length}">
          {#each timelineRows(b) as e, j (j)}
            <li class:now={e.now}>
              <span class="dot" aria-hidden="true"></span>
              <span class="lbl">{e.label}</span>
              {#if e.ja}<span class="ja small">{e.ja}</span>{/if}
              {#if e.now}<span class="nowtag">lúc nói</span>{/if}
            </li>
          {/each}
        </ol>
        <p class="muted small">{b.note_vi}</p>
      {:else if b.type === 'logic'}
        <ol class="logic">
          {#each b.steps as s, j (j)}
            <li class="step role-{s.role}">
              <span class="role-tag">{LOGIC_ROLES[s.role] ?? s.role}</span>
              <span>{s.text_vi}</span>
              {#if s.ja}<span class="ja small">{s.ja}</span>{/if}
            </li>
          {/each}
        </ol>
        {#if b.note_vi}<p class="muted small">{b.note_vi}</p>{/if}
      {:else if b.type === 'conjugation'}
        <p class="muted small">{b.form_vi}</p>
        <div class="table-wrap">
          <table>
            <thead><tr><th scope="col">Nhóm</th><th scope="col">Gốc</th><th scope="col">Đã chia</th><th scope="col">Quy tắc</th></tr></thead>
            <tbody>
              {#each b.rows as r, j (j)}
                <tr>
                  <td>{r.group_vi}</td>
                  <td class="ja">{r.base}</td>
                  <td class="ja strong">{r.form}</td>
                  <td class="small">{r.rule_vi}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    </section>
  {/each}

  {#if lesson.methods?.length}
    <ScienceIndicator ids={lesson.methods} situation="grammar_lesson" />
  {/if}
</div>

<style>
  .lesson {
    display: grid;
    gap: 14px;
  }
  .objective {
    margin: 0;
    font-weight: 600;
  }
  .tag {
    display: inline-block;
    margin-right: 6px;
    padding: 1px 8px;
    border-radius: 999px;
    background: var(--theme-soft);
    color: var(--theme-ink);
    font-size: var(--fs-xs, 0.75rem);
    font-weight: 700;
  }
  .skill {
    margin: -8px 0 0;
  }
  .blk {
    display: grid;
    gap: 8px;
  }
  .blk h3 {
    margin: 0;
    font-size: var(--fs-sm);
    font-weight: 700;
    color: var(--muted);
    letter-spacing: 0.01em;
  }
  .blk p {
    margin: 0;
  }
  .core {
    padding: 12px 14px;
    border-left: 4px solid var(--theme);
    border-radius: var(--radius-sm);
    background: var(--theme-soft);
    font-size: var(--fs-lg);
    font-weight: 600;
    color: var(--theme-ink);
  }
  .formula {
    display: grid;
    gap: 4px;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .seg {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
  }
  .chip {
    padding: 2px 8px;
    border: 1px solid var(--line-strong);
    border-radius: 8px;
    background: var(--card);
    font-size: 1rem;
    font-weight: 600;
  }
  .plus {
    color: var(--muted);
    font-weight: 700;
  }
  tbody tr:last-child > * {
    border-bottom: 0;
  }
  .examples {
    display: grid;
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .examples li {
    display: grid;
    gap: 4px;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
  }
  .use {
    justify-self: start;
    padding: 0 8px;
    border-radius: 999px;
    border: 1px solid var(--line);
    font-size: var(--fs-xs, 0.75rem);
    font-weight: 600;
    color: var(--muted);
  }
  .sentence {
    font-size: 1.2rem;
    line-height: 1.6;
  }
  .vi {
    color: var(--muted);
  }
  .anatomy {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .part {
    display: inline-grid;
    justify-items: center;
    gap: 2px;
  }
  .pt {
    padding: 2px 6px;
    border-bottom: 2px solid var(--theme);
    font-size: 1.15rem;
  }
  .role {
    font-family: var(--font-ui, inherit);
    font-size: 0.7rem;
    color: var(--muted);
  }
  .table-wrap {
    overflow-x: auto;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--fs-sm);
  }
  th,
  td {
    padding: 8px 10px;
    border-bottom: 1px solid var(--line);
    text-align: left;
    vertical-align: top;
  }
  thead th {
    color: var(--muted);
    font-weight: 600;
  }
  tbody th {
    font-size: 1rem;
    white-space: nowrap;
  }
  tr.self {
    background: var(--theme-soft);
  }
  .ex {
    margin-top: 2px;
    color: var(--muted);
  }
  .strong {
    font-weight: 700;
  }
  .wrong,
  .right {
    font-size: 1.1rem;
  }
  .wrong {
    color: var(--danger);
    text-decoration: line-through;
    text-decoration-thickness: 1px;
  }
  .right {
    color: var(--theme-ink);
    font-weight: 600;
  }
  .mk {
    display: inline-block;
    width: 1.2em;
    text-decoration: none;
  }
  .why {
    color: var(--muted);
  }
  .arrows {
    display: grid;
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .arrows li {
    display: grid;
    grid-template-columns: auto 1fr auto;
    align-items: center;
    gap: 4px 8px;
  }
  .arrows .note {
    grid-column: 1 / -1;
  }
  .node {
    padding: 6px 12px;
    border: 1px solid var(--line-strong);
    border-radius: 12px;
    background: var(--card);
    font-weight: 600;
  }
  .edge {
    display: grid;
    justify-items: center;
    gap: 2px;
  }
  .verb {
    font-weight: 650;
    color: var(--theme-ink);
  }
  .line {
    position: relative;
    width: 100%;
    height: 2px;
    background: var(--theme);
  }
  .line::after {
    content: '';
    position: absolute;
    right: -1px;
    top: -4px;
    border: 5px solid transparent;
    border-left: 8px solid var(--theme);
    border-right: 0;
  }
  .timeline {
    display: grid;
    grid-template-columns: repeat(var(--n), minmax(0, 1fr));
    margin: 0;
    padding: 0;
    list-style: none;
    position: relative;
  }
  .timeline::before {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    top: 7px;
    height: 2px;
    background: var(--line-strong);
  }
  .timeline li {
    position: relative;
    display: grid;
    justify-items: center;
    gap: 2px;
    text-align: center;
    font-size: var(--fs-sm);
  }
  .timeline .dot {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: 2px solid var(--theme);
    background: var(--card);
  }
  .timeline .now .dot {
    background: var(--theme);
  }
  .nowtag {
    padding: 0 6px;
    border-radius: 999px;
    background: var(--theme);
    color: var(--on-theme, #fff);
    font-size: 0.7rem;
    font-weight: 700;
  }
  .logic {
    display: grid;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .step {
    display: grid;
    gap: 2px;
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
    background: var(--card);
  }
  .step + .step {
    position: relative;
  }
  .role-tag {
    font-size: 0.72rem;
    font-weight: 700;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .role-result {
    border-color: var(--theme);
    background: var(--theme-soft);
  }
  .role-contrast {
    border-style: dashed;
  }
</style>
