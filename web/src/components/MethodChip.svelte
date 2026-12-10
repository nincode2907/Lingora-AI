<script>
  /**
   * Chip nhỏ «phương pháp học» đặt ngay chỗ app dùng phương pháp đó; bấm mở màn «Khoa học đằng sau
   * Lingora» đúng thẻ (#/science#<id>). Chữ lấy từ science.js nên không gõ lại ở từng màn.
   * Mỗi chỗ chỉ một chip. tone="dark": dùng trên nền xanh đậm (hero).
   */
  import { methodById } from '../science.js';

  let { id, tone = 'light' } = $props();
  const method = $derived(methodById(id));
</script>

{#if method}
  <a class="mchip" class:dark={tone === 'dark'} href="#/science#{method.id}" aria-label="Phương pháp học: {method.name}. Xem cơ sở khoa học">
    <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
      <circle cx="8" cy="8" r="6.2" fill="none" stroke="currentColor" stroke-width="1.5" />
      <path d="M8 7.2v3.6M8 5v.01" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" />
    </svg>
    <span>{method.name}</span>
  </a>
{/if}

<style>
  .mchip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    min-height: 32px;
    padding: 4px 11px 4px 9px;
    border: 1px solid var(--line-strong);
    border-radius: 999px;
    background: var(--theme-soft);
    color: var(--theme-ink);
    font-size: var(--fs-xs);
    font-weight: 650;
    line-height: 1.2;
    text-decoration: none;
    touch-action: manipulation;
    transition:
      background var(--dur-fast),
      border-color var(--dur-fast);
  }
  .mchip span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .mchip svg {
    flex: none;
  }
  .mchip.dark {
    border-color: rgba(255, 255, 255, 0.3);
    background: rgba(255, 255, 255, 0.12);
    color: #e6fbf2;
  }
  .mchip:focus-visible {
    outline: 2px solid var(--theme);
    outline-offset: 2px;
  }
  .mchip.dark:focus-visible {
    outline-color: #fff;
  }
  @media (hover: hover) {
    .mchip:hover {
      border-color: var(--theme);
    }
    .mchip.dark:hover {
      background: rgba(255, 255, 255, 0.2);
      border-color: rgba(255, 255, 255, 0.55);
    }
  }
</style>
