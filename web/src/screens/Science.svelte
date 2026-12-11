<script>
  /**
   * «Khoa học đằng sau Lingora» (#/science): các phương pháp học app thật sự áp dụng, mỗi phương pháp
   * một thẻ: nguyên tắc, Lingora áp dụng thế nào (kèm liên kết tới màn đó), mức bằng chứng (bộ nhãn
   * cố định) và nguồn đã tra. Dữ liệu tĩnh ở science.js (không do AI viết). Nhóm «Đang chuẩn bị» gập,
   * chưa có trong app nên không nhãn bằng chứng. #/science#<id> cuộn tới đúng thẻ.
   * Đầu trang có mục “Cơ sở khoa học” gập: chọn cách hiện dòng phương pháp trong bài học (ẩn, tối giản,
   * chi tiết); lưu trong máy này (science-display).
   */
  import { tick } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import Segmented from '../components/Segmented.svelte';
  import { CATEGORIES, DISPLAY_MODES, EVIDENCE, HONESTY_NOTE, PLANNED, byCategory, doiUrl, fill, methodById, sourcesOf } from '../science.js';
  import { scienceDisplay } from '../science-display.svelte.js';

  let { anchor = '' } = $props();

  let category = $state('all');
  let plannedOpen = $state(false);
  let target = $state('');

  const displayLabel = $derived(DISPLAY_MODES.find((m) => m.value === scienceDisplay.mode)?.label ?? '');
  const list = $derived(byCategory(category));
  const counts = $derived(CATEGORIES.map((c) => ({ ...c, sub: String(byCategory(c.value).length) })));

  // Có mỏ neo thì hiện đủ nhóm, mở nhóm «Đang chuẩn bị» nếu mỏ neo nằm ở đó, rồi cuộn tới thẻ.
  $effect(() => {
    const id = anchor;
    target = '';
    if (!id) return;
    const isMethod = !!methodById(id);
    const isPlanned = PLANNED.some((p) => p.id === id);
    if (!isMethod && !isPlanned) return;
    if (isMethod) category = 'all';
    if (isPlanned) plannedOpen = true;
    tick().then(() => {
      const el = document.getElementById(id);
      if (!el) return;
      target = id;
      el.scrollIntoView({ block: 'start' });
      el.focus({ preventScroll: true });
    });
  });
</script>

<header class="page-head">
  <div>
    <h1>Khoa học đằng sau Lingora</h1>
    <p>Những phương pháp học mà app thật sự đang áp dụng, và bằng chứng đằng sau từng phương pháp.</p>
  </div>
</header>

<p class="honesty" role="note">{HONESTY_NOTE}</p>

