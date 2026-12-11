<script>
  /**
   * Bảng Knowledge Radar ở màn Lộ trình: câu thăm dò, mục đã xác nhận biết từ trước (lộ trình đã bỏ
   * phần học mới), mục chờ thêm bằng chứng, mục sếp kể đã học ngoài app. Mọi số do máy chủ tính.
   */
  import { onMount } from 'svelte';
  import { api } from '../api.js';
  import { exploreLine, itemHref, radarSections } from '../radar-view.js';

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

{#if summary}
  <section class="card radar" id="radar" aria-labelledby="radar-panel-h">
    <h2 id="radar-panel-h">Knowledge Radar</h2>
    <p class="muted small">
      Em nhận ra phần sếp đã biết mà mình chưa học cùng nhau: đúng nhiều lần cách nhau ít nhất 8 giờ (chỉ chọn đáp án thì ba lần), có ít nhất một câu
      thăm dò, thì em bỏ phần học mới của mục đó. Mở bài giảng hay làm thử chưa phải là đã biết. Sai lại thì mục về lịch học. Sếp học thêm ở đâu thì kể
      với Coach trong Chat.
    </p>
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
  .note {
    font-size: 0.82rem;
  }
</style>
