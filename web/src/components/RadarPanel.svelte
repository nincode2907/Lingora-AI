<script>
  /**
   * Bảng Knowledge Radar ở màn Lộ trình: câu thăm dò, mục đã xác nhận biết từ trước (lộ trình đã bỏ
   * phần học mới), mục chờ thêm bằng chứng, mục sếp kể đã học ngoài app. Mọi số do máy chủ tính.
   */
  import { onMount } from 'svelte';
  import { api } from '../api.js';
  import { exploreLine, itemHref, radarSections } from '../radar-view.js';

  // `hideQuiet`: chưa có phát hiện thì không hiện gì (tab Hành trình chỉ nêu Radar khi có điều đáng báo).
  let { hideQuiet = false } = $props();
  let summary = $state(null);

  onMount(async () => {
    try {
      summary = await api.radar();
    } catch {
      summary = null;
    }
  });

  const sections = $derived(radarSections(summary));
</script>

{#if summary && sections.length === 0 && hideQuiet}
  <!-- Chưa có phát hiện: không chiếm chỗ. -->
{:else if summary && sections.length === 0}
  <!-- Chưa có phát hiện: thẻ gọn, không giải thích dài (nhanxet mục 6). Có phát hiện thật mới mở rộng. -->
  <section class="card radar quiet" id="radar" aria-labelledby="radar-panel-h">
    <h2 id="radar-panel-h">Knowledge Radar</h2>
    <p><strong>Đang thăm dò năng lực của sếp.</strong></p>
    <p class="muted small">Em sẽ tự cập nhật khi phát hiện những kiến thức sếp đã biết ngoài lộ trình. Không cần làm thêm bài kiểm tra.</p>
    {#if summary.stats?.answered}<p class="muted small">{exploreLine(summary.stats)}</p>{/if}
  </section>
{:else if summary}
  <section class="card radar" id="radar" aria-labelledby="radar-panel-h">
    <h2 id="radar-panel-h">Knowledge Radar</h2>
    <p>{exploreLine(summary.stats)}</p>
    {#each sections as s (s.key)}
      <h3>{s.title}{#if s.key === 'confirmed' && summary.confirmed_total > s.items.length} · {summary.confirmed_total} mục{/if}</h3>
      <ul>
        {#each s.items as it (it.item_id)}
          <li>
            {#if itemHref(it)}<a class="ja" href={itemHref(it)}>{it.text}</a>{:else}<span class="ja">{it.text}</span>{/if}
            {#if it.meaning}<span class="muted"> · {it.meaning}</span>{/if}
            <span class="note muted small">{it.stage_label ? `${it.stage_label} · ` : ''}{it.note}</span>
          </li>
        {/each}
      </ul>
    {/each}
    <details class="how">
      <summary class="small">Radar xác nhận thế nào</summary>
      <p class="muted small">
        Đúng nhiều lần cách nhau ít nhất 8 giờ (chỉ chọn đáp án thì ba lần), có ít nhất một câu thăm dò, thì em bỏ phần học mới của mục đó. Mở bài
        giảng hay làm thử chưa phải là đã biết. Sai lại thì mục về lịch học. Sếp học thêm ở đâu thì kể với Coach trong Chat.
      </p>
    </details>
  </section>
{/if}

<style>
  .radar {
    display: grid;
    gap: 8px;
  }
  h2 {
    margin: 0;
  }
  h3 {
    margin: 8px 0 0;
    font-size: 0.95rem;
  }
  p {
    margin: 0;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 6px;
  }
  li {
    display: grid;
  }
  .ja {
    font-size: 1.05rem;
  }
  .quiet {
    gap: 4px;
  }
  .how summary {
    cursor: pointer;
    color: var(--muted);
  }
  .note {
    font-size: 0.82rem;
  }
</style>
