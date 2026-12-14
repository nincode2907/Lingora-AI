<script>
  // Nhãn mục đích của câu Lingora Quick thêm vào khi đã hết thẻ đến hạn và hết suất mục mới.
  let { card } = $props();
</script>

{#if card?.fill}
  <span class="badge {card.fill.tone}" title={card.fill.title}>{card.fill.label}</span>
{/if}
