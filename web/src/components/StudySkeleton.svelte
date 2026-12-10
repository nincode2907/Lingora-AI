<script>
  /** Khung chờ đúng dáng một thẻ học (chip, chữ lớn, nút) để lúc tải xong nội dung vào đúng chỗ. */
  let { label = 'Đang tải' } = $props();
</script>

<div class="wrap" role="status" aria-label={label}>
  <div class="head">
    <div class="skeleton line"></div>
    <div class="skeleton bar"></div>
  </div>
  <div class="card raised face">
    <div class="chips-sk">
      <div class="skeleton chip-sk"></div>
      <div class="skeleton chip-sk short"></div>
    </div>
    <div class="mid">
      <div class="skeleton reading-sk"></div>
      <div class="skeleton word-sk"></div>
      <div class="skeleton prompt-sk"></div>
    </div>
  </div>
  <div class="skeleton btn-sk"></div>
</div>

<style>
  .wrap {
    display: grid;
    gap: 14px;
  }
  .head {
    display: grid;
    gap: 10px;
  }
  .line {
    width: 38%;
    height: 12px;
  }
  .bar {
    height: 6px;
    border-radius: 999px;
  }
  .face {
    min-height: 340px;
    display: grid;
    grid-template-rows: auto 1fr;
  }
  .chips-sk {
    display: flex;
    gap: 8px;
  }
  .chip-sk {
    width: 84px;
    height: 24px;
    border-radius: 999px;
  }
  .chip-sk.short {
    width: 44px;
  }
  .mid {
    display: grid;
    justify-items: center;
    align-content: center;
    gap: 14px;
  }
  .reading-sk {
    width: 90px;
    height: 16px;
  }
  .word-sk {
    width: 180px;
    height: 64px;
    border-radius: 14px;
  }
  .prompt-sk {
    width: 55%;
    height: 14px;
  }
  .btn-sk {
    height: 56px;
    border-radius: 14px;
  }
</style>