<details class="display">
  <summary>
    <span class="d-title">Cơ sở khoa học trong bài học</span>
    <span class="d-now small muted">{displayLabel}</span>
  </summary>
  <fieldset>
    <legend class="small muted">Dòng nhỏ nói app đang dùng phương pháp nào, ngay trong lúc học. Không bao giờ tự bật cửa sổ.</legend>
    {#each DISPLAY_MODES as o (o.value)}
      <label class="opt" class:on={scienceDisplay.mode === o.value}>
        <input type="radio" name="science-display" value={o.value} checked={scienceDisplay.mode === o.value} onchange={() => scienceDisplay.set(o.value)} />
        <span>{o.label}</span>
      </label>
    {/each}
  </fieldset>
</details>

<div class="filter">
  <Segmented options={counts} value={category} onchange={(v) => (category = v)} label="Lọc theo nhóm phương pháp" minItem={78} />
</div>

<div class="methods">
  {#each list as m, i (m.id)}
    {@const sources = sourcesOf(m)}
    <article id={m.id} class="card method" class:target={target === m.id} tabindex="-1" aria-labelledby="{m.id}-name" style="--i: {i}">
      <div class="m-head">
        <div class="m-title">
          <h2 id="{m.id}-name">{m.name}</h2>
          <p class="term">{m.term}</p>
        </div>
        <span class="ev {m.evidence}" title={EVIDENCE[m.evidence].hint}>{EVIDENCE[m.evidence].label}</span>
      </div>

      <p class="principle">{m.principle}</p>

      <section class="how" aria-label="Lingora áp dụng thế nào">
        <h3>Lingora áp dụng thế nào</h3>
        <p>{fill(m.how, brand)}</p>
        <a class="btn sm go" href={m.link.href}>{m.link.label}</a>
      </section>

      <p class="caveat small muted">{m.caveat}</p>

      <section class="src" aria-label="Nguồn">
        <h3>Nguồn</h3>
        {#if sources.length}
          <ul>
            {#each sources as s (s.doi)}
              <li>
                <span class="cite">{s.authors} ({s.year}). {s.title}. <i>{s.journal}</i>, {s.volume}({s.issue}), {s.pages}.</span>
                <a class="doi" href={doiUrl(s.doi)} target="_blank" rel="noopener noreferrer">DOI {s.doi}</a>
              </li>
            {/each}
          </ul>
        {:else}
          <p class="small muted">Chưa có nghiên cứu nào được tra cho mục này nên chưa dẫn nguồn.</p>
        {/if}
      </section>
    </article>
  {/each}
</div>

{#if PLANNED.length}
<details class="planned" bind:open={plannedOpen}>
  <summary>
    <span>Đang chuẩn bị</span>
    <span class="count">{PLANNED.length}</span>
  </summary>
  <p class="small muted">Các phương pháp này chưa có trong app. Chưa có nhãn bằng chứng hay nguồn cho đến khi làm xong và kiểm lại.</p>
  <ul>
    {#each PLANNED as p (p.id)}
      <li id={p.id} class:target={target === p.id} tabindex="-1">
        <strong>{p.name}</strong>
        <span class="term">{p.term}</span>
        <span class="small muted">{p.text}</span>
      </li>
    {/each}
  </ul>
</details>
{/if}

<style>
  .honesty {
    margin: 0 0 16px;
    padding: 12px 14px;
    border: 1px solid var(--line);
    border-left: 4px solid var(--theme);
    border-radius: var(--radius-sm);
    background: var(--card);
    font-size: var(--fs-sm);
    color: var(--text);
  }
  .filter {
    margin: 0 0 16px;
  }

  .display {
    margin: 0 0 16px;
    padding: 0 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--card);
  }
  .display summary {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: 0 12px;
    min-height: 48px;
    padding: 10px 0;
    cursor: pointer;
    touch-action: manipulation;
  }
  .display summary:focus-visible {
    outline: 2px solid var(--theme);
    outline-offset: 2px;
    border-radius: 6px;
  }
  .d-title {
    font-weight: 700;
  }
  .display fieldset {
    margin: 0;
    padding: 0 0 10px;
    border: 0;
    display: grid;
    gap: 2px;
  }
  .display legend {
    padding: 0 0 6px;
  }
  .opt {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 44px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    font-size: var(--fs-sm);
    cursor: pointer;
    touch-action: manipulation;
  }
  .opt.on {
    background: var(--theme-soft);
    color: var(--theme-ink);
    font-weight: 650;
  }
  .opt input {
    flex: none;
    width: 18px;
    height: 18px;
    margin: 0;
    accent-color: var(--theme);
  }

  .methods {
    display: grid;
    gap: 14px;
    align-items: start;
  }
  @media (min-width: 1024px) {
    .methods {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: 18px;
    }
  }

  .method {
    display: grid;
    gap: 12px;
    min-width: 0;
    scroll-margin-top: calc(var(--topbar-h) + 12px);
    animation: lg-rise var(--dur) var(--ease-out) backwards;
    animation-delay: calc(var(--i, 0) * 45ms);
  }
  .method:focus {
    outline: none;
  }
  .method.target,
  .method:focus-visible {
    border-color: var(--theme);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--theme) 22%, transparent);
  }

  .m-head {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px 12px;
  }
  .m-title {
    min-width: 0;
  }
  .m-title h2 {
    margin: 0;
    font-size: var(--fs-xl);
    letter-spacing: -0.01em;
  }
  .term {
    margin: 2px 0 0;
    font-size: var(--fs-sm);
    color: var(--muted);
    font-style: italic;
  }

  /* Nhãn mức bằng chứng: chữ là nội dung chính, màu chỉ phụ trợ. */
  .ev {
    display: inline-flex;
    align-items: center;
    padding: 3px 10px;
    border: 1px solid var(--line-strong);
    border-radius: 999px;
    font-size: var(--fs-xs);
    font-weight: 700;
    line-height: 1.3;
    white-space: nowrap;
    background: var(--surface-2);
    color: var(--muted);
  }
  .ev.strong {
    border-color: transparent;
    background: var(--theme-soft);
    color: var(--theme-ink);
  }
  .ev.contextual {
    border-color: transparent;
    background: var(--warn-soft);
    color: var(--warn);
  }
  .ev.tip {
    border-style: dashed;
  }

  .principle {
    margin: 0;
    font-size: var(--fs-lg);
    line-height: 1.45;
  }

  h3 {
    margin: 0 0 4px;
    font-size: var(--fs-xs);
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--faint);
  }
  .how {
    display: grid;
    gap: 8px;
    justify-items: start;
    padding: 12px 14px;
    border-radius: var(--radius-sm);
    background: var(--theme-soft);
  }
  .how h3 {
    margin: 0;
    color: var(--theme-ink);
  }
  .how p {
    margin: 0;
  }
  .how .go {
    background: var(--card);
    border-color: var(--line-strong);
    color: var(--theme-ink);
  }
  .caveat {
    margin: 0;
  }

  .src ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 8px;
  }
  .src li {
    display: grid;
    gap: 2px;
    font-size: var(--fs-sm);
    color: var(--muted);
    min-width: 0;
  }
  .src p {
    margin: 0;
  }
  .doi {
    justify-self: start;
    font-weight: 600;
    word-break: break-all;
  }

  .planned {
    margin-top: 18px;
    padding: 4px 16px;
    border: 1px dashed var(--line-strong);
    border-radius: var(--radius);
    background: var(--surface-2);
  }
  .planned summary {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 48px;
    font-weight: 700;
    cursor: pointer;
    touch-action: manipulation;
  }
  .planned summary:focus-visible {
    outline: 2px solid var(--theme);
    outline-offset: 2px;
    border-radius: 6px;
  }
  .count {
    padding: 0 8px;
    border-radius: 999px;
    background: var(--card);
    border: 1px solid var(--line);
    font-size: var(--fs-xs);
    font-weight: 650;
    color: var(--muted);
  }
  .planned > p {
    margin: 0 0 8px;
  }
  .planned ul {
    list-style: none;
    margin: 0;
    padding: 0 0 8px;
    display: grid;
    gap: 8px;
  }
  .planned li {
    display: grid;
    gap: 1px;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--card);
    border: 1px solid var(--line);
    scroll-margin-top: calc(var(--topbar-h) + 12px);
  }
  .planned li:focus {
    outline: none;
  }
  .planned li.target {
    border-color: var(--theme);
  }
</style>
