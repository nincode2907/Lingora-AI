<script>
  /** Tài liệu nguồn mà bạn chọn mục này từ đó (Mốc 4). Không có thì không hiện gì. */
  import { href } from '../router.js';

  let { documents = [] } = $props();
</script>

{#if documents.length}
  <div class="src">
    <span class="lbl">Từ tài liệu</span>
    {#each documents as d (d.id)}
      <a class="pill" href={href('document', d.id)}>{d.title}</a>
    {/each}
  </div>
{/if}

<style>
  .src {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 8px;
    margin: 4px 0;
  }
  .lbl {
    font-size: var(--fs-xs);
    font-weight: 600;
    color: var(--faint);
  }
  /* Liên kết dạng viên thuốc để nhìn là biết chạm được. */
  .pill {
    display: inline-flex;
    align-items: center;
    min-height: 36px;
    max-width: 100%;
    padding: 0 12px;
    border-radius: 999px;
    background: var(--theme-soft);
    color: var(--theme-ink);
    font-size: var(--fs-sm);
    font-weight: 600;
    text-decoration: none;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    transition: background-color var(--dur-fast);
  }
  .pill:active {
    background: color-mix(in srgb, var(--theme) 18%, #fff);
  }
  @media (hover: hover) {
    .pill:hover {
      background: color-mix(in srgb, var(--theme) 15%, #fff);
    }
  }
</style>
