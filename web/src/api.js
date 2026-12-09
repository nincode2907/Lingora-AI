// Gọi API của máy chủ. Lỗi trả về dạng { error: "...", code?: "..." } (tiếng Việt);
// lỗi ném ra có thêm `status` (mã HTTP) và `code` để màn hình xử lý riêng từng trường hợp.

async function request(method, path, body) {
  const init = { method, headers: {} };
  if (body !== undefined) {
    init.headers['Content-Type'] = 'application/json';
    init.body = JSON.stringify(body);
  }
  let res;
  try {
    res = await fetch(`/api${path}`, init);
  } catch {
    throw new Error('Không kết nối được máy chủ. Kiểm tra mạng hoặc container.');
  }
  let data = null;
  try {
    data = await res.json();
  } catch {
    // Thân không phải JSON.
  }
  if (!res.ok) {
    const err = new Error(data?.error || `Máy chủ báo lỗi ${res.status}`);
    err.status = res.status;
    err.code = data?.code ?? null;
    throw err;
  }
  return data;
}

const enc = encodeURIComponent;

export const api = {
  summary: () => request('GET', '/summary'),
  queue: () => request('GET', '/review/queue'),
  answer: (cardId, body) => request('POST', `/cards/${cardId}/answer`, body),
  known: (itemId) => request('POST', `/items/${itemId}/known`),
  drop: (itemId) => request('POST', `/items/${itemId}/drop`),
  kanji: (ch) => request('GET', `/kanji/${enc(ch)}`),
  component: (ch, all = false) => request('GET', `/components/${enc(ch)}${all ? '?all=1' : ''}`),
  coverage: () => request('GET', '/stats/coverage'),
};
