<script>
  /** Tài liệu nguồn mà sếp chọn mục này từ đó (Mốc 4). Không có thì không hiện gì. */
  import { href } from '../router.js';

  let { documents = [] } = $props();
</script>

{#if documents.length}
  <p class="small src">
    <span class="muted">Từ tài liệu:</span>
    {#each documents as d, i (d.id)}{#if i}, {/if}<a href={href('document', d.id)}>{d.title}</a>{/each}
  </p>
{/if}

<style>
  .src {
    margin: 4px 0;
  }
</style>
