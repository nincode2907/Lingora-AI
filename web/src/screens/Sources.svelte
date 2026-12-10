<script>
  import { onMount } from 'svelte';
  import { api } from '../api.js';
  import brand from '../../../assets/brand/brand.json';

  let data = $state(null);
  let error = $state('');

  onMount(async () => {
    try {
      data = await api.coverage();
    } catch (e) {
      error = e.message;
    }
  });

  const pct = (x) => `${Number(x).toLocaleString('vi-VN', { maximumFractionDigits: 1 })}%`;
</script>

<h1>Nguồn dữ liệu</h1>

{#if error}
  <p class="error">{error}</p>
{:else if !data}
  <p class="muted">Đang tải…</p>
{:else}
  <!-- Laptop: các nhóm xếp hai cột. -->
  <div class="cols">
    <section>
      <h2>Độ phủ âm Hán Việt (Unihan, trường kVietnamese)</h2>
      <div class="card">
        <div class="table-wrap">
          <table>
            <thead>
              <tr><th>Mẫu số</th><th class="num">Có âm</th><th class="num">Tỉ lệ</th></tr>
            </thead>
            <tbody>
              {#each data.unihan as c (c.scope)}
                <tr>
                  <td>{c.label}</td>
                  <td class="num">{c.covered}/{c.total}</td>
                  <td class="num"><strong>{pct(c.percent)}</strong></td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
        <p class="muted small">
          Chữ không có âm trong Unihan hiện «chưa có dữ liệu» trên màn hình kanji. Nguồn âm Hán Việt bổ sung là câu hỏi
          còn mở, chưa chọn.
        </p>
      </div>

      {#if data.kanjidic2_vietnam_reference?.some((c) => c.covered > 0)}
        <details class="card ref">
          <summary>Số tham khảo: âm «vietnam» ghi trong KANJIDIC2 (chưa dùng để hiển thị)</summary>
          <div class="table-wrap">
            <table>
              <tbody>
                {#each data.kanjidic2_vietnam_reference as c (c.scope)}
                  <tr>
                    <td>{c.label}</td>
                    <td class="num">{c.covered}/{c.total}</td>
                    <td class="num">{pct(c.percent)}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        </details>
      {/if}
    </section>

    <section>
      <h2>Kho kiến thức</h2>
      <div class="card">
        <div class="table-wrap">
          <table>
            <tbody>
              <tr><td>Từ (mọi cấp JLPT)</td><td class="num">{data.counts.words}</td></tr>
              <tr><td>Từ N5</td><td class="num">{data.counts.words_n5}</td></tr>
              <tr><td>Từ N5 thông dụng (dùng để ôn)</td><td class="num">{data.counts.words_n5_common}</td></tr>
              <tr><td>Kanji</td><td class="num">{data.counts.kanji}</td></tr>
              <tr><td>Thành phần</td><td class="num">{data.counts.components}</td></tr>
            </tbody>
          </table>
        </div>
      </div>
    </section>

    {#if data.import_failure}
      <section>
        <h2>Lần nạp thất bại gần nhất</h2>
        <div class="card">
          <p class="small muted">
            Lúc {new Date(data.import_failure.finished_at).toLocaleString('vi-VN')}. Lần nạp này đã bị huỷ toàn bộ,
            kho giữ nguyên bản hợp lệ trước đó; khởi động lại container để thử nạp lại.
          </p>
          <ul class="error">
            {#each data.import_failure.errors as e, i (i)}<li>{e}</li>{/each}
          </ul>
        </div>
      </section>
    {/if}

    {#if data.import}
      <section>
        <h2>Lần nạp thành công gần nhất</h2>
        <div class="card">
          <p class="small muted">Lúc {new Date(data.import.finished_at).toLocaleString('vi-VN')}</p>
          <div class="table-wrap">
            <table>
              <thead>
                <tr>
                  <th>Danh sách JLPT</th><th class="num">Dòng</th><th class="num">Khớp</th>
                  <th class="num">Không khớp</th><th class="num">Mơ hồ</th><th class="num">Lệch cặp</th>
                </tr>
              </thead>
              <tbody>
                {#each data.import.jlpt as s (s.level)}
                  <tr>
                    <td>N{s.level}</td>
                    <td class="num">{s.listed}</td>
                    <td class="num">{s.matched} ({pct(s.match_percent)})</td>
                    <td class="num">{s.unmatched}</td>
                    <td class="num">{s.ambiguous}</td>
                    <td class="num">{s.mismatched}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
          <p class="small muted">
            «Khớp» là dòng có đúng cặp chữ viết – cách đọc trong mục JMdict. Dòng mơ hồ (khớp nhiều mục), dòng
            lệch cặp (có số mục JMdict nhưng mục đó không có cặp chữ–âm của dòng) và dòng không khớp đều bị bỏ
            qua, không tự đoán. Trùng cấp dễ hơn: {data.import.duplicates}.
            {#if data.import.words_retired}
              Lần nạp này gỡ {data.import.words_retired} từ không còn trong danh sách đã đối chiếu (thường do
              bản nạp cũ nạp sai): các từ này không còn vào phần ôn, thẻ và lịch sử ôn vẫn được giữ.
            {/if}
          </p>
          {#each data.import.jlpt as s (s.level)}
            {#if s.unmatched_examples.length || s.ambiguous_examples.length || s.mismatched_examples?.length}
              <details>
                <summary class="small">Ví dụ dòng N{s.level} không khớp, mơ hồ hoặc lệch cặp</summary>
                <ul class="small ja">
                  {#each [...s.unmatched_examples, ...s.ambiguous_examples, ...(s.mismatched_examples ?? [])] as ex, i (i)}
                    <li>{ex}</li>
                  {/each}
                </ul>
              </details>
            {/if}
          {/each}
          {#if data.import.errors.length}
            <h3>Lỗi khi nạp</h3>
            <ul class="error">
              {#each data.import.errors as e, i (i)}<li>{e}</li>{/each}
            </ul>
          {/if}
          {#if data.import.sources_version}
            <details>
              <summary class="small">Phiên bản dữ liệu gốc</summary>
              <pre class="small">{data.import.sources_version}</pre>
            </details>
          {/if}
        </div>
      </section>
    {:else}
      <p class="error">Chưa nạp được dữ liệu gốc. Xem log của container.</p>
    {/if}

    <section>
      <h2>Ghi công và giấy phép</h2>
      <div class="card credits small">
        <p>
          <strong>JMdict, KANJIDIC2, KRADFILE</strong>: thuộc Electronic Dictionary Research and Development Group
          (EDRDG), dùng theo giấy phép của EDRDG (Creative Commons Attribution-ShareAlike). Xem
          <a href="https://www.edrdg.org/edrdg/licence.html" target="_blank" rel="noopener">edrdg.org/edrdg/licence.html</a>.
          Bản JSON lấy từ dự án
          <a href="https://github.com/scriptin/jmdict-simplified" target="_blank" rel="noopener">jmdict-simplified</a>.
        </p>
        <p>
          <strong>Danh sách từ JLPT</strong>: danh sách không chính thức của Jonathan Waller (tanos.co.uk), bản có số mục
          JMdict từ dự án
          <a href="https://github.com/stephenmk/yomitan-jlpt-vocab" target="_blank" rel="noopener">yomitan-jlpt-vocab</a>.
          Cấp độ có thể lệch so với đề thi thật.
        </p>
        <p>
          <strong>Mẫu ngữ pháp</strong> (danh sách theo cấp, nghĩa tiếng Anh, cách ghép, ghi chú và câu ví dụ gốc): từ
          <a href="https://github.com/evanclan/OpenJLPT" target="_blank" rel="noopener">OpenJLPT</a>
          của evanclan, giấy phép
          <a href="https://creativecommons.org/licenses/by-sa/4.0/" target="_blank" rel="noopener">CC BY-SA 4.0</a>. Lingora
          gộp năm tệp theo cấp thành một danh sách và đổi tên cột <code>meaning</code> thành <code>meaning_en</code>; phần
          tiếng Việt do {brand.features.coach} soạn dựa trên dữ liệu đó.
        </p>
        <p>
          <strong>Unihan</strong> (âm Hán Việt, trường kVietnamese): © Unicode, Inc., dùng theo
          <a href="https://www.unicode.org/license.txt" target="_blank" rel="noopener">giấy phép Unicode</a>.
        </p>
      </div>
    </section>
  </div>
{/if}

<style>
  h1 {
    font-size: 1.4rem;
  }
  /* Khoảng cách giữa các nhóm nằm ở đáy nhóm, để đầu hai cột thẳng hàng trên laptop. */
  .cols > section {
    padding-bottom: 16px;
  }
  .cols > section > h2:first-child {
    margin-top: 8px;
  }
  .ref {
    margin-top: 12px;
  }
  .ref summary {
    cursor: pointer;
    font-size: 0.9rem;
  }
  .credits p {
    margin: 0 0 10px;
  }
  pre {
    white-space: pre-wrap;
    word-break: break-all;
  }
  ul.error {
    padding-left: 28px;
  }
</style>
