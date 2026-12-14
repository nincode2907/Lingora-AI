<script>
  /**
   * «Năng lực tiếng Nhật của sếp»: radar sáu trục, hiện tại so với 30 ngày trước. Dữ liệu từ máy chủ
   * (`skills`): trục chưa đủ số lượt trả lời thì nét đứt, ghi «chưa đủ dữ liệu», không vẽ số 0 giả.
   * Đa giác chỉ có khi từ 3 trục đủ dữ liệu; dưới đó hiện danh sách «đang gom dữ liệu» với thanh tiến
   * tới ngưỡng của từng kỹ năng. Đa giác vẽ ra từ nét đầu tới nét cuối rồi vùng tô hiện dần.
   */
  import { radarGeometry, percentText, skillDelta, skillLine, skillFill, enoughSkills, selfRatedText } from '../growth-view.js';

  let { skills } = $props();
  const CX = 180;
  const CY = 140;
  const R = 100;

  const g = $derived(radarGeometry(skills, { cx: CX, cy: CY, r: R, labelGap: 20 }));
  const enough = $derived(enoughSkills(skills));
  const hasPrev = $derived(!!g.prevPolygon);
</script>

<section class="card" aria-labelledby="skills-title">
  <div class="row between head">
    <h2 id="skills-title">Năng lực tiếng Nhật của sếp</h2>
    <span class="muted small">30 ngày gần nhất</span>
  </div>

  {#if g.polygon}
    <div class="radar">
      <svg viewBox="0 0 360 290" role="img" aria-label="Radar năng lực: {skills.map((s) => `${s.label} ${s.enough ? percentText(s.value) : 'chưa đủ dữ liệu'}`).join(', ')}">
        {#each g.rings as d, i (i)}<path class="ring" {d} />{/each}
        {#each g.axes as a (a.key)}
          <line class="axis" class:dashed={!a.enough} x1={CX} y1={CY} x2={a.x} y2={a.y} />
        {/each}
        {#if hasPrev}<path class="poly prev" d={g.prevPolygon} />{/if}
        <path class="fill" d={g.polygon} />
        <path class="poly cur" d={g.polygon} pathLength="1" />
        {#each g.axes as a (a.key)}
          {#if a.enough}
            <circle class="dot" cx={CX + Math.cos(a.angle) * R * a.value} cy={CY + Math.sin(a.angle) * R * a.value} r="4.5" />
          {/if}
          <text class="lab" class:off={!a.enough} x={a.lx} y={a.ly} text-anchor={a.anchor} dominant-baseline="middle">
            <tspan x={a.lx} dy={a.enough ? 0 : -6}>{a.label}</tspan>
            {#if !a.enough}<tspan class="nodata" x={a.lx} dy="14">chưa đủ dữ liệu</tspan>{/if}
          </text>
        {/each}
      </svg>
    </div>
    <p class="legend small muted">
      <span><i class="sw cur"></i>Hiện tại</span>
      {#if hasPrev}<span><i class="sw prev"></i>30 ngày trước</span>{/if}
      <span><i class="sw dashed"></i>Chưa đủ dữ liệu</span>
    </p>
  {:else}
    <p class="muted small gather">
      Năng lực chỉ được nêu khi kỹ năng đó có ít nhất {skills?.[0]?.need ?? 20} câu trả lời. Radar sẽ hiện khi có từ ba kỹ năng đủ dữ liệu ({enough}/{skills?.length ?? 6} kỹ năng đã đủ).
    </p>
  {/if}

  <p class="basis small muted">Điểm năng lực chỉ tính câu có chấm đúng sai; thẻ tự chấm chỉ tính vào Ghi nhớ.</p>

  <ul class="sk">
    {#each skills as s (s.key)}
      {@const d = skillDelta(s)}
      <li>
        <span class="name">{s.label}</span>
        <span class="val" class:off={!s.enough}>{skillLine(s)}</span>
        {#if d}<span class="delta {d.tone}">{d.text}</span>{/if}
        {#if !s.enough}<span class="progress" style="--p: {skillFill(s)}" aria-hidden="true"></span>{/if}
        {#if selfRatedText(s)}<span class="self small muted">{selfRatedText(s)}</span>{/if}
      </li>
    {/each}
  </ul>
</section>

<style>
  .self {
    grid-column: 1 / -1;
  }
  .head {
    margin-bottom: 8px;
  }
  .head h2 {
    margin: 0;
  }
  .radar {
    max-width: 420px;
    margin: 0 auto;
  }
  svg {
    display: block;
    width: 100%;
    height: auto;
    overflow: visible;
  }
  .ring {
    fill: none;
    stroke: var(--line);
    stroke-width: 1;
  }
  .axis {
    stroke: var(--line-strong);
    stroke-width: 1;
  }
  .axis.dashed {
    stroke-dasharray: 4 4;
    stroke: var(--faint);
  }
  .poly {
    fill: none;
    stroke-linejoin: round;
  }
  .poly.cur {
    stroke: var(--theme);
    stroke-width: 3;
    stroke-dasharray: 1;
    stroke-dashoffset: 1;
    animation: draw 1.1s var(--ease-out) 0.15s forwards;
  }
  .poly.prev {
    stroke: var(--faint);
    stroke-width: 2;
    stroke-dasharray: 5 4;
    animation: lg-fade 0.8s var(--ease) 0.1s backwards;
  }
  .fill {
    fill: color-mix(in srgb, var(--theme) 16%, transparent);
    animation: lg-fade 0.9s var(--ease) 0.7s backwards;
  }
  .dot {
    fill: var(--card);
    stroke: var(--theme);
    stroke-width: 3;
    animation: lg-pop 0.4s var(--ease-spring) 0.9s backwards;
  }
  @keyframes draw {
    to {
      stroke-dashoffset: 0;
    }
  }
  .lab {
    font-size: 13.5px;
    font-weight: 650;
    fill: var(--text);
  }
  .lab.off {
    fill: var(--muted);
  }
  .nodata {
    font-size: 12px;
    font-weight: 500;
    font-style: italic;
    fill: var(--faint);
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 6px 16px;
    margin: 6px 0 14px;
  }
  .legend span {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .sw {
    width: 18px;
    height: 0;
    border-top: 3px solid var(--theme);
  }
  .sw.prev {
    border-top: 2px dashed var(--faint);
  }
  .sw.dashed {
    border-top: 1px dashed var(--faint);
  }
  .gather {
    margin: 0 0 12px;
    padding: 12px 14px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
  }

  .basis {
    margin: 0 0 8px;
  }
  .sk {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 2px 12px;
  }
  .sk li {
    display: grid;
    grid-template-columns: 1fr auto auto;
    align-items: center;
    gap: 2px 10px;
    padding: 9px 0;
    border-top: 1px solid var(--line);
  }
  .sk li:first-child {
    border-top: 0;
  }
  .name {
    font-weight: 650;
  }
  .val {
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  .val.off {
    font-weight: 500;
    font-size: var(--fs-sm);
    color: var(--muted);
  }
  .delta {
    font-size: var(--fs-sm);
    font-weight: 650;
    color: var(--muted);
  }
  .delta.up {
    color: var(--theme-ink);
  }
  .delta.down {
    color: var(--warn);
  }
  .sk .progress {
    grid-column: 1 / -1;
    height: 5px;
  }
</style>
