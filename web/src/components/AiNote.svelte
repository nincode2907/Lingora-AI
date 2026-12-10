<script>
  /**
   * Dấu «do Lingora Coach soạn» của cả thẻ: MỘT dòng nhỏ, nhạt, kèm chấm hổ phách, ở cuối mặt sau
   * (thay cho nhãn AI cạnh từng trường). Chỉ liệt kê các phần AI soạn đang hiện trên thẻ; phần từ dữ
   * liệu gốc hay do sếp sửa tay không có trong danh sách. `fields` rỗng thì không hiện gì.
   *
   * Props: fields (nhãn như «nghĩa», «câu ví dụ»; xem ai-origin.js), mnemonic (có mẹo nhớ do AI nghĩ ra
   * thì ghi thêm rằng đó không phải nguồn gốc thật của chữ).
   */
  import brand from '../../../assets/brand/brand.json';
  import { joinLabels } from '../ai-origin.js';

  let { fields = [], mnemonic = false } = $props();

  const text = $derived(joinLabels(fields));
</script>

{#if text}
  <p class="ai-note" data-testid="ai-note" title="Do AI soạn, có thể sai: sửa được">
    <i class="dot" aria-hidden="true"></i>
    <span>
      {text} do {brand.features.coach} soạn{mnemonic ? '; mẹo nhớ không phải nguồn gốc thật của chữ' : ''}.
    </span>
  </p>
{/if}

<style>
  .ai-note {
    display: flex;
    align-items: baseline;
    gap: 7px;
    margin: 0;
    color: var(--muted);
    font-size: var(--fs-xs);
    line-height: 1.5;
  }
  .dot {
    flex: none;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--warn);
    transform: translateY(-1px);
  }
</style>
